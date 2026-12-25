//! Smooth surfaces near measured points, with their noise taken out

use super::error::{FreeformError, FreeformErrorKind::BadSize};
use super::grid::Grid;
use super::{FreeSurface, LineEnds, SurfaceOptions};
use crate::budget::check_budget;
use crate::tolerance::{JOIN, REACH, is_off};
use crate::trig::pow;
use crate::vector::{ORIGIN, V3};

/// How often the search for the softest surface halves its range
const ROUNDS: usize = 18;

impl FreeSurface {
    /// Smooth surface near measured points, with their noise taken out. No point lies farther from
    /// it than `within`
    ///
    /// It bends as little as that distance allows, so take a little more than the noise of the
    /// points. One stray point needs a larger distance and then lets the whole surface go smoother.
    /// With a distance of 0 it runs through all points
    pub fn near_points(
        points: &[Vec<V3>],
        within: f64,
        ends: SurfaceOptions,
    ) -> Result<Self, FreeformError> {
        if !(0.0..=REACH).contains(&within) {
            return Err(BadSize.into());
        }
        let mut g = Grid::new(points, ends)?;
        if is_off(within) {
            return Ok(g.surface());
        }
        // softer and softer until one more step would leave a point behind
        let mut best = g.points.clone();
        let (mut low, mut high) = (-6.0, 9.0);
        for i in 0..ROUNDS {
            check_budget()?;
            let power = if i == 0 { high } else { (low + high) / 2.0 };
            let soft = g.smoothed(pow(10.0, power));
            if g.strays(&soft) <= within {
                best = soft;
                if i == 0 {
                    break;
                }
                low = power;
            } else {
                high = power;
            }
        }
        g.points = best;
        // points that move together can leave no distance between two rows
        g.measure()?;
        Ok(g.surface())
    }
}

impl Grid {
    /// The largest distance between the points and others in their place
    fn strays(&self, others: &[Vec<V3>]) -> f64 {
        let pairs = others.iter().flatten().zip(self.points.iter().flatten());
        pairs.fold(0.0, |most: f64, (&p, &q)| most.max((p - q).len()))
    }

    /// The points that weigh their distance from the old ones against the change of the bend between
    /// them
    fn smoothed(&self, soft: f64) -> Vec<Vec<V3>> {
        let along = Smoother::new(&self.step_along, self.ends.rows, soft);
        let up = Smoother::new(&self.step_up, self.ends.columns, soft);
        let mut out: Vec<Vec<V3>> = self.points.iter().map(|r| along.smooth(r)).collect();
        let columns = out[0].len();
        for c in 0..columns {
            let line: Vec<V3> = out.iter().map(|r| r[c]).collect();
            for (r, p) in out.iter_mut().zip(up.smooth(&line)) {
                r[c] = p;
            }
        }
        // a tip stays one point, and a flat ring at an end stays flat, so that a lid still fits it
        for r in [0, out.len() - 1] {
            keep_border(&self.points[r], &mut out[r], self.ends.rows);
        }
        for c in [0, columns - 1] {
            let old: Vec<V3> = self.points.iter().map(|r| r[c]).collect();
            let mut line: Vec<V3> = out.iter().map(|r| r[c]).collect();
            keep_border(&old, &mut line, self.ends.columns);
            for (r, p) in out.iter_mut().zip(line) {
                r[c] = p;
            }
        }
        out
    }
}

/// Gives a border after smoothing back what `old` has kept: one point, or the plane of a ring
fn keep_border(old: &[V3], new: &mut [V3], ends: LineEnds) {
    if old.iter().all(|&p| (p - old[0]).len() <= JOIN) {
        let mean = mean_of(new);
        new.fill(mean);
        return;
    }
    let middle = mean_of(old);
    let square = old
        .windows(2)
        .fold(ORIGIN, |sum, w| sum + (w[0] - middle).cross(w[1] - middle));
    if !ends.is_ring() || square.len() <= JOIN {
        return;
    }
    let n = square.unit();
    if old.iter().any(|&p| (p - middle).dot(n).abs() > JOIN) {
        return;
    }
    for p in new {
        *p = *p - n * (*p - middle).dot(n);
    }
}

pub(crate) fn mean_of(points: &[V3]) -> V3 {
    let sum = points.iter().fold(ORIGIN, |sum, &p| sum + p);
    sum * (1.0 / points.len() as f64)
}

/// Triangular half of the equations for smooth points in one direction
///
/// Row `i` holds numbers from column `first[i]` on. All before are zero. In a ring only the last
/// rows are long
struct Smoother {
    first: Vec<usize>,
    rows: Vec<Vec<f64>>,
    ends: LineEnds,
}

impl Smoother {
    /// The sum of squared distances, plus `soft` times the squares of the third differences
    ///
    /// Third differences vanish on a parabola, so a bent sheet keeps its bend up to its edges
    fn new(step: &[f64], ends: LineEnds, soft: f64) -> Self {
        let n = step.len() + usize::from(!ends.is_ring());
        let mut first: Vec<usize> = (0..n).map(|i| i.saturating_sub(3)).collect();
        if ends.is_ring() {
            first[n.saturating_sub(3)..].fill(0);
        }
        let mut rows: Vec<Vec<f64>> = first
            .iter()
            .enumerate()
            .map(|(i, from)| {
                let mut row = vec![0.0; i + 1 - from];
                row[i - from] = 1.0;
                row
            })
            .collect();
        let mean = step.iter().fold(0.0, |sum, s| sum + s / step.len() as f64);
        let count = match ends {
            _ if n < 4 => 0,
            LineEnds::Ring => n,
            LineEnds::Open => n - 3,
        };
        for k in 0..count {
            let mut place = [0.0; 4];
            for j in 0..3 {
                place[j + 1] = place[j] + step[(k + j) % step.len()] / mean;
            }
            let part = [0, 1, 2, 3].map(|j| {
                let others = (0..4).filter(|&m| m != j);
                6.0 / others.fold(1.0, |below, m| below * (place[j] - place[m]))
            });
            for a in 0..4 {
                for b in 0..4 {
                    let (i, j) = ((k + a) % n, (k + b) % n);
                    if j <= i {
                        rows[i][j - first[i]] += soft * part[a] * part[b];
                    }
                }
            }
        }
        // the square root of the matrix, row by row
        for i in 0..n {
            for j in first[i]..=i {
                let mut sum = rows[i][j - first[i]];
                for k in first[i].max(first[j])..j {
                    sum -= rows[i][k - first[i]] * rows[j][k - first[j]];
                }
                rows[i][j - first[i]] = if j == i {
                    sum.max(1e-12).sqrt()
                } else {
                    sum / rows[j][j - first[j]]
                };
            }
        }
        Self { first, rows, ends }
    }

    /// Smooth points in place of `points`. A ring has its first point again at the end
    fn smooth(&self, points: &[V3]) -> Vec<V3> {
        let n = self.rows.len();
        let mut out: Vec<V3> = Vec::with_capacity(n + 1);
        for i in 0..n {
            let (from, row) = (self.first[i], &self.rows[i]);
            let sum = (from..i).fold(points[i], |sum, j| sum - out[j] * row[j - from]);
            out.push(sum * (1.0 / row[i - from]));
        }
        for i in (0..n).rev() {
            let (from, row) = (self.first[i], &self.rows[i]);
            out[i] = out[i] * (1.0 / row[i - from]);
            for j in from..i {
                out[j] = out[j] - out[i] * row[j - from];
            }
        }
        if self.ends.is_ring() {
            out.push(out[0]);
        }
        out
    }
}
