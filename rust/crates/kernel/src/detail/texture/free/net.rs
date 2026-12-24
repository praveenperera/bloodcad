//! The corners of the cells of a texture on a free surface

use super::bent::{Bent, Probe, Reach};
use super::{Area, FreeSkin};

use crate::detail::error::{DetailError, DetailErrorKind};
use crate::detail::stretch::{LEAST_BEND, Tips};
use crate::detail::texture::net::Rise;
use crate::detail::texture::{Ends, Settings, TextureEnd};
use crate::freeform::mesh::{CREASE, Seams};
use crate::freeform::net::Shares;
use crate::skin::{PICK, Span};
use crate::tolerance::JOIN;
use crate::trig::{asin, cos};
use crate::vector::{ORIGIN, V2, V3, v2};
use crate::winding::Surrounding;

/// The most corners that are compared with the facets of the part, each way
const MOST_LOOKS: usize = 200;

/// How much finer than needed a net may turn out to be asked for, as a rounding error
const FINE_ENOUGH: f64 = 1.0 + 1e-9;

/// The steepest lean of a surface at an open end, as the least share that goes upright
const LEAST_RISE: f64 = 0.1;

/// The corners of a net on a free surface
pub(in crate::detail::texture) struct NetGround {
    across: usize,
    up: usize,
    size: V2,
    /// `across + 1` places for each of `up + 1` rows
    at: Vec<V3>,
    /// The direction out of the part at each of them
    out: Vec<V3>,
    /// The directions in which the columns go on beyond the low and the high end
    past: Ends<Vec<V3>>,
    /// How far they lean there
    slope: Ends<f64>,
    /// The direction that stands upright in a print
    pub(in crate::detail::texture) upright: V3,
}

/// What the corners of a net say about its cells
pub(super) struct Fit {
    /// How many times more cells the net needs each way
    pub(super) finer: V2,
    /// The size of the smallest cell as a share of that at the place
    pub(super) least: V2,
    pub(super) largest: V2,
    /// How far the corners of a cell are from square, in degrees
    pub(super) skew: f64,
}

impl Fit {
    pub(super) fn is_too_coarse(&self) -> bool {
        self.finer.x > FINE_ENOUGH || self.finer.y > FINE_ENOUGH
    }

    fn needs(&mut self, finer: V2) {
        self.finer = largest(self.finer, finer);
    }
}

fn largest(a: V2, b: V2) -> V2 {
    v2(a.x.max(b.x), a.y.max(b.y))
}

/// How far a direction leans from the upright one, as a slope of at most 10
fn slope(way: V3, upright: V3) -> f64 {
    way.cross(upright).len() / way.dot(upright).abs().max(LEAST_RISE)
}

/// Up to [`MOST_LOOKS`] lines of a net, with the first and the last one
fn steps(count: usize) -> Vec<usize> {
    let n = count.min(MOST_LOOKS);
    (0..=n).map(|k| k * count / n).collect()
}

impl NetGround {
    /// The number of a corner in the row and the column
    fn corner(&self, i: usize, j: usize) -> usize {
        j * (self.across + 1) + i
    }

    /// A place in space over a corner of the net, or past its ends over a line that goes on
    /// straight. `p` counts in mm from the middle of the map, and other places take the next corner
    pub(in crate::detail::texture) fn over(&self, p: V2, height: f64) -> V3 {
        let half = self.size * 0.5;
        let nearest = |x: f64, half: f64, size: f64, count: usize| {
            let step = ((x + half) / size * count as f64).round();
            step.clamp(0.0, count as f64) as usize
        };
        let i = nearest(p.x, half.x, self.size.x, self.across);
        let j = nearest(p.y, half.y, self.size.y, self.up);
        let k = self.corner(i, j);
        let at = self.at[k] + self.out[k] * height;
        if p.y < -half.y {
            at + self.past.low[i] * (-half.y - p.y)
        } else if p.y > half.y {
            at + self.past.high[i] * (p.y - half.y)
        } else {
            at
        }
    }

    pub(in crate::detail::texture) fn end_slope(&self, y: f64) -> f64 {
        if y < 0.0 {
            self.slope.low
        } else {
            self.slope.high
        }
    }

    /// Whether the columns can go on for a length past the low or the high end of the net without a
    /// fold
    pub(in crate::detail::texture) fn goes_past(&self, y: f64, away: f64, heights: Span) -> bool {
        let (past, row) = if y > 0.0 {
            (&self.past.high, self.up)
        } else {
            (&self.past.low, 0)
        };
        let first = self.corner(0, row);
        heights.ends().into_iter().all(|h| {
            (0..self.across).all(|i| {
                let k = first + i;
                let way = past[i + 1] - past[i];
                let step = self.at[k + 1] - self.at[k] + (self.out[k + 1] - self.out[k]) * h;
                (step + way * away).dot(step) > LEAST_BEND * step.dot(step)
            })
        })
    }

    /// How much wider the cells of each row are than those at the place, in the mean
    pub(super) fn row_widths(&self, cell: f64) -> Vec<f64> {
        (0..=self.up)
            .map(|j| {
                let sum = (0..self.across).fold(0.0, |sum, i| {
                    let k = self.corner(i, j);
                    sum + (self.at[k + 1] - self.at[k]).len()
                });
                sum / (cell * self.across as f64)
            })
            .collect()
    }

    /// How far the facets of a part lie from the surface. Refuses a part that leaves it by more than
    /// 0.1 mm
    ///
    /// A part may end before an open end of the texture does
    pub(super) fn sag(&self, part: &Surrounding, o: &Settings) -> Result<f64, DetailError> {
        let mut most = 0.0_f64;
        let mut stack = Vec::new();
        let rows = steps(self.up);
        for i in steps(self.across) {
            let gaps: Vec<f64> = rows
                .iter()
                .map(|&j| {
                    let at = self.at[self.corner(i, j)];
                    part.nearest2(at, f64::INFINITY, &mut stack).sqrt()
                })
                .collect();
            let (mut from, mut to) = (0, gaps.len());
            if o.ends.low == TextureEnd::Open {
                while from < to && gaps[from] > PICK {
                    from += 1;
                }
            }
            if o.ends.high == TextureEnd::Open {
                while to > from && gaps[to - 1] > PICK {
                    to -= 1;
                }
            }
            if from == to {
                let middle = self.at[self.corner(i, self.up / 2)];
                return Err(DetailErrorKind::OffFace.at(middle));
            }
            for (&gap, &j) in gaps[from..to].iter().zip(&rows[from..to]) {
                if gap > PICK {
                    return Err(DetailErrorKind::OffFace.at(self.at[self.corner(i, j)]));
                }
                most = most.max(gap);
            }
        }
        Ok(most)
    }

    /// Measures the cells of the net, by the bends at its corners
    fn measured(&self, bends: &[Option<Bent>], cell: V2, o: &Settings) -> Fit {
        let mut fit = Fit {
            finer: v2(0.0, 0.0),
            least: v2(f64::INFINITY, f64::INFINITY),
            largest: v2(0.0, 0.0),
            skew: 0.0,
        };
        for j in 0..=self.up {
            for i in 0..=self.across {
                let m = self.corner(i, j);
                let wide = if i < self.across {
                    self.at[m + 1] - self.at[m]
                } else {
                    self.at[m] - self.at[m - 1]
                };
                let tall = if j < self.up {
                    self.at[m + self.across + 1] - self.at[m]
                } else {
                    self.at[m] - self.at[m - self.across - 1]
                };
                let (x, y) = (wide.len(), tall.len());
                let share = v2(x / cell.x, y / cell.y);
                fit.least = v2(fit.least.x.min(share.x), fit.least.y.min(share.y));
                fit.largest = largest(fit.largest, share);
                fit.needs(v2(x / o.cell, y / o.cell));
                let Some(b) = &bends[m] else { continue };
                if x > JOIN && y > JOIN {
                    let skew = asin((wide.dot(tall) / (x * y)).abs().min(1.0));
                    fit.skew = fit.skew.max(skew * 180.0 / std::f64::consts::PI);
                }
                fit.needs(b.finer(v2(x, y), o.tolerance));
            }
        }
        fit
    }

    /// A corner where the surface has an edge. Cells that are fine enough for every bend turn there
    /// all the same
    fn crease(&self, bends: &[Option<Bent>], step: f64) -> Option<V3> {
        let turns = cos(1.5 * step) * CREASE;
        let is_sharp = |m: usize, n: usize| self.out[m].dot(self.out[n]) < turns;
        for j in 0..=self.up {
            for i in 0..=self.across {
                let m = self.corner(i, j);
                if bends[m].is_none() {
                    continue;
                }
                let above = m + self.across + 1;
                if (i < self.across && is_sharp(m, m + 1))
                    || (j < self.up && bends[above].is_some() && is_sharp(m, above))
                {
                    return Some(self.at[m]);
                }
            }
        }
        None
    }

    /// How far the columns lean at both ends
    fn slopes(&self) -> Ends<f64> {
        let steepest = |ways: &[V3]| {
            ways.iter()
                .fold(0.0_f64, |most, &way| most.max(slope(way, self.upright)))
        };
        Ends {
            low: steepest(&self.past.low),
            high: steepest(&self.past.high),
        }
    }
}

impl FreeSkin {
    /// Places a net on the surface, and looks at each of its corners
    pub(super) fn ground(
        &self,
        a: &Area,
        [across, up]: [usize; 2],
        reach: Reach,
        probes: &[Probe],
        o: &Settings,
    ) -> Result<(NetGround, Fit), DetailError> {
        let n = &self.surface.net;
        let rings = Seams::of(&self.surface);
        let side = a.outside.sign();
        let columns = self
            .row
            .places(a.middle.x, side * a.size.x, across, rings.rows);
        let mut rows = self.column.places(a.middle.y, a.size.y, up, rings.columns);
        let tips = match a.rise {
            Rise::Closes => Tips::default(),
            Rise::Ends(tips) => tips,
        };
        // at a tip the row has to be the last one to the last bit
        if tips.low {
            rows[0] = 0.0;
        }
        if tips.high {
            rows[up] = 1.0;
        }
        let shares: Vec<Shares> = columns
            .iter()
            .map(|&u| Shares::at(n.degree_along, &n.stops_along, u))
            .collect();
        let count = (across + 1) * (up + 1);
        let mut g = NetGround {
            across,
            up,
            size: a.size,
            at: Vec::with_capacity(count),
            out: Vec::with_capacity(count),
            past: Ends::default(),
            slope: Ends {
                low: 1.0,
                high: 1.0,
            },
            upright: self.upright(),
        };
        let onwards = |way: V3, sign: f64| {
            if way.len() > JOIN {
                way.unit() * sign
            } else {
                ORIGIN
            }
        };
        let mut bends: Vec<Option<Bent>> = Vec::with_capacity(count);
        for (j, &row) in rows.iter().enumerate() {
            let line = n.line(&Shares::at(n.degree_up, &n.stops_up, row));
            let is_tip = (tips.low && j == 0) || (tips.high && j == up);
            for (&column, share) in columns.iter().zip(&shares) {
                let l = line.look(n.degree_along, share);
                let creased = || DetailErrorKind::Creased.at(l.at);
                let front = match l.front() {
                    Some(front) => front,
                    None if is_tip => {
                        let spot = self.surface.spot(column, row);
                        spot.map_err(|_| creased())?.front.vector()
                    }
                    None => return Err(creased()),
                };
                let face = l.at + front * self.height;
                g.at.push(face);
                g.out.push(front * side);
                if j == 0 {
                    g.past.low.push(onwards(l.up, -1.0));
                }
                if j == up {
                    g.past.high.push(onwards(l.up, 1.0));
                }
                let bent = (!is_tip).then(|| Bent::new(&l, front, reach));
                if bent.as_ref().is_some_and(Bent::folds) {
                    return Err(DetailErrorKind::TooDeep.at(face));
                }
                bends.push(bent);
            }
        }
        let cell = v2(a.size.x / across as f64, a.size.y / up as f64);
        let mut fit = g.measured(&bends, cell, o);
        for p in probes {
            let below = v2(cell.x * p.stretch.x, cell.y * p.stretch.y);
            fit.needs(p.bent.finer(below, o.tolerance));
        }
        if fit.is_too_coarse() {
            return Ok((g, fit));
        }
        if let Some(edge) = g.crease(&bends, o.tolerance.step) {
            return Err(DetailErrorKind::Creased.at(edge));
        }
        if rings.rows {
            g.slope = g.slopes();
        }
        Ok((g, fit))
    }
}
