//! Smooth surfaces through every point of a grid

use super::error::{
    FreeformError,
    FreeformErrorKind::{Doubled, TooFine, Uneven},
};
use super::net::{Net, Pole};
use super::{FreeSurface, LineEnds, MOST_SPOTS, SurfaceOptions};
use crate::error::ShapeErrorKind::OutOfReach;
use crate::path::{Ends, slopes_over};
use crate::tolerance::SPECK;
use crate::vector::V3;

impl From<LineEnds> for Ends {
    fn from(ends: LineEnds) -> Self {
        match ends {
            LineEnds::Open => Self::Open,
            LineEnds::Ring => Self::Closed,
        }
    }
}

/// Points of a grid with the distances that all rows and all columns share
///
/// A ring has its first line again at the end
#[derive(Clone, Debug)]
pub(crate) struct Grid {
    /// Row by row
    pub(crate) points: Vec<Vec<V3>>,
    pub(crate) step_up: Vec<f64>,
    pub(crate) step_along: Vec<f64>,
    pub(crate) ends: SurfaceOptions,
}

impl Grid {
    pub(crate) fn new(points: &[Vec<V3>], ends: SurfaceOptions) -> Result<Self, FreeformError> {
        let least = |e: LineEnds| if e.is_ring() { 3 } else { 2 };
        let columns = points.first().map_or(0, Vec::len);
        let is_even = points.iter().all(|r| r.len() == columns);
        if points.len() < least(ends.columns) || columns < least(ends.rows) {
            return Err(Uneven.into());
        }
        if columns > MOST_SPOTS / points.len() {
            return Err(TooFine.into());
        }
        if !is_even {
            return Err(Uneven.into());
        }
        if !points.iter().flatten().all(|p| p.is_in_reach()) {
            return Err(OutOfReach.into());
        }
        let mut all = points.to_vec();
        if ends.rows.is_ring() {
            for r in &mut all {
                r.push(r[0]);
            }
        }
        if ends.columns.is_ring() {
            all.push(all[0].clone());
        }
        let mut g = Self {
            points: all,
            step_up: Vec::new(),
            step_along: Vec::new(),
            ends,
        };
        g.measure()?;
        Ok(g)
    }

    /// Takes the distances between rows and columns as the mean over all points
    pub(crate) fn measure(&mut self) -> Result<(), FreeformError> {
        let columns = self.points[0].len();
        self.step_up = self
            .points
            .windows(2)
            .map(|w| {
                let gaps = w[0].iter().zip(&w[1]).map(|(&p, &q)| (q - p).len());
                mean_step(gaps, columns).ok_or_else(|| Doubled.at(w[1][0]))
            })
            .collect::<Result<_, _>>()?;
        self.step_along = (1..columns)
            .map(|c| {
                let gaps = self.points.iter().map(|r| (r[c] - r[c - 1]).len());
                mean_step(gaps, self.points.len()).ok_or_else(|| Doubled.at(self.points[0][c]))
            })
            .collect::<Result<_, _>>()?;
        Ok(())
    }

    /// The surface whose cubics have their borders at the points
    pub(crate) fn surface(&self) -> FreeSurface {
        let rows = self.points.len();
        // every row becomes a row of poles, and then every column of those the same way
        let wide: Vec<Vec<V3>> = self
            .points
            .iter()
            .map(|r| cubic_poles(&self.step_along, r, self.ends.rows.into()))
            .collect();
        let along = 3 * self.step_along.len() + 1;
        let up = 3 * (rows - 1) + 1;
        let mut poles = vec![Pole::NONE; along * up];
        for c in 0..along {
            let places: Vec<V3> = wide.iter().map(|r| r[c]).collect();
            let column = cubic_poles(&self.step_up, &places, self.ends.columns.into());
            for (r, p) in column.into_iter().enumerate() {
                poles[r * along + c] = Pole::plain(p);
            }
        }
        FreeSurface {
            net: Net {
                poles,
                along,
                up,
                degree_up: 3,
                degree_along: 3,
                stops_up: stops_after(&self.step_up),
                stops_along: stops_after(&self.step_along),
            },
            ends: self.ends,
            may_crease: false,
        }
    }
}

/// The mean of some distances, unless it is too small to tell two lines apart
fn mean_step(gaps: impl Iterator<Item = f64>, count: usize) -> Option<f64> {
    let sum = gaps.fold(0.0, |sum, gap| sum + gap);
    (sum > SPECK * count as f64).then_some(sum / count as f64)
}

/// The poles of the cubics between the points of a smooth curve
pub(crate) fn cubic_poles(step: &[f64], points: &[V3], ends: Ends) -> Vec<V3> {
    poles_between(step, points, &slopes_over(step, points, ends))
}

/// The poles of the cubics between points with given slopes
pub(crate) fn poles_between(step: &[f64], points: &[V3], slopes: &[V3]) -> Vec<V3> {
    let mut out = Vec::with_capacity(3 * step.len() + 1);
    out.push(points[0]);
    for (i, &s) in step.iter().enumerate() {
        out.push(points[i] + slopes[i] * (s / 3.0));
        out.push(points[i + 1] - slopes[i + 1] * (s / 3.0));
        out.push(points[i + 1]);
    }
    out
}

/// Shares of the whole way at which the steps end, from 0 to 1
pub(crate) fn stops_after(step: &[f64]) -> Vec<f64> {
    let all = step.iter().fold(0.0, |sum, s| sum + s);
    let mut way = 0.0;
    let mut out = Vec::with_capacity(step.len() + 1);
    out.push(0.0);
    for s in step {
        way += s;
        out.push(way / all);
    }
    out[step.len()] = 1.0;
    out
}

impl FreeSurface {
    /// Smooth surface through every point of a grid, given row by row
    ///
    /// Direction and bend carry on through all points. The first or the last row may be one point
    /// again and again, which closes the surface there, such as at the top of a dome
    pub fn through(points: &[Vec<V3>], ends: SurfaceOptions) -> Result<Self, FreeformError> {
        Grid::new(points, ends).map(|g| g.surface())
    }

    /// Smooth surface through points that a function gives for each place
    ///
    /// `f` gets the share of the way along the columns and the rows, from 0 to 1: the first number
    /// grows within a row, the second from row to row. A ring stops one step before 1
    pub fn along(
        rows: usize,
        columns: usize,
        ends: SurfaceOptions,
        f: impl Fn(f64, f64) -> V3,
    ) -> Result<Self, FreeformError> {
        if rows < 2 || columns < 2 {
            return Err(Uneven.into());
        }
        if columns > MOST_SPOTS / rows {
            return Err(TooFine.into());
        }
        let steps = |count: usize, e: LineEnds| (count - usize::from(!e.is_ring())) as f64;
        let (wide, high) = (steps(columns, ends.rows), steps(rows, ends.columns));
        let points: Vec<Vec<V3>> = (0..rows)
            .map(|r| {
                (0..columns)
                    .map(|c| f(c as f64 / wide, r as f64 / high))
                    .collect()
            })
            .collect();
        Self::through(&points, ends)
    }
}
