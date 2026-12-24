//! B-splines with weights, as pieces of cubic curves

use std::f64::consts::PI;

use bloodcad_kernel::{
    ChainPen, Curve, ORIGIN,
    ShapeErrorKind::{OutOfReach, TooFine},
    V2, V3,
    trig::cos,
    v2, v3,
};

use super::entities::Entity;
use super::entity::{Drawn, is_level, placed};
use crate::error::{ImportError, ImportErrorKind};
use crate::outline::check_curves;

/// Most points and knots of one spline
const MOST_POINTS: usize = 10_000;
/// Highest degree of one spline
const MOST_DEGREE: usize = 10;
/// How far the cubic pieces may be from the spline, in mm
const CHORD: f64 = 1e-4;
/// How often a span is halved at most
const MOST_HALVINGS: u32 = 16;

/// A B-spline with a weight for every control point
#[derive(Debug)]
struct Spline {
    degree: usize,
    knots: Vec<f64>,
    /// The third part carries the weight, and the others are multiplied by it
    points: Vec<V3>,
}

/// A place on a spline
#[derive(Clone, Copy, Debug)]
struct Spot {
    at: V2,
    /// The change per knot unit
    slope: V2,
    weight: f64,
}

pub(super) fn spline(e: Entity<'_>, scale: f64) -> Result<Drawn, ImportError> {
    let degree = e.count(71)?.unwrap_or(3) as usize;
    let knots = e.numbers(40)?;
    let [xs, ys, zs, weights] = [10, 20, 30, 41].map(|code| e.numbers(code));
    let (xs, ys, zs, weights) = (xs?, ys?, zs?, weights?);
    // a spline may come with only the points that it goes through, and then its shape is a guess
    if xs.is_empty() {
        return Err(e.fault(ImportErrorKind::Unsupported));
    }
    if xs.len() > MOST_POINTS || degree > MOST_DEGREE {
        return Err(e.fault(ImportErrorKind::TooMany { most: MOST_POINTS }));
    }
    let is_whole = degree >= 1
        && xs.len() > degree
        && ys.len() == xs.len()
        && knots.len() == xs.len() + degree + 1
        && (weights.is_empty() || weights.len() == xs.len());
    if !is_whole {
        return Err(e.fault(ImportErrorKind::BadSyntax));
    }
    if !knots.is_sorted() {
        return Err(e.fault(ImportErrorKind::BadNumber));
    }
    let z = zs.first().copied().unwrap_or(0.0);
    if !zs.iter().all(|&other| is_level(z, other, scale)) {
        return Err(e.fault(ImportErrorKind::Unsupported));
    }
    let weight = |i: usize| weights.get(i).copied().unwrap_or(1.0);
    if (0..xs.len()).any(|i| weight(i) <= 0.0) {
        return Err(e.fault(ImportErrorKind::BadNumber));
    }
    let points = xs.iter().zip(&ys).enumerate().map(|(i, (x, y))| {
        let w = weight(i);
        v3(x * w, y * w, w)
    });
    let s = Spline {
        degree,
        points: points.collect(),
        knots,
    };
    let spans = (degree..s.points.len()).map(|k| (k, s.knots[k], s.knots[k + 1]));
    let mut spans = spans.filter(|(_, from, to)| from < to).peekable();
    let &(k, from, _) = spans.peek().ok_or(e.fault(ImportErrorKind::BadSyntax))?;
    let start = s.at(k, from).at;
    let mut pen = ChainPen::new(placed(scale, false), start).map_err(e.refuses())?;
    for (k, from, to) in spans {
        s.follow(&mut pen, k, [from, to], CHORD / scale, 0)
            .map_err(|kind| e.fault(kind))?;
    }
    Ok((pen, z * scale))
}

impl Spline {
    /// How far `t` is between the two knots that share control point `j` in round `r` of span `k`,
    /// and one over the way between them
    fn share(&self, k: usize, r: usize, j: usize, t: f64) -> (f64, Option<f64>) {
        let low = self.knots[j + k - self.degree];
        let high = self.knots[j + 1 + k - r];
        // two equal knots this far apart leave a spline without a bend here
        if high > low {
            ((t - low) / (high - low), Some(high - low))
        } else {
            (0.0, None)
        }
    }

    /// The place at `t`, from the side of span `k`
    fn at(&self, k: usize, t: f64) -> Spot {
        let p = self.degree;
        let mut d = [ORIGIN; MOST_DEGREE + 1];
        d[..=p].copy_from_slice(&self.points[k - p..=k]);
        let mut slope = ORIGIN;
        for r in 1..=p {
            for j in (r..=p).rev() {
                let (a, way) = self.share(k, r, j, t);
                if r == p
                    && let Some(way) = way
                {
                    slope = (d[j] - d[j - 1]) * (p as f64 / way);
                }
                d[j] = d[j - 1] * (1.0 - a) + d[j] * a;
            }
        }
        let c = d[p];
        let at = v2(c.x / c.z, c.y / c.z);
        Spot {
            at,
            slope: (v2(slope.x, slope.y) - at * slope.z) * (1.0 / c.z),
            weight: c.z,
        }
    }

    /// A bound that the weight stays above between two places of span `k`. It gets closer as they
    /// do
    fn least_weight(&self, k: usize, [from, to]: [f64; 2]) -> f64 {
        let p = self.degree;
        // these are the weights of the control points that the piece would have as a Bezier curve.
        // The weights of the whole spline would not do: a tiny one may have no share in the lowest
        // weight
        let weights = (0..=p).map(|ends| {
            let mut w = [0.0; MOST_DEGREE + 1];
            for (w, point) in w.iter_mut().zip(&self.points[k - p..=k]) {
                *w = point.z;
            }
            for r in 1..=p {
                let t = if r <= ends { to } else { from };
                for j in (r..=p).rev() {
                    let (a, _) = self.share(k, r, j, t);
                    w[j] = w[j - 1] * (1.0 - a) + w[j] * a;
                }
            }
            w[p]
        });
        weights.fold(f64::INFINITY, f64::min)
    }

    /// Splits a span until a cubic curve with the same ends and end slopes follows each piece
    fn follow(
        &self,
        pen: &mut ChainPen,
        k: usize,
        [from, to]: [f64; 2],
        chord: f64,
        depth: u32,
    ) -> Result<(), ImportErrorKind> {
        let (start, end) = (self.at(k, from), self.at(k, to));
        let h = (to - from) / 3.0;
        let (a, b) = (start.at + start.slope * h, end.at - end.slope * h);
        let c = Curve::Bezier {
            from: start.at,
            a,
            b,
            to: end.at,
        };
        // times the weight, the distance is a polynomial, at most three degrees above the spline.
        // Between as many places as it has coefficients, spread like this, it grows to less than
        // three times its size at them. So no bend can hide between the places
        let count = self.degree + 4;
        let off = (0..count).fold(0.0, |off: f64, i| {
            let t = 0.5 - 0.5 * cos((i as f64 + 0.5) * PI / count as f64);
            let spot = self.at(k, from + (to - from) * t);
            off.max(3.0 * spot.weight * (c.at(t) - spot.at).len())
        });
        let off = off / self.least_weight(k, [from, to]);
        if !off.is_finite() {
            return Err(ImportErrorKind::Shape(OutOfReach.into()));
        }
        if off <= chord {
            pen.cubic_to(a, b, end.at)?;
            return check_curves(pen.curve_count());
        }
        if depth == MOST_HALVINGS {
            return Err(ImportErrorKind::Shape(TooFine.into()));
        }
        let middle = (from + to) / 2.0;
        self.follow(pen, k, [from, middle], chord, depth + 1)?;
        self.follow(pen, k, [middle, to], chord, depth + 1)
    }
}
