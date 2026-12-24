//! Small systems of linear equations, for how far a mate misses

use crate::trig::hypot;

/// How every miss changes with every freedom, one row for each miss
#[derive(Clone, Debug)]
pub(super) struct Slopes {
    values: Vec<f64>,
    rows: usize,
    columns: usize,
}

/// The size of a list of numbers as one vector
pub(super) fn size_of(values: impl IntoIterator<Item = f64>) -> f64 {
    values.into_iter().fold(0.0, hypot)
}

impl Slopes {
    pub(super) fn zero(rows: usize, columns: usize) -> Self {
        Self {
            values: vec![0.0; rows * columns],
            rows,
            columns,
        }
    }

    fn at(&self, row: usize, column: usize) -> f64 {
        self.values[row * self.columns + column]
    }

    pub(super) fn set(&mut self, row: usize, column: usize, value: f64) {
        self.values[row * self.columns + column] = value;
    }

    /// The smallest step that reduces the miss
    ///
    /// Solves `(J Jᵀ + damping²) y = wanted` by Cholesky and returns `Jᵀ y`, or nothing when
    /// rounding leaves the matrix without a positive pivot
    #[expect(
        clippy::needless_range_loop,
        reason = "the rows and columns of the triangle go by number in the formulas"
    )]
    pub(super) fn damped_step(&self, wanted: &[f64], damping: f64) -> Option<Vec<f64>> {
        let rows = self.rows;
        let mut low = vec![vec![0.0; rows]; rows];
        for r in 0..rows {
            for c in 0..=r {
                let mut sum = if r == c { damping * damping } else { 0.0 };
                for k in 0..self.columns {
                    sum += self.at(r, k) * self.at(c, k);
                }
                for k in 0..c {
                    sum -= low[r][k] * low[c][k];
                }
                low[r][c] = if r == c {
                    if !(sum > 0.0 && sum.is_finite()) {
                        return None;
                    }
                    sum.sqrt()
                } else {
                    sum / low[c][c]
                };
            }
        }
        let mut y = wanted.to_vec();
        for r in 0..rows {
            for k in 0..r {
                y[r] -= low[r][k] * y[k];
            }
            y[r] /= low[r][r];
        }
        for r in (0..rows).rev() {
            for k in r + 1..rows {
                y[r] -= low[k][r] * y[k];
            }
            y[r] /= low[r][r];
        }
        let along = |c: usize| (0..rows).fold(0.0, |sum, r| sum + self.at(r, c) * y[r]);
        Some((0..self.columns).map(along).collect())
    }

    /// How many columns are independent, without those that `is_left_out` names. The slopes come
    /// from central differences, so each column is scaled to length one first
    pub(super) fn rank_without(&self, is_left_out: impl Fn(usize) -> bool) -> usize {
        let scaled = |c: usize| {
            let column: Vec<f64> = (0..self.rows).map(|r| self.at(r, c)).collect();
            let size = size_of(column.iter().copied());
            (size > NO_SLOPE).then(|| column.iter().map(|v| v / size).collect::<Vec<_>>())
        };
        let mut left: Vec<Vec<f64>> = (0..self.columns)
            .filter(|&c| !is_left_out(c))
            .filter_map(scaled)
            .collect();
        let mut rank = 0;
        loop {
            let largest = left
                .iter()
                .map(|column| (size_of(column.iter().copied()), column))
                .reduce(|best, next| if next.0 > best.0 { next } else { best });
            let Some((size, column)) = largest.filter(|(size, _)| *size >= NO_SLOPE) else {
                return rank;
            };
            let axis: Vec<f64> = column.iter().map(|v| v / size).collect();
            rank += 1;
            for column in &mut left {
                let along = column
                    .iter()
                    .zip(&axis)
                    .fold(0.0, |sum, (a, b)| sum + a * b);
                for (v, a) in column.iter_mut().zip(&axis) {
                    *v -= along * a;
                }
            }
        }
    }
}

/// A slope below this is only the error of the differences
const NO_SLOPE: f64 = 1e-5;

#[cfg(test)]
mod tests {
    use super::*;

    fn slopes<const C: usize>(rows: &[[f64; C]]) -> Slopes {
        Slopes {
            values: rows.iter().flatten().copied().collect(),
            rows: rows.len(),
            columns: C,
        }
    }

    #[test]
    fn a_step_solves_the_equations_with_the_least_change() {
        // x + y = 2 leaves one freedom, and the shortest answer shares it evenly
        let j = slopes(&[[1.0, 1.0, 0.0], [0.0, 0.0, 4.0]]);
        let step = j.damped_step(&[2.0, 8.0], 1e-9).unwrap();
        for (found, want) in step.iter().zip([1.0, 1.0, 2.0]) {
            assert!((found - want).abs() < 1e-12);
        }
        // the same equation twice has no pivot without damping
        let twice = slopes(&[[1.0, 2.0], [1.0, 2.0]]);
        assert_eq!(twice.damped_step(&[1.0, 1.0], 0.0), None);
    }

    #[test]
    fn the_rank_counts_independent_columns_of_any_scale() {
        let j = slopes(&[[1e-3, 2.0, 0.0, 1e-9], [0.0, 0.0, 700.0, 0.0]]);
        assert_eq!(j.rank_without(|_| false), 2);
        assert_eq!(j.rank_without(|c| c == 2), 1);
        assert_eq!(j.rank_without(|c| c < 3), 0);
    }
}
