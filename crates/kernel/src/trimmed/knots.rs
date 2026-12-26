//! Knots and weights of splines with any degree

use crate::error::{
    ShapeError,
    ShapeErrorKind::{Degenerate, Mismatch, OutOfReach},
};
use crate::vector::V3;

/// The highest degree of a spline
pub(super) const MOST_DEGREE: usize = 25;

/// Weights differ by at most this many times. Those of real parts differ by 2, and beyond this one
/// all of a bend hides in a step too short to look at
const MOST_WEIGHT: f64 = 1e6;

/// The length of a spline is at most this many times that of a piece. More is a damaged number
const MOST_KNOT_PARTS: f64 = 1e9;

/// One value for each control that counts at a place
pub(super) type Shares<T> = [T; MOST_DEGREE + 1];

/// How a spline counts from its start to its end, with every knot as often as it is there
///
/// It counts from `low` to `high`, and the knots can go on beyond those
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Knots {
    degree: usize,
    row: Vec<f64>,
    low: f64,
    high: f64,
}

/// How much each control from number `first` on counts at a place, and how fast that changes
#[derive(Clone, Copy)]
pub(super) struct Mix {
    pub(super) first: usize,
    pub(super) share: Shares<f64>,
    pub(super) slope: Shares<f64>,
}

/// The same weights with 1 as the largest, as only their ratios matter
pub(super) fn even_weights(weights: &[f64]) -> Result<Vec<f64>, ShapeError> {
    if !weights.iter().all(|&w| w > 0.0 && w.is_finite()) {
        return Err(Degenerate.into());
    }
    let most = weights.iter().fold(0.0f64, |most, &w| most.max(w));
    if weights.iter().any(|w| w / most < 1.0 / MOST_WEIGHT) {
        return Err(Degenerate.into());
    }
    Ok(weights.iter().map(|w| w / most).collect())
}

/// Fails unless all controls are numbers in reach
pub(super) fn check_controls(controls: &[V3]) -> Result<(), ShapeError> {
    if controls.iter().all(|p| p.is_in_reach()) {
        Ok(())
    } else {
        Err(OutOfReach.into())
    }
}

/// Fails unless a spline of a degree can have so many controls and knots
pub(super) fn check_counts(degree: usize, controls: usize, knots: usize) -> Result<(), ShapeError> {
    let fits =
        (1..=MOST_DEGREE).contains(&degree) && controls > degree && knots == controls + degree + 1;
    if fits { Ok(()) } else { Err(Mismatch.into()) }
}

impl Knots {
    /// The same knots with the spline from 0 to 1, as only the ratios of its pieces matter
    ///
    /// Fails with `Degenerate` when they go back or a piece is too short
    pub(super) fn new(degree: usize, controls: usize, knots: &[f64]) -> Result<Self, ShapeError> {
        check_counts(degree, controls, knots.len())?;
        let (start, long) = (knots[degree], knots[controls] - knots[degree]);
        let is_long = long > 0.0 && long.is_finite();
        if !is_long {
            return Err(Degenerate.into());
        }
        let row: Vec<f64> = knots.iter().map(|k| (k - start) / long).collect();
        let is_good = row.iter().all(|k| k.is_finite())
            && knots.windows(2).zip(row.windows(2)).all(|(k, own)| {
                k[0] == k[1] || (k[0] < k[1] && own[1] - own[0] >= 1.0 / MOST_KNOT_PARTS)
            });
        if !is_good {
            return Err(Degenerate.into());
        }
        let (low, high) = (row[degree], row[controls]);
        Ok(Self {
            degree,
            row,
            low,
            high,
        })
    }

    /// The same row, of which only the part from `low` to `high` is there
    ///
    /// An end that rounding put beside a knot is that knot, as no piece may be so short
    pub(super) fn with_ends(self, (low, high): (f64, f64)) -> Self {
        let on_knot = |t: f64| {
            let is_same = |k: &f64| (k - t).abs() < 1.0 / MOST_KNOT_PARTS;
            self.row.iter().copied().find(is_same).unwrap_or(t)
        };
        let (low, high) = (on_knot(low), on_knot(high));
        Self { low, high, ..self }
    }

    pub(super) fn degree(&self) -> usize {
        self.degree
    }

    pub(super) fn low(&self) -> f64 {
        self.low
    }

    pub(super) fn high(&self) -> f64 {
        self.high
    }

    pub(super) fn long(&self) -> f64 {
        self.high - self.low
    }

    pub(super) fn control_count(&self) -> usize {
        self.row.len() - self.degree - 1
    }

    /// All knots, from 0 to 1 between the first and the last place of the whole spline
    pub(super) fn row(&self) -> &[f64] {
        &self.row
    }

    /// Whether the spline uses its full knot span and has clamped end multiplicities (`degree + 1`)
    pub(super) fn is_clamped_full(&self) -> bool {
        let d = self.degree;
        let n = self.control_count();
        (self.low - self.row[d]).abs() <= 1e-12
            && (self.high - self.row[n]).abs() <= 1e-12
            && self.row[..=d]
                .iter()
                .all(|&k| (k - self.low).abs() <= 1e-12)
            && self.row[n..]
                .iter()
                .all(|&k| (k - self.high).abs() <= 1e-12)
    }

    /// The last knot that is not above `t`, among those that start a piece
    pub(super) fn piece(&self, t: f64) -> usize {
        let (mut low, mut high) = (self.degree, self.control_count() - 1);
        while low < high {
            let middle = (low + high).div_ceil(2);
            if self.row[middle] <= t {
                low = middle;
            } else {
                high = middle - 1;
            }
        }
        low
    }

    /// How much each control counts at `t`
    pub(super) fn mix(&self, t: f64) -> Mix {
        let d = self.degree;
        let mut low = self.piece(t);
        // at the end of the row the last piece can be without length, and the whole has some
        while self.row[low + 1] <= self.row[low] {
            low -= 1;
        }
        let mut out = Mix {
            first: low - d,
            share: [0.0; MOST_DEGREE + 1],
            slope: [0.0; MOST_DEGREE + 1],
        };
        out.share[0] = 1.0;
        for j in 1..=d {
            let mut kept = 0.0;
            for i in 0..j {
                let (from, to) = (self.row[low + 1 + i - j], self.row[low + 1 + i]);
                let part = out.share[i] / (to - from);
                if j == d {
                    out.slope[i] -= j as f64 * part;
                    out.slope[i + 1] += j as f64 * part;
                }
                out.share[i] = kept + (to - t) * part;
                kept = (t - from) * part;
            }
            out.share[j] = kept;
        }
        out
    }

    /// Numbers from end to end that cut every piece between two knots into so many parts
    ///
    /// No piece can leave a line and come back at each of them if there are as many parts as its
    /// degree
    pub(super) fn parted(&self, parts: usize) -> Vec<f64> {
        let mut out = vec![self.low];
        for i in self.degree..self.control_count() {
            let (a, b) = (self.row[i].max(self.low), self.row[i + 1].min(self.high));
            if b > a {
                out.extend((1..=parts).map(|k| {
                    if k == parts {
                        b
                    } else {
                        a + (b - a) * k as f64 / parts as f64
                    }
                }));
            }
        }
        out
    }
}
