//! Surfaces that a curve leaves behind when it moves along a way or turns around an axis

use super::curve::EdgeCurve;
use super::edge_spline::EdgeSpline;
use super::surface::SurfaceSpline;
use crate::error::{
    ShapeError,
    ShapeErrorKind::{Degenerate, Mismatch, TooFine},
};
use crate::plane::{Axis, Direction};
use crate::tolerance::LEVEL;
use crate::trig::{atan2, cos, sin};
use crate::vector::{ORIGIN, V3};

/// The surface that a curve leaves behind on a turn, with u around the axis and v along the curve
#[derive(Clone, Debug, PartialEq)]
pub struct SweptSpline {
    /// The surface
    pub spline: SurfaceSpline,
    /// The other half of the curve leaves the same places behind with u cross v turned around, as
    /// for an oval around its own middle, and nothing tells which half is meant. So a face on it has
    /// an open side
    pub is_open_side: bool,
}

/// Each crossing makes one more part to compare, and a real curve has two at most
const MOST_CROSSINGS: usize = 16;

/// This many of the places to reach are enough to tell which part of a curve they belong to
const MOST_ASKED: usize = 64;

/// Places farther than this from every part of a curve, in mm, belong to more than one of them
const ONE_PART: f64 = 0.05;

/// A part that is not this many times farther from all places than the nearest one, or not
/// `RIVAL_GAP` mm, may be meant as well
const RIVAL_PART: f64 = 10.0;
const RIVAL_GAP: f64 = 1e-3;

/// Two parts of a curve that are this close all along, in mm, once they are turned onto each other,
/// leave one surface behind
const SAME_PART: f64 = 1e-4;

/// A curve this close to an axis goes through it, in mm
const ON_AXIS: f64 = 1e-6;

/// The lowest and the highest place along a way
fn ends_along(way: V3, points: &[V3]) -> (f64, f64) {
    points
        .iter()
        .map(|p| p.dot(way))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), x| {
            (low.min(x), high.max(x))
        })
}

/// A control of a circle, as shares of its two directions with a weight
struct TurnControl {
    x: f64,
    y: f64,
    weight: f64,
}

/// The controls of a circle
fn whole_turn() -> [TurnControl; 9] {
    let w = 0.5f64.sqrt();
    [
        (1.0, 0.0, 1.0),
        (1.0, 1.0, w),
        (0.0, 1.0, 1.0),
        (-1.0, 1.0, w),
        (-1.0, 0.0, 1.0),
        (-1.0, -1.0, w),
        (0.0, -1.0, 1.0),
        (1.0, -1.0, w),
        (1.0, 0.0, 1.0),
    ]
    .map(|(x, y, weight)| TurnControl { x, y, weight })
}

/// The knots of a circle
const TURN_KNOTS: [f64; 12] = [0.0, 0.0, 0.0, 1.0, 1.0, 2.0, 2.0, 3.0, 3.0, 4.0, 4.0, 4.0];

/// A piece of a curve from one number to another
type Piece = (f64, f64);

/// A part of a curve between two crossings
struct CurvePart {
    first: Piece,
    /// One that goes on over the start of a closed curve has two pieces
    rest: Option<Piece>,
}

impl EdgeCurve {
    /// The curve as a spline from end to end. An ellipse starts at `angle`
    fn whole(&self, angle: f64) -> Result<EdgeSpline, ShapeError> {
        match self {
            &Self::Ellipse { center, x, y } => {
                let (sin, cos) = (sin(angle), cos(angle));
                let (a, b) = (x * cos + y * sin, y * cos - x * sin);
                let around = whole_turn();
                let controls = around.iter().map(|s| center + a * s.x + b * s.y).collect();
                let weights = around.map(|s| s.weight);
                EdgeSpline::weighted(2, controls, &TURN_KNOTS, &weights)
            }
            Self::Spline(s) => Ok(s.clone()),
            Self::Line | Self::Hyperbola { .. } | Self::Parabola { .. } => Err(Mismatch.into()),
        }
    }
}

impl SurfaceSpline {
    /// The surface that a curve leaves behind when it moves along `way`, with u along the curve and
    /// v along the way
    ///
    /// `reach` are places that it has to get to, such as points on the edges of a face. The curve is
    /// an ellipse, which counts as a whole one, or a spline. Any other has no ends, so it fails with
    /// `Mismatch`, and so does a surface without places to reach. It fails with `Degenerate` when no
    /// two of those are apart along the way
    pub fn pulled(profile: &EdgeCurve, way: Direction, reach: &[V3]) -> Result<Self, ShapeError> {
        let p = profile.whole(0.0)?;
        if reach.is_empty() {
            return Err(Mismatch.into());
        }
        let way = way.vector();
        let (low, high) = ends_along(way, reach);
        let (first, last) = ends_along(way, p.controls());
        let is_long = high - low > LEVEL;
        if !is_long {
            return Err(Degenerate.into());
        }
        let ends = [low - last, high - first];
        let rows: Vec<Vec<V3>> = p
            .controls()
            .iter()
            .map(|&c| ends.map(|by| c + way * by).to_vec())
            .collect();
        let weights: Vec<f64> = p.weights().iter().flat_map(|&w| [w, w]).collect();
        let degrees = [p.knots().degree(), 1];
        Self::weighted(
            degrees,
            &rows,
            p.knots().row(),
            &[0.0, 0.0, 1.0, 1.0],
            &weights,
        )
    }

    /// The surface that a curve leaves behind on one whole turn around `axis`
    ///
    /// The curve is an ellipse, which counts as a whole one, or a spline. Any other has no ends, so
    /// it fails with `Mismatch`. A curve that crosses the axis would go over some places twice, so
    /// only one part of it between two crossings counts. That is the one from the first place of
    /// `ends` along the curve to the second, or else the one that comes closest to `reach`, such as
    /// points on the edges of a face. It fails with `Mismatch` when none does or several do, and with
    /// `TooFine` when there are more than 16 crossings
    pub fn turned(
        profile: &EdgeCurve,
        axis: Axis,
        reach: &[V3],
        ends: Option<[V3; 2]>,
    ) -> Result<SweptSpline, ShapeError> {
        let mut p = profile.whole(0.0)?;
        let mut crossed = p.crossings(axis);
        // a closed curve that starts on the axis has no part that goes on over its start
        if let (&EdgeCurve::Ellipse { center, x, y }, Some(&t)) = (profile, crossed.first()) {
            let q = p.at(t) - center;
            p = profile.whole(atan2(q.dot(y) / y.dot(y), q.dot(x) / x.dot(x)))?;
            crossed = p.crossings(axis);
        }
        if crossed.len() > MOST_CROSSINGS {
            return Err(TooFine.into());
        }
        let (low, high) = (p.knots().low(), p.knots().high());
        let (part, is_open_side) = if crossed.is_empty() {
            ((low, high), false)
        } else {
            let parts = p.parts(axis, &crossed);
            match ends.and_then(|e| p.part_between(&parts, e)) {
                Some(told) => (told, false),
                None => p.part_near(&parts, axis, reach)?,
            }
        };
        let around = whole_turn();
        let rows: Vec<Vec<V3>> = around
            .iter()
            .map(|c| {
                p.controls()
                    .iter()
                    .map(|&q| axis.around(q, c.x, c.y))
                    .collect()
            })
            .collect();
        let weights: Vec<f64> = around
            .iter()
            .flat_map(|c| p.weights().iter().map(|w| c.weight * w))
            .collect();
        let degrees = [2, p.knots().degree()];
        let whole = Self::weighted(degrees, &rows, &TURN_KNOTS, p.knots().row(), &weights)?;
        Ok(SweptSpline {
            spline: whole.with_v_ends(part),
            is_open_side,
        })
    }
}

impl Axis {
    /// A place moved around the axis, `x` times its own way out and `y` times the one a quarter turn
    /// on
    fn around(self, p: V3, x: f64, y: f64) -> V3 {
        let out = self.away(p);
        p - out + out * x + self.direction.vector().cross(out) * y
    }
}

impl EdgeSpline {
    /// The parts of a curve between its crossings with an axis
    fn parts(&self, axis: Axis, crossed: &[f64]) -> Vec<CurvePart> {
        let mut stops = vec![self.knots().low()];
        stops.extend(crossed);
        stops.push(self.knots().high());
        let mut parts: Vec<CurvePart> = stops
            .windows(2)
            .map(|s| CurvePart {
                first: (s[0], s[1]),
                rest: None,
            })
            .collect();
        let (first, last) = (self.at(stops[0]), self.at(stops[stops.len() - 1]));
        // both ends of a closed curve belong to one part
        if first.distance_to(last) <= ON_AXIS
            && axis.away(first).len() > ON_AXIS
            && let Some(end) = parts.pop()
        {
            parts[0].rest = Some(end.first);
        }
        parts
    }

    /// The part that the curve goes through from one of its places to another, if it is one piece
    fn part_between(&self, parts: &[CurvePart], ends: [V3; 2]) -> Option<Piece> {
        let stops = self.stops();
        let [a, b] = ends.map(|p| self.nearest(&stops, p).0);
        let (low, high) = (stops[0], stops[stops.len() - 1]);
        let long = high - low;
        let apart = (b - a).abs();
        // the whole of a closed curve tells nothing
        if apart <= 1e-9 * long || apart >= (1.0 - 1e-9) * long {
            return None;
        }
        let mut middle = if b > a {
            (a + b) / 2.0
        } else {
            (a + b + long) / 2.0
        };
        if middle > high {
            middle -= long;
        }
        let (first, last) = parts
            .iter()
            .filter(|part| part.rest.is_none())
            .map(|part| part.first)
            .find(|part| middle > part.0 && middle < part.1)?;
        let own = self.stops_between(first, last);
        ends.iter()
            .all(|&q| self.nearest(&own, q).1 <= ONE_PART)
            .then_some((first, last))
    }

    /// The part that the places are on, and whether another one leaves the same places behind
    fn part_near(
        &self,
        parts: &[CurvePart],
        axis: Axis,
        reach: &[V3],
    ) -> Result<(Piece, bool), ShapeError> {
        let far: Vec<f64> = parts
            .iter()
            .map(|part| self.off_part(axis, part, reach))
            .collect();
        let (mut least, mut best) = (f64::INFINITY, 0);
        for (i, &far) in far.iter().enumerate() {
            if far < least {
                (least, best) = (far, i);
            }
        }
        // a face that goes on through the axis is on none of them
        if least > ONE_PART {
            return Err(Mismatch.into());
        }
        let own = &parts[best];
        let mut twin = None;
        for (i, part) in parts.iter().enumerate().filter(|&(i, _)| i != best) {
            let is_same = self.off_part(axis, part, &self.places_on(own)) <= SAME_PART
                && self.off_part(axis, own, &self.places_on(part)) <= SAME_PART;
            if is_same {
                twin = Some(part);
            } else if far[i] <= (RIVAL_PART * least).max(RIVAL_GAP) {
                // one of another shape that has the same edges would make another body
                return Err(Mismatch.into());
            }
        }
        // the one with two pieces only has a surface here if its twin does
        let whole = [Some(own), twin]
            .into_iter()
            .flatten()
            .find(|part| part.rest.is_none());
        Ok((whole.ok_or(Mismatch)?.first, twin.is_some()))
    }

    fn places_on(&self, part: &CurvePart) -> Vec<V3> {
        [Some(part.first), part.rest]
            .into_iter()
            .flatten()
            .flat_map(|(a, b)| self.stops_between(a, b))
            .map(|t| self.at(t))
            .collect()
    }

    /// The direction in which the curve is farthest from the axis
    fn side_of(&self, axis: Axis) -> V3 {
        self.stops()
            .into_iter()
            .map(|t| axis.away(self.at(t)))
            .fold(
                ORIGIN,
                |best, out| {
                    if out.len() > best.len() { out } else { best }
                },
            )
            .unit()
    }

    /// Where the curve goes through the axis to its other side, in order
    fn crossings(&self, axis: Axis) -> Vec<f64> {
        let side = self.side_of(axis);
        let mut out = Vec::new();
        let mut last: Option<(f64, f64)> = None;
        for t in self.stops() {
            let s = axis.away(self.at(t)).dot(side);
            if s.abs() <= ON_AXIS {
                continue;
            }
            if let Some((from, was)) = last
                && (was < 0.0) != (s < 0.0)
            {
                let (mut a, mut b) = (from, t);
                for _ in 0..80 {
                    let m = (a + b) / 2.0;
                    if (axis.away(self.at(m)).dot(side) < 0.0) == (was < 0.0) {
                        a = m;
                    } else {
                        b = m;
                    }
                }
                // one that passes beside the axis has no place twice
                let middle = (a + b) / 2.0;
                if axis.away(self.at(middle)).len() <= ON_AXIS {
                    out.push(middle);
                }
            }
            last = Some((t, s));
        }
        out
    }

    /// How far a part of the curve is from these places at most, once each is turned next to it
    ///
    /// Of many places it takes some, evenly spread
    fn off_part(&self, axis: Axis, part: &CurvePart, reach: &[V3]) -> f64 {
        let mut side = self.side_of(axis);
        let (first, last) = part.first;
        if axis.away(self.at((first + last) / 2.0)).dot(side) < 0.0 {
            side = side * -1.0;
        }
        let rows: Vec<Vec<f64>> = [Some(part.first), part.rest]
            .into_iter()
            .flatten()
            .map(|(a, b)| self.stops_between(a, b))
            .collect();
        let count = reach.len().min(MOST_ASKED);
        (0..count)
            .map(|i| {
                let q = reach[i * reach.len() / count];
                let out = axis.away(q);
                let beside = q - out + side * out.len();
                rows.iter()
                    .map(|row| self.nearest(row, beside).1)
                    .fold(f64::INFINITY, f64::min)
            })
            .fold(0.0, f64::max)
    }
}
