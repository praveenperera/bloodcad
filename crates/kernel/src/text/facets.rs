//! Turns the curves of letters into lines between spots of the grid

use super::TextError;
use super::fill::{GRID, Spot};
use crate::affine::Affine2;
use crate::curve::Curve;
use crate::error::{ShapeError, ShapeErrorKind::TooFine};
use crate::font::Contour;
use crate::tolerance::{JOIN, MOST_POINTS, Tolerance};
use crate::trig::atan2;
use crate::vector::V2;

/// How far a point may move to reach the grid, in mm. This is a little more than half a diagonal
/// step
const ROUNDING: f64 = 0.00005;
/// The smallest gap that points on the grid can keep, in mm
const LEAST_CHORD: f64 = 0.0001;
/// Facets shorter than this, in mm, are a corner. The grid would turn them more than the curve does
const CORNER: f64 = 0.0005;

const _: () = assert!(ROUNDING > 0.5 * std::f64::consts::SQRT_2 / GRID);

/// Places a contour on the plane and turns its curves into lines
pub(super) fn spots_of(
    c: &Contour,
    place: Affine2,
    tolerance: Tolerance,
) -> Result<Vec<Spot>, TextError> {
    let start = place.point(c.start);
    let mut spots = vec![Spot::on_grid(start)?];
    let mut from = start;
    for s in &c.strokes {
        let to = place.point(s.end());
        if let Curve::Bezier { from, a, b, to } = s.moved(place).curve(from) {
            let curve = Cubic { from, a, b, to };
            let n = curve.facets(tolerance)?;
            for k in 1..n {
                spots.push(Spot::on_grid(curve.at(k as f64 / n as f64))?);
            }
        }
        spots.push(Spot::on_grid(to)?);
        from = to;
    }
    spots.dedup();
    Ok(spots)
}

/// A cubic Bezier curve
#[derive(Clone, Copy)]
struct Cubic {
    from: V2,
    a: V2,
    b: V2,
    to: V2,
}

impl Cubic {
    fn at(self, t: f64) -> V2 {
        let u = 1.0 - t;
        self.from * (u * u * u)
            + self.a * (3.0 * u * u * t)
            + self.b * (3.0 * u * t * t)
            + self.to * (t * t * t)
    }

    /// How many facets keep to the tolerance, with the moves to the grid
    fn facets(self, tolerance: Tolerance) -> Result<usize, ShapeError> {
        if tolerance.chord < LEAST_CHORD {
            return Err(TooFine.into());
        }
        // a facet lies within an eighth of the largest second derivative times its share of the
        // curve squared
        let start = (self.from - self.a * 2.0 + self.b).len();
        let end = (self.a - self.b * 2.0 + self.to).len();
        let wanted = (0.75 * start.max(end) / (tolerance.chord - ROUNDING))
            .sqrt()
            .ceil();
        // a number that is none is refused as well
        let is_possible = wanted <= MOST_POINTS as f64;
        if !is_possible {
            return Err(TooFine.into());
        }
        let mut n = (wanted as usize).max(1);
        let most_turn = tolerance.step * (1.0 + 1e-9);
        let mut too_few = 0;
        while self.sharpest_turn(n) > most_turn {
            if n == MOST_POINTS {
                return Err(TooFine.into());
            }
            too_few = n;
            n = (n + n / 4 + 1).min(MOST_POINTS);
        }
        // the last step may have gone too far, and an outline has a limit on all its points
        // together
        while too_few > 0 && n - too_few > 1 {
            let half = usize::midpoint(too_few, n);
            if self.sharpest_turn(half) > most_turn {
                too_few = half;
            } else {
                n = half;
            }
        }
        Ok(n)
    }

    /// The largest turn from one of `n` facets to the next, counting half a facet at both ends
    ///
    /// Turns between facets shorter than `CORNER` do not count, because a curve that comes to a
    /// point turns there at once with any number of facets
    fn sharpest_turn(self, n: usize) -> f64 {
        let turn = |from: V2, to: V2| atan2(from.cross(to), from.dot(to)).abs();
        let is_apart = |a: V2, b: V2| (a - b).len() > JOIN;
        let start = if is_apart(self.a, self.from) {
            self.a
        } else {
            self.b
        };
        let end = if is_apart(self.to, self.b) {
            self.b
        } else {
            self.a
        };
        let mut sharpest: f64 = 0.0;
        let mut heading = start - self.from;
        let mut from = self.from;
        let mut before: f64 = 0.0;
        for k in 1..=n {
            let to = self.at(k as f64 / n as f64);
            let step = to - from;
            let length = step.len();
            if before.max(length) >= CORNER {
                let turn = turn(heading, step);
                sharpest = sharpest.max(if k == 1 { 2.0 * turn } else { turn });
            }
            (heading, before, from) = (step, length, to);
        }
        if before < CORNER {
            sharpest
        } else {
            sharpest.max(2.0 * turn(heading, self.to - end))
        }
    }
}
