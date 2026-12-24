//! Smooth surfaces pulled by control points, with degrees, weights and knots

use super::error::{
    FreeformError, FreeformErrorKind,
    FreeformErrorKind::{BadDegree, BadKnots, BadWeight, TooFine, Uneven},
};
use super::net::{MOST_DEGREE, Net, Pole};
use super::{FreeSurface, LineEnds, MOST_SPOTS, SurfaceOptions};
use crate::error::ShapeErrorKind::OutOfReach;
use crate::tolerance::REACH;
use crate::vector::V3;

/// Degrees, weights and knots of [`FreeSurface::from_controls`]
#[derive(Clone, Debug, PartialEq)]
pub struct ControlOptions {
    /// Degree within a row, from 1 to 9. A degree of 1 gives straight lines from point to point
    pub degree_along: usize,
    /// Degree from row to row
    pub degree_up: usize,
    /// How strongly each control point pulls, in the same rows as the points. All 1 when left out
    pub weights: Option<Vec<Vec<f64>>>,
    /// How the rows and columns end. A ring does not repeat its first point
    pub ends: SurfaceOptions,
    /// Where the pieces within a row begin and end. An open row of `n` points needs `n + degree + 1`
    /// numbers that never fall, with repeated ones written out. A ring needs `n + 1`, for one round.
    /// A number may stand there as often as the degree says, and at the ends of an open row once
    /// more. The first and the last of a ring are the same place and count as one. In an open row
    /// the surface runs from number `degree` to number `n`, counted from 0, and each has to differ
    /// from its neighbor in there, or the first or last point would not pull at all.
    /// Left out, all pieces are equally long, and open rows begin and end at their first and last
    /// point
    pub knots_along: Option<Vec<f64>>,
    /// The same from row to row
    pub knots_up: Option<Vec<f64>>,
}

impl Default for ControlOptions {
    fn default() -> Self {
        Self {
            degree_along: 3,
            degree_up: 3,
            weights: None,
            ends: SurfaceOptions::default(),
            knots_along: None,
            knots_up: None,
        }
    }
}

/// Knots of one direction, checked. `stops` are the different ones where the curve runs, from its
/// start to its end
pub(crate) struct Knots {
    knots: Vec<f64>,
    stops: Vec<f64>,
    degree: usize,
}

impl Knots {
    fn new(
        count: usize,
        degree: usize,
        ends: LineEnds,
        given: Option<&[f64]>,
    ) -> Result<Self, FreeformErrorKind> {
        let least = match ends {
            LineEnds::Open => degree + 1,
            LineEnds::Ring => 3,
        };
        if !(1..=MOST_DEGREE).contains(&degree) || count < least {
            return Err(BadDegree);
        }
        let knots = match ends {
            LineEnds::Open => match given {
                Some(g) => g.to_vec(),
                None => (0..count + degree + 1)
                    .map(|i| i.max(degree).min(count) as f64)
                    .collect(),
            },
            LineEnds::Ring => {
                let round = match given {
                    Some(g) => g.to_vec(),
                    None => (0..=count).map(|i| i as f64).collect(),
                };
                if round.len() != count + 1 {
                    return Err(BadKnots);
                }
                check_knots(&round)?;
                let length = round[count] - round[0];
                // the same knots again, before and after the round. Those at its end are the start
                // of the next one, also after rounding
                (0..count + 2 * degree + 1)
                    .map(|i| {
                        let k = i + count * degree - degree;
                        let turns = (k / count) as f64 - degree as f64;
                        if round[k % count] < round[count] {
                            round[k % count] + length * turns
                        } else {
                            round[0] + length * (turns + 1.0)
                        }
                    })
                    .collect()
            }
        };
        if ends == LineEnds::Open && knots.len() != count + degree + 1 {
            return Err(BadKnots);
        }
        check_knots(&knots)?;
        let end = knots.len() - 1 - degree;
        let is_torn = |first: usize| knots[first] == knots[first + degree];
        // more of one number than the degree tear the surface apart, and a ring has no ends where
        // they would not. One more at the end of an open row still holds on to its last point, and
        // two more let go of it
        let may_tear = match ends {
            LineEnds::Open => {
                if knots[degree] == knots[degree + 1] || knots[end - 1] == knots[end] {
                    return Err(BadKnots);
                }
                degree + 1..end - degree
            }
            LineEnds::Ring => 0..knots.len() - degree,
        };
        if may_tear.into_iter().any(is_torn) {
            return Err(BadKnots);
        }
        let mut stops = knots[degree..=end].to_vec();
        stops.dedup();
        if stops.len() < 2 {
            return Err(BadKnots);
        }
        Ok(Self {
            knots,
            stops,
            degree,
        })
    }

    /// The poles of each piece, where neighbors share the one between them
    fn pieces(&self, poles: &[Pole]) -> Vec<Pole> {
        let mut out = Vec::with_capacity((self.stops.len() - 1) * self.degree + 1);
        let mut last = self.degree;
        for w in self.stops.windows(2) {
            // the last knot that is not above the start of the piece
            while self.knots[last + 1] <= w[0] {
                last += 1;
            }
            let shared = usize::from(!out.is_empty());
            for j in shared..=self.degree {
                out.push(self.pole(poles, last, w[0], w[1], j));
            }
        }
        out
    }

    /// Pole `j` of the piece from `a` to `b`: the curve asked at `b` for `j` of its arguments and at
    /// `a` for the others
    fn pole(&self, poles: &[Pole], last: usize, a: f64, b: f64, j: usize) -> Pole {
        let d = self.degree;
        let mut row: Vec<Pole> = (0..=d)
            .map(|i| poles[(last - d + i) % poles.len()])
            .collect();
        for r in 1..=d {
            let t = if r <= j { b } else { a };
            for i in (r..=d).rev() {
                let (low, high) = (self.knots[last - d + i], self.knots[last + i + 1 - r]);
                row[i] = row[i - 1].mix(row[i], (t - low) / (high - low));
            }
        }
        row[d]
    }

    /// The stops as shares of the whole way
    fn shares(&self) -> Vec<f64> {
        let last = self.stops.len() - 1;
        let start = self.stops[0];
        let length = self.stops[last] - start;
        let mut out: Vec<f64> = self.stops.iter().map(|s| (s - start) / length).collect();
        out[last] = 1.0;
        out
    }
}

fn check_knots(knots: &[f64]) -> Result<(), FreeformErrorKind> {
    let in_reach = knots.iter().all(|k| k.abs() <= REACH);
    if in_reach && knots.is_sorted() {
        Ok(())
    } else {
        Err(BadKnots)
    }
}

/// The control points with their weights
fn weighted(
    controls: &[Vec<V3>],
    weights: Option<&[Vec<f64>]>,
) -> Result<Vec<Vec<Pole>>, FreeformError> {
    let columns = controls.first().map_or(0, Vec::len);
    if columns == 0 {
        return Err(Uneven.into());
    }
    if columns > MOST_SPOTS / controls.len() {
        return Err(TooFine.into());
    }
    if weights.is_some_and(|w| w.len() != controls.len()) {
        return Err(Uneven.into());
    }
    let row = |(r, points): (usize, &Vec<V3>)| {
        let own = weights.map(|w| w[r].as_slice());
        if points.len() != columns || own.is_some_and(|w| w.len() != columns) {
            return Err(Uneven.into());
        }
        let pole = |(c, &at): (usize, &V3)| {
            let weight = own.map_or(1.0, |w| w[c]);
            let is_good = weight > 0.0 && weight <= REACH;
            if !is_good {
                Err(BadWeight.at(at))
            } else if at.is_in_reach() {
                Ok(Pole {
                    at: at * weight,
                    weight,
                })
            } else {
                Err(OutOfReach.into())
            }
        };
        points.iter().enumerate().map(pole).collect()
    };
    controls.iter().enumerate().map(row).collect()
}

impl FreeSurface {
    /// Smooth surface pulled by control points, a NURBS surface
    ///
    /// It runs through the corners of an open grid, and near the other points. brepjs calls this
    /// `nurbsSurface`
    pub fn from_controls(
        controls: &[Vec<V3>],
        options: &ControlOptions,
    ) -> Result<Self, FreeformError> {
        let grid = weighted(controls, options.weights.as_deref())?;
        let (rows, columns) = (grid.len(), grid[0].len());
        let ends = options.ends;
        let knots_along = options.knots_along.as_deref();
        let knots_along = Knots::new(columns, options.degree_along, ends.rows, knots_along)?;
        let knots_up = options.knots_up.as_deref();
        let knots_up = Knots::new(rows, options.degree_up, ends.columns, knots_up)?;
        let wide: Vec<Vec<Pole>> = grid.iter().map(|r| knots_along.pieces(r)).collect();
        let along = wide[0].len();
        let up = (knots_up.stops.len() - 1) * options.degree_up + 1;
        if along > MOST_SPOTS / up {
            return Err(TooFine.into());
        }
        let mut poles = vec![Pole::NONE; along * up];
        for c in 0..along {
            let line: Vec<Pole> = wide.iter().map(|r| r[c]).collect();
            for (r, p) in knots_up.pieces(&line).into_iter().enumerate() {
                poles[r * along + c] = p;
            }
        }
        Ok(Self {
            net: Net {
                poles,
                along,
                up,
                degree_up: options.degree_up,
                degree_along: options.degree_along,
                stops_up: knots_up.shares(),
                stops_along: knots_along.shares(),
            },
            ends,
            may_crease: true,
        })
    }
}
