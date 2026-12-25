//! Walls that curve smoothly through all outlines of a loft or a sweep

use super::error::SweepError;
use super::rings::{check_walls, twist_steps};
use crate::budget::step;
use crate::error::ShapeErrorKind::TooFine;
use crate::tolerance::{MOST_POINTS, Tolerance, whole_steps};
use crate::vector::{ORIGIN, V3};

/// Smooth curves through the points of rings at rising stops
pub(super) struct SmoothWalls {
    /// Two or more, with the same number of points
    pub(super) rings: Vec<Vec<V3>>,
    /// The stop of every ring, in mm or as a share of the way
    pub(super) at: Vec<f64>,
    /// For each point of a ring, the second derivative of its curve at every stop
    bends: Vec<Vec<V3>>,
}

impl SmoothWalls {
    /// The curves through rings at given stops
    pub(super) fn at_stops(rings: Vec<Vec<V3>>, at: Vec<f64>) -> Self {
        let bends = (0..rings[0].len())
            .map(|i| {
                let through: Vec<V3> = rings.iter().map(|r| r[i]).collect();
                spline_bends(&at, &through)
            })
            .collect();
        Self { rings, at, bends }
    }

    /// The curves through rings that are as far apart as their points are on average
    pub(super) fn through(rings: Vec<Vec<V3>>) -> Result<Self, SweepError> {
        // one common spacing keeps the rings from crossing
        let mut at = vec![0.0];
        let mut gone = 0.0;
        for w in rings.windows(2) {
            let sum = w[0]
                .iter()
                .zip(&w[1])
                .fold(0.0, |sum, (&a, &b)| sum + (b - a).len());
            let is_apart = sum > 0.0;
            if !is_apart {
                return Err(SweepError::Mismatch);
            }
            gone += sum / w[0].len() as f64;
            at.push(gone);
        }
        Ok(Self::at_stops(rings, at))
    }

    /// The ring at share `t` of the way from ring `k` to the next one
    pub(super) fn ring(&self, k: usize, t: f64) -> Vec<V3> {
        let h = self.at[k + 1] - self.at[k];
        self.bends
            .iter()
            .enumerate()
            .map(|(i, bends)| {
                spline_point(
                    [self.rings[k][i], self.rings[k + 1][i]],
                    [bends[k], bends[k + 1]],
                    h,
                    t,
                )
            })
            .collect()
    }

    /// The control points of the cubics from ring `k` to the next one, four rings of them
    pub(super) fn poles(&self, k: usize) -> [Vec<V3>; 4] {
        let h = self.at[k + 1] - self.at[k];
        let (from, to) = (&self.rings[k], &self.rings[k + 1]);
        let bend = |i: usize| {
            let part = h * h / 18.0;
            (self.bends[i][k] * part, self.bends[i][k + 1] * part)
        };
        let count = 0..from.len();
        let leaving = count
            .clone()
            .map(|i| {
                let (a, b) = bend(i);
                from[i] + (to[i] - from[i]) * (1.0 / 3.0) - a * 2.0 - b
            })
            .collect();
        let arriving = count
            .map(|i| {
                let (a, b) = bend(i);
                to[i] - (to[i] - from[i]) * (1.0 / 3.0) - a - b * 2.0
            })
            .collect();
        [from.clone(), leaving, arriving, to.clone()]
    }

    /// The sharpest bend of any curve at any stop
    pub(super) fn sharpest(&self) -> f64 {
        self.bends
            .iter()
            .flatten()
            .fold(0.0, |most, b| most.max(b.len()))
    }

    /// The rings with as many more between them as the tolerance asks for
    pub(super) fn rows(
        &self,
        outline: &[usize],
        tolerance: Tolerance,
    ) -> Result<Vec<Vec<V3>>, SweepError> {
        let mut out = vec![self.rings[0].clone()];
        for k in 0..self.rings.len() - 1 {
            let h = self.at[k + 1] - self.at[k];
            let most = self
                .bends
                .iter()
                .fold(0f64, |most, b| most.max(b[k].len()).max(b[k + 1].len()));
            let by_bend = (h * (most / (8.0 * tolerance.chord)).sqrt() - 1e-9).ceil();
            let by_twist = twist_steps(outline, &self.rings[k], &self.rings[k + 1], tolerance, 1.0);
            let steps = whole_steps(by_bend.max(by_twist));
            if steps > MOST_POINTS {
                return Err(TooFine.into());
            }
            check_walls(self.rings[k].len(), out.len() - 1 + steps)?;
            for j in 1..steps {
                step(self.rings[k].len())?;
                out.push(self.ring(k, j as f64 / steps as f64));
            }
            out.push(self.rings[k + 1].clone());
        }
        Ok(out)
    }
}

/// The point at share `t` between two stops `h` apart, from the places and second derivatives there
fn spline_point([p, q]: [V3; 2], [bend_p, bend_q]: [V3; 2], h: f64, t: f64) -> V3 {
    let a = 1.0 - t;
    p * a
        + q * t
        + bend_p * ((a * a * a - a) * h * h / 6.0)
        + bend_q * ((t * t * t - t) * h * h / 6.0)
}

/// Second derivatives of the smoothest curve through points at rising stops
///
/// The first and last two pieces are one cubic each, so three points give a parabola
fn spline_bends(at: &[f64], points: &[V3]) -> Vec<V3> {
    let n = points.len();
    if n < 3 {
        return vec![ORIGIN; n];
    }
    let slope: Vec<V3> = points
        .windows(2)
        .zip(at.windows(2))
        .map(|(p, s)| (p[1] - p[0]) * (1.0 / (s[1] - s[0])))
        .collect();
    if n == 3 {
        return vec![(slope[1] - slope[0]) * (2.0 / (at[2] - at[0])); 3];
    }
    // rows of a band matrix over the inner points, with both ends written as straight continuations
    let c = n - 2;
    let (mut low, mut mid, mut high) = (vec![0.0; c], vec![0.0; c], vec![0.0; c]);
    let mut right = vec![ORIGIN; c];
    for i in 1..=c {
        let h0 = at[i] - at[i - 1];
        let h1 = at[i + 1] - at[i];
        let (mut l, mut m, mut h) = (h0, 2.0 * (h0 + h1), h1);
        if i == 1 {
            // the first bend is b1 (1 + h0 / h1) - b2 h0 / h1
            m += h0 * (1.0 + h0 / h1);
            h -= h0 * h0 / h1;
        }
        if i == c {
            m += h1 * (1.0 + h1 / h0);
            l -= h1 * h1 / h0;
        }
        (low[i - 1], mid[i - 1], high[i - 1]) = (l, m, h);
        right[i - 1] = (slope[i] - slope[i - 1]) * 6.0;
    }
    for i in 1..c {
        let f = low[i] / mid[i - 1];
        mid[i] -= f * high[i - 1];
        right[i] = right[i] - right[i - 1] * f;
    }
    let mut inner = vec![ORIGIN; c];
    for i in (0..c).rev() {
        let rest = if i + 1 < c {
            right[i] - inner[i + 1] * high[i]
        } else {
            right[i]
        };
        inner[i] = rest * (1.0 / mid[i]);
    }
    let r0 = (at[1] - at[0]) / (at[2] - at[1]);
    let r1 = (at[n - 1] - at[n - 2]) / (at[n - 2] - at[n - 3]);
    let first = inner[0] * (1.0 + r0) - inner[1] * r0;
    let last = inner[c - 1] * (1.0 + r1) - inner[c - 2] * r1;
    [first].into_iter().chain(inner).chain([last]).collect()
}
