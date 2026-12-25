//! Smooth curves through points

use super::{Loop, Path};
use crate::curve::{Curve, MEET};
use crate::error::{
    ShapeError,
    ShapeErrorKind::{Degenerate, OutOfReach, TooFine},
};
use crate::tolerance::SPECK;
use crate::vector::{ORIGIN, V2, V3};

/// Most points that one smooth curve may run through
const MOST_KNOTS: usize = 5000;

/// Whether a smooth curve ends where it starts
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ends {
    Open,
    /// The first point stands at the end again, and the curve runs on through it
    Closed,
}

/// Directions and distances of a smooth curve through points
///
/// The curve is a cubic between each two points, and its direction and bend carry on through all of
/// them. Returns the change per mm at every point
pub(crate) fn slopes_through(points: &[V3], ends: Ends) -> Result<Vec<V3>, ShapeError> {
    if points.len() > MOST_KNOTS {
        return Err(TooFine.into());
    }
    if points.iter().any(|p| !p.is_in_reach()) {
        return Err(OutOfReach.into());
    }
    let least = if ends == Ends::Closed { 4 } else { 2 };
    if points.len() < least {
        return Err(Degenerate.into());
    }
    let step: Vec<f64> = points.windows(2).map(|w| (w[1] - w[0]).len()).collect();
    match step.iter().position(|&d| d <= SPECK) {
        Some(i) => Err(Degenerate.at(points[i])),
        None => Ok(slopes_over(&step, points, ends)),
    }
}

/// The same for points at given distances along the curve, so that several curves can share them
///
/// `step` holds the distances from each point to the next, all above zero
pub(crate) fn slopes_over(step: &[f64], points: &[V3], ends: Ends) -> Vec<V3> {
    let n = points.len();
    let mut slopes = vec![(points[1] - points[0]) * (1.0 / step[0]); n];
    if n == 2 {
        return slopes;
    }
    let last = n - 1;
    let is_closed = ends == Ends::Closed;
    if !is_closed {
        slopes[0] = slope_at_start(points.iter().copied(), step.iter().copied());
        // seen from the end all distances run backwards
        let back = step.iter().rev().map(|&d| -d);
        slopes[last] = slope_at_start(points.iter().rev().copied(), back);
    }
    // each round halves the error at least, so 64 rounds reach the limit of the numbers
    for _ in 0..64 {
        for i in usize::from(!is_closed)..last {
            // point 0 and the last point of a closed curve are the same
            let before = if i == 0 { last - 1 } else { i - 1 };
            let (a, b) = (step[before], step[i]);
            let pull = (points[i] - points[before]) * (3.0 * b / a)
                + (points[i + 1] - points[i]) * (3.0 * a / b);
            let next = if is_closed && i + 1 == last {
                slopes[0]
            } else {
                slopes[i + 1]
            };
            slopes[i] = (pull - slopes[before] * b - next * a) * (1.0 / (2.0 * (a + b)));
        }
        if is_closed {
            slopes[last] = slopes[0];
        }
    }
    slopes
}

/// The slope at the first point of the polynomial through the first four, or three if there are no
/// more
fn slope_at_start(points: impl Iterator<Item = V3>, step: impl Iterator<Item = f64>) -> V3 {
    let near: Vec<V3> = points.take(4).collect();
    let mut at = vec![0.0];
    for d in step.take(near.len() - 1) {
        at.push(at[at.len() - 1] + d);
    }
    let mut sum = ORIGIN;
    for (j, &p) in near.iter().enumerate() {
        let others = (0..near.len()).filter(|&k| k != j);
        let weight = if j == 0 {
            others.fold(0.0, |sum, k| sum + 1.0 / (at[0] - at[k]))
        } else {
            others.fold(1.0, |w, k| {
                let w = w / (at[j] - at[k]);
                if k == 0 { w } else { w * (at[0] - at[k]) }
            })
        };
        sum = sum + p * weight;
    }
    sum
}

/// The Bezier from each point to the next one
fn curves_through(points: &[V2], ends: Ends) -> Result<Vec<Curve>, ShapeError> {
    let lifted: Vec<V3> = points.iter().map(|p| p.at_height(0.0)).collect();
    let slopes = slopes_through(&lifted, ends)?;
    let flat = |p: V3| crate::vector::v2(p.x, p.y);
    let curves = lifted
        .windows(2)
        .zip(slopes.windows(2))
        .zip(points.windows(2));
    Ok(curves
        .map(|((p, s), ends)| {
            let third = (p[1] - p[0]).len() / 3.0;
            Curve::Bezier {
                from: ends[0],
                a: flat(p[0] + s[0] * third),
                b: flat(p[1] - s[1] * third),
                to: ends[1],
            }
        })
        .collect())
}

impl Path {
    /// Smooth curve from the pen through all points, in their order
    pub fn through(&mut self, points: &[V2]) -> Result<&mut Self, ShapeError> {
        let all: Vec<V2> = [self.last].iter().chain(points).copied().collect();
        for c in curves_through(&all, Ends::Open)? {
            self.follow(c)?;
        }
        Ok(self)
    }

    /// Smooth curve along a function, through `count` + 1 points at equal steps from `start` to
    /// `stop`
    ///
    /// The curve passes through the points and follows the function in between, more closely with
    /// more points
    pub fn along(
        start: f64,
        stop: f64,
        count: usize,
        f: impl Fn(f64) -> V2,
    ) -> Result<Self, ShapeError> {
        if count == 0 {
            return Err(Degenerate.into());
        }
        if count >= MOST_KNOTS {
            return Err(TooFine.into());
        }
        let points: Vec<V2> = (0..=count)
            .map(|i| f(start + (stop - start) * i as f64 / count as f64))
            .collect();
        let mut p = Self::start(points[0])?;
        // a function that ends where it began gives a loop without a corner
        let is_closed = (points[count] - points[0]).len() <= MEET;
        if is_closed && count >= 3 {
            // the loop begins at the second point, which leaves the seam to the last curve
            let mut curves = Loop::through(&points[1..])?.curves().to_vec();
            curves.rotate_right(1);
            let (first, last) = (0, count - 1);
            curves[first] = curves[first].pinned(p.first, curves[first].to_point());
            curves[last] = curves[last].pinned(curves[last].from_point(), p.first);
            for c in curves {
                p.follow(c)?;
            }
        } else {
            p.through(&points[1..])?;
        }
        Ok(p)
    }
}

impl Loop {
    /// Smooth closed curve through at least three points, without a corner anywhere
    pub fn through(points: &[V2]) -> Result<Self, ShapeError> {
        let first = points.first().ok_or(Degenerate)?;
        let all: Vec<V2> = points.iter().chain([first]).copied().collect();
        // the control points can lie beyond the points that the curve runs through
        let curves = curves_through(&all, Ends::Closed)?.into_iter();
        let in_reach: Option<Vec<Curve>> = curves.map(Curve::if_in_reach).collect();
        Ok(Self::of_curves(in_reach.ok_or(OutOfReach)?))
    }
}
