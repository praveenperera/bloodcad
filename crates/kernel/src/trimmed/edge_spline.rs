//! Splines through space with any degree, knots and weights

use super::knots::{Knots, MOST_DEGREE, check_controls, check_counts, even_weights};
use crate::error::{ShapeError, ShapeErrorKind::Mismatch};
use crate::vector::{ORIGIN, V3};

/// A spline through space with any degree, knots and weights
#[derive(Clone, Debug, PartialEq)]
pub struct EdgeSpline {
    knots: Knots,
    controls: Vec<V3>,
    weights: Vec<f64>,
}

impl EdgeSpline {
    /// A spline whose controls all count alike
    ///
    /// Takes every knot as often as it counts, so there are `degree` + 1 more of them than controls
    ///
    /// Fails with `Mismatch` when the numbers do not fit together or the degree is not from 1 to 25,
    /// and with `Degenerate` when knots go back, or when a piece is more than a billion times
    /// shorter than the whole
    pub fn new(degree: usize, controls: Vec<V3>, knots: &[f64]) -> Result<Self, ShapeError> {
        let alike = vec![1.0; controls.len()];
        Self::weighted(degree, controls, knots, &alike)
    }

    /// A spline with one weight for each control, of which only the ratios count
    ///
    /// Fails like [`new`](Self::new), and with `Degenerate` too when a weight is not above zero or
    /// more than a million times smaller than another
    pub fn weighted(
        degree: usize,
        controls: Vec<V3>,
        knots: &[f64],
        weights: &[f64],
    ) -> Result<Self, ShapeError> {
        check_counts(degree, controls.len(), knots.len())?;
        if weights.len() != controls.len() {
            return Err(Mismatch.into());
        }
        check_controls(&controls)?;
        Ok(Self {
            weights: even_weights(weights)?,
            knots: Knots::new(degree, controls.len(), knots)?,
            controls,
        })
    }

    pub(super) fn knots(&self) -> &Knots {
        &self.knots
    }

    /// The highest power of its pieces
    pub fn degree(&self) -> usize {
        self.knots.degree()
    }

    /// Every knot as often as it counts, from 0 to 1 between the first and the last place
    pub fn knot_row(&self) -> &[f64] {
        self.knots.row()
    }

    /// The points that pull the curve
    pub fn controls(&self) -> &[V3] {
        &self.controls
    }

    /// How much each of them pulls
    pub fn weights(&self) -> &[f64] {
        &self.weights
    }

    /// The point where the knot count is `t`
    pub(super) fn at(&self, t: f64) -> V3 {
        let d = self.knots.degree();
        let low = self.knots.piece(t);
        let knots = self.knots.row();
        let mut row = [ORIGIN; MOST_DEGREE + 1];
        let mut share = [0.0; MOST_DEGREE + 1];
        for (i, k) in (low - d..=low).enumerate() {
            row[i] = self.controls[k] * self.weights[k];
            share[i] = self.weights[k];
        }
        for r in 1..=d {
            for i in (r..=d).rev() {
                let (from, to) = (knots[low - d + i], knots[low + i + 1 - r]);
                let a = if to > from {
                    (t - from) / (to - from)
                } else {
                    0.0
                };
                row[i] = row[i - 1] * (1.0 - a) + row[i] * a;
                share[i] = share[i - 1] * (1.0 - a) + share[i] * a;
            }
        }
        row[d] * (1.0 / share[d])
    }

    /// The numbers between which the spline has no kink, cut finer so that no bend hides between
    /// two of them
    pub(super) fn stops(&self) -> Vec<f64> {
        self.knots.parted(self.knots.degree())
    }

    /// The stops of the part from `a` to `b`, with its ends
    pub(super) fn stops_between(&self, a: f64, b: f64) -> Vec<f64> {
        let mut out = vec![a];
        out.extend(self.stops().into_iter().filter(|&t| t > a && t < b));
        out.push(b);
        out
    }

    /// Where along the spline a place is, and how far from it
    pub(super) fn nearest(&self, stops: &[f64], p: V3) -> (f64, f64) {
        let mut tries: Vec<f64> = stops
            .windows(2)
            .flat_map(|s| [0.0, 1.0, 2.0, 3.0].map(|k| s[0] + (s[1] - s[0]) * k / 4.0))
            .collect();
        tries.extend(stops.last());
        let far: Vec<f64> = tries.iter().map(|&t| self.at(t).distance_to(p)).collect();
        let best = (0..far.len()).fold(0, |best, i| if far[i] < far[best] { i } else { best });
        let last = tries.len() - 1;
        let around = [best.saturating_sub(1), best, (best + 1).min(last)].map(|i| tries[i]);
        let found = self.nearest_from(around, p);
        // the nearest place on a closed curve can lie on the other side of where it starts
        let is_end = best == 0 || best == last;
        if is_end && self.at(tries[0]).distance_to(self.at(tries[last])) <= 1e-4 {
            let across = if best == 0 {
                [last - 1, last, last]
            } else {
                [0, 0, 1]
            };
            let other = self.nearest_from(across.map(|i| tries[i]), p);
            if other.1 < found.1 {
                return other;
            }
        }
        found
    }

    /// The nearest place between two others that `middle` is closer than, or `middle` itself
    fn nearest_from(&self, [mut low, middle, mut high]: [f64; 3], p: V3) -> (f64, f64) {
        let far = |t: f64| self.at(t).distance_to(p);
        for _ in 0..80 {
            let (a, b) = (low + (high - low) * 0.382, low + (high - low) * 0.618);
            if far(a) < far(b) {
                high = b;
            } else {
                low = a;
            }
        }
        let t = (low + high) / 2.0;
        let (found, own) = (far(t), far(middle));
        if found < own {
            (t, found)
        } else {
            (middle, own)
        }
    }
}
