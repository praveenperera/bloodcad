//! Damped least squares for the rules of a sketch

use super::{Condition, MET};
use crate::budget::{Limit, step};
use crate::vector::{V2, v2};

/// How far a point moves to see how the errors change, in mm
pub(super) const NUDGE: f64 = 1e-6;

/// All rules of a sketch
pub(super) struct Conditions<'a>(pub(super) &'a [Condition]);

/// A dense matrix as rows of the same length
type Matrix = Vec<Vec<f64>>;

fn square_sum(errors: &[f64]) -> f64 {
    errors.iter().fold(0.0, |sum, e| sum + e * e)
}

impl Conditions<'_> {
    pub(super) fn errors(&self, at: &[V2]) -> Vec<f64> {
        self.0.iter().flat_map(|r| r.errors(at)).collect()
    }

    /// How fast each error changes with each coordinate, one row per error
    pub(super) fn slopes(&self, at: &[V2]) -> Result<Matrix, Limit> {
        let mut rows = Matrix::new();
        let mut moved = at.to_vec();
        for rule in self.0 {
            step(2 * at.len())?;
            let first = rows.len();
            rows.extend(rule.errors(at).map(|_| vec![0.0; 2 * at.len()]));
            for p in rule.rows() {
                for (axis, way) in [v2(NUDGE, 0.0), v2(0.0, NUDGE)].into_iter().enumerate() {
                    moved[p] = at[p] + way;
                    let high = rule.errors(&moved);
                    moved[p] = at[p] - way;
                    let low = rule.errors(&moved);
                    moved[p] = at[p];
                    // a point can appear twice in one rule, and the second visit gives the same
                    for (row, (high, low)) in rows[first..].iter_mut().zip(high.zip(low)) {
                        row[2 * p + axis] = (high - low) / (2.0 * NUDGE);
                    }
                }
            }
        }
        Ok(rows)
    }
}

/// The places after steps that each make the errors smaller, until they are met or nothing helps
pub(super) fn moved_until_met(rules: &Conditions<'_>, guesses: &[V2]) -> Result<Vec<V2>, Limit> {
    let mut at = guesses.to_vec();
    let mut errors = rules.errors(&at);
    let mut damping = 1e-3;
    for _ in 0..200 {
        if square_sum(&errors) <= MET * MET * 1e-4 {
            break;
        }
        let slopes = rules.slopes(&at)?;
        let by = solved(normal_equations(&slopes, &errors, 2 * at.len(), damping)?)?;
        let tried: Vec<V2> = at
            .iter()
            .zip(by.as_chunks().0)
            .map(|(&p, &[x, y])| p + v2(x, y))
            .collect();
        let next = rules.errors(&tried);
        if square_sum(&next) < square_sum(&errors) {
            at = tried;
            errors = next;
            damping = (damping / 10.0).max(1e-14);
        } else {
            damping *= 10.0;
            if damping > 1e12 {
                break;
            }
        }
    }
    Ok(at)
}

/// The equations for the step that lowers all errors the most. The last column holds the right side
fn normal_equations(
    slopes: &Matrix,
    errors: &[f64],
    unknowns: usize,
    damping: f64,
) -> Result<Matrix, Limit> {
    (0..unknowns)
        .map(|i| {
            step(slopes.len())?;
            let mut row = vec![0.0; unknowns + 1];
            for (slope, error) in slopes.iter().zip(errors) {
                if slope[i] == 0.0 {
                    continue;
                }
                step(unknowns)?;
                for (sum, other) in row.iter_mut().zip(slope) {
                    *sum += slope[i] * other;
                }
                row[unknowns] -= slope[i] * error;
            }
            row[i] += damping;
            Ok(row)
        })
        .collect()
}

/// Takes `factor` times one row from another, from a column on
fn take_from(row: &mut [f64], factor: f64, other: &[f64], from: usize) {
    for (x, y) in row[from..].iter_mut().zip(&other[from..]) {
        *x -= factor * y;
    }
}

/// Solves a positive definite system
fn solved(mut m: Matrix) -> Result<Vec<f64>, Limit> {
    let n = m.len();
    for i in 0..n {
        let (above, below) = m.split_at_mut(i + 1);
        let pivot = &above[i];
        for row in below {
            let factor = row[i] / pivot[i];
            if factor == 0.0 {
                continue;
            }
            step(n)?;
            take_from(row, factor, pivot, i);
        }
    }
    let mut found = vec![0.0; n];
    for i in (0..n).rev() {
        let sum = (i + 1..n).fold(m[i][n], |sum, j| sum - m[i][j] * found[j]);
        found[i] = sum / m[i][i];
    }
    Ok(found)
}

/// The number of independent rows
pub(super) fn rank(mut m: Matrix) -> Result<usize, Limit> {
    let mut found = 0;
    for column in 0..m.first().map_or(0, Vec::len) {
        if found == m.len() {
            break;
        }
        step(m.len())?;
        let size = |row: &Vec<f64>| row[column].abs();
        // the first of the largest
        let best = (found + 1..m.len()).fold(found, |best, i| {
            if size(&m[i]) > size(&m[best]) {
                i
            } else {
                best
            }
        });
        if size(&m[best]) < 1e-6 {
            continue;
        }
        m.swap(found, best);
        let (above, below) = m.split_at_mut(found + 1);
        let pivot = &above[found];
        for row in below {
            step(row.len())?;
            let factor = row[column] / pivot[column];
            take_from(row, factor, pivot, column);
        }
        found += 1;
    }
    Ok(found)
}
