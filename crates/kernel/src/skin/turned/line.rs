//! Places along the curve of a turned face, close enough for a cubic between two of them

use crate::curve::{Curve, CurveKind, GAUSS};
use crate::tolerance::JOIN;
use crate::trig::atan2;
use crate::vector::{V2, v2};

/// A place on the curve that makes a turned surface
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CurveSpot {
    /// How far along the curve it is from the place of the drawing
    pub(crate) s: f64,
    /// Its distance from the axis, and how far along the axis it is
    pub(crate) at: V2,
    /// The direction of the curve, with the material on its left
    pub(crate) way: V2,
}

/// The turn between two places on a curve, in radians. Between them a cubic is exact to a billionth
/// of the radius
const STEP: f64 = 0.02;

/// Pieces of an ellipse or a Bezier that are looked at for a start
const PIECES: u32 = 8;

/// The most places on an ellipse or a Bezier
const MOST_PLACES: usize = 20_000;

/// How far the places between two known ones may lie from an ellipse or a Bezier, in mm
const MISS: f64 = 1e-7;

/// The direction to the right, away from the material
pub(crate) fn on_right(way: V2) -> V2 {
    v2(way.y, -way.x)
}

/// The angle from one direction to another, to the left
pub(crate) fn turn_to(a: V2, b: V2) -> f64 {
    atan2(a.cross(b), a.dot(b))
}

impl CurveSpot {
    /// The place `s` along the curve between two others, on a cubic with the directions at both
    pub(super) fn blend(self, b: Self, s: f64) -> Self {
        let h = b.s - self.s;
        let u = (s - self.s) / h;
        let gap = b.at - self.at;
        let bulge = self.way * (h * u * (1.0 - u) * (1.0 - u)) - b.way * (h * u * u * (1.0 - u));
        let at = self.at + gap * (u * u * (3.0 - 2.0 * u)) + bulge;
        let way = gap * (6.0 * u * (1.0 - u) / h)
            + self.way * ((1.0 - u) * (1.0 - 3.0 * u))
            + b.way * (u * (3.0 * u - 2.0));
        Self {
            s,
            at,
            way: way * (1.0 / way.len()),
        }
    }

    /// How fast the curve bends towards the material up to the next place, in 1 / mm. `None` for
    /// two places on top of each other
    pub(crate) fn bend_to(self, b: Self) -> Option<f64> {
        (b.s - self.s > JOIN).then(|| turn_to(self.way, b.way) / (b.s - self.s))
    }
}

/// A curve at a distance to its right, which is where the surface lies
#[derive(Clone, Copy)]
struct Beside {
    curve: Curve,
    off: f64,
}

impl Beside {
    fn spot(self, t: f64, s: f64) -> CurveSpot {
        let way = self.curve.heading(t);
        CurveSpot {
            s,
            at: self.curve.at(t) + on_right(way) * self.off,
            way,
        }
    }

    /// The length of a short piece
    fn way(self, from: f64, to: f64) -> f64 {
        let c = self.curve;
        let sum = GAUSS.iter().fold(0.0, |sum, &(place, weight)| {
            sum + weight * (to - from) * c.velocity(from + place * (to - from)).len()
        });
        sum + self.off * turn_to(c.heading(from), c.heading(to))
    }

    /// Whether a cubic between two places stays as close to the curve as the places in between need
    fn fits(self, from: f64, middle: f64, to: f64) -> bool {
        let c = self.curve;
        let turns = turn_to(c.heading(from), c.heading(middle)).abs()
            + turn_to(c.heading(middle), c.heading(to)).abs();
        if turns > STEP {
            return false;
        }
        let (first, second) = (self.way(from, middle), self.way(middle, to));
        if (self.way(from, to) - first - second).abs() > MISS {
            return false;
        }
        let has_length = first + second > JOIN;
        if !has_length {
            return true;
        }
        let between = self
            .spot(from, 0.0)
            .blend(self.spot(to, first + second), first);
        (between.at - self.spot(middle, first).at).len() <= MISS
    }

    /// Places on an ellipse or a Bezier, as close to each other as it bends
    fn places(self) -> Vec<f64> {
        let step = |i: u32| f64::from(i) / f64::from(PIECES);
        let mut open: Vec<(f64, f64)> = (0..PIECES).rev().map(|i| (step(i), step(i + 1))).collect();
        let mut out = vec![0.0];
        while let Some((from, to)) = open.pop() {
            let middle = 0.5 * (from + to);
            // a tip without a curve radius never fits
            if self.fits(from, middle, to)
                || to - from < 1e-12
                || out.len() + open.len() >= MOST_PLACES
            {
                out.push(to);
            } else {
                open.push((middle, to));
                open.push((from, middle));
            }
        }
        out
    }
}

/// Places along a curve, or along one at a distance to its right
pub(crate) fn turned_line(curve: Curve, off: f64) -> Vec<CurveSpot> {
    let beside = Beside { curve, off };
    let places = match (curve.kind(), curve) {
        (CurveKind::Line, _) => vec![0.0, 1.0],
        (CurveKind::Circle, Curve::Arc { sweep, .. }) => {
            let count = (sweep.abs() / STEP).ceil() as u32 + 1;
            (0..=count)
                .map(|i| f64::from(i) / f64::from(count))
                .collect()
        }
        _ => beside.places(),
    };
    let mut out = vec![beside.spot(0.0, 0.0)];
    for w in places.windows(2) {
        let s = out[out.len() - 1].s + beside.way(w[0], w[1]);
        out.push(beside.spot(w[1], s));
    }
    out
}
