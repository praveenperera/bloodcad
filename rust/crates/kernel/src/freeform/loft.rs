//! Smooth surfaces through outlines, one after the other

mod ends;
mod marks;
mod outline;
mod pull;
mod rows;

use super::error::{
    FreeformError,
    FreeformErrorKind::{BadSize, Bulges, Doubled, NotClosed, TooFine, Uneven},
};
use super::grid::{Grid, cubic_poles, poles_between, stops_after};
use super::net::{Net, Pole};
use super::{FreeSurface, LineEnds, SurfaceOptions};
use crate::budget::Limit;
use crate::bulge::{Bulge, LOFT_BULGE, LoftReach, Ring, side_gap};
use crate::error::ShapeErrorKind::OutOfReach;
use crate::path::{Ends, slopes_over};
use crate::plane::Direction;
use crate::tolerance::SPECK;
use crate::vector::V3;
use crate::wire::Wire;
use ends::{Side, leg, legs, mean_gap};
use marks::{Columns, Marks};
use outline::{Outline, Track, face_onward};

/// The loft leaves its outlines and guides by no more than this
const HOLD: f64 = 0.002;
/// A guide touches an outline that is this close
const TOUCH: f64 = 0.01;
/// Columns that one loft may have
const MOST_COLUMNS: usize = 1536;
/// The most by which a direction at an end may be stretched
const MOST_PULL: f64 = 100.0;
/// Steps of a piece of a curve that is compared with a line
const PIECE_STEPS: usize = 32;

/// How a loft begins at its first outline or ends at its last one
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum LoftEnd {
    /// As the outlines nearby suggest
    #[default]
    Free,
    /// Everywhere in this direction, which points onward along the loft. The way of an upright wall
    /// is [`Direction::Z`]
    Along(Direction),
    /// Leaning outward by so many degrees from the way square to the outline, seen along the loft.
    /// 0 goes on from a straight wall, and a negative number narrows
    Leaning(f64),
    /// A tip beyond the outline, like that of a cone
    Point(V3),
    /// A tip that is smooth and level there, like the top of a dome
    Round(V3),
}

impl LoftEnd {
    fn tip(self) -> Option<V3> {
        match self {
            Self::Point(p) | Self::Round(p) => Some(p),
            Self::Free | Self::Along(_) | Self::Leaning(_) => None,
        }
    }
}

/// How a [guided loft](FreeSurface::loft) begins, ends and runs in between
#[derive(Clone, Debug, PartialEq)]
pub struct GuidedLoftOptions {
    /// How it leaves the first outline
    pub start: LoftEnd,
    /// How it arrives at the last one
    pub end: LoftEnd,
    /// How far the direction at the start reaches, if it has one. 2 keeps it about twice as long as
    /// 1
    pub start_pull: f64,
    /// The same at the end
    pub end_pull: f64,
    /// Smooth curves from the first outline or tip to the last one that the surface follows. Each
    /// has to touch every outline. Close to a guide the surface leaves the outlines as the guide
    /// does, not as `start` and `end` say
    pub guides: Vec<Wire>,
    /// How far the loft may grow wider or narrower than all of its outlines, go farther to the side,
    /// or past the first or the last one, in mm. Between two outlines a smooth surface swells before
    /// it leans in to the next one. With guides nothing is refused, because they say how the sides
    /// run
    pub bulge: f64,
}

impl Default for GuidedLoftOptions {
    fn default() -> Self {
        Self {
            start: LoftEnd::Free,
            end: LoftEnd::Free,
            start_pull: 1.0,
            end_pull: 1.0,
            guides: Vec::new(),
            bulge: LOFT_BULGE,
        }
    }
}

impl GuidedLoftOptions {
    fn has_good_sizes(&self) -> bool {
        let is_pull = |p: f64| p > 0.0 && p <= MOST_PULL;
        is_pull(self.start_pull) && is_pull(self.end_pull) && self.bulge >= 0.0
    }
}

impl FreeSurface {
    /// Smooth surface through outlines, one after the other, with a say in how it begins and ends
    ///
    /// All outlines are closed, or all are open. They join by the share of the way around from where
    /// they lie closest, or corner by corner if all have the same number of corners. The front is
    /// outside. [`filled`](Self::filled) makes a solid of it, and
    /// [`with_thickness`](Self::with_thickness) a wall. One outline is enough if there is a tip
    ///
    /// Fails with [`Bulges`](super::error::FreeformErrorKind::Bulges) where it would leave the range
    /// of its outlines by more than `bulge`. More outlines there, or a direction at the end, keep it
    /// in
    ///
    /// Fails with [`Astray`](super::error::FreeformErrorKind::Astray) where a guide does not touch
    /// an outline. brepjs calls guides `rails`
    pub fn loft<'a>(
        outlines: impl IntoIterator<Item = &'a Wire>,
        options: &GuidedLoftOptions,
    ) -> Result<Self, FreeformError> {
        let outlines: Vec<&Wire> = outlines.into_iter().collect();
        if outlines.is_empty() || !options.has_good_sizes() {
            return Err(BadSize.into());
        }
        let is_closed = outlines[0].is_closed();
        if let Some(w) = outlines.iter().find(|w| w.is_closed() != is_closed) {
            return Err(NotClosed.at(w.first_place()));
        }
        let mut rings = outlines
            .iter()
            .map(|w| Outline::new(w, is_closed))
            .collect::<Result<Vec<_>, _>>()?;
        face_onward(&mut rings, options.start.tip(), options.end.tip());
        let (marks, rings) = Marks::new(rings, options)?;
        let mut columns = marks.columns();
        // the guides pull the surface when the columns already hold the outlines
        let mut is_guided = false;
        loop {
            let mut plan = Plan::new(&rings, columns.clone(), options)?;
            if is_guided {
                plan = plan.guided(&marks)?;
            }
            let s = plan.surface()?;
            let is_coarse = plan.coarse(&s, &rings);
            let more = is_coarse.iter().filter(|&&c| c).count();
            if more > 0 {
                if columns.at.len() + more > MOST_COLUMNS {
                    return Err(TooFine.into());
                }
                columns = columns.split(&is_coarse);
            } else if is_guided {
                return Ok(s);
            } else if marks.guides.is_empty() {
                return match plan.bulge(&s.net, options, &rings)? {
                    Some(Bulge { at, by }) => Err(Bulges { by }.at(at)),
                    None => Ok(s),
                };
            } else {
                is_guided = true;
            }
        }
    }
}

/// Points of all rows, and which of them are the outlines, with the slopes at the first and the
/// last one, before they become a surface
struct Plan {
    rows: Vec<Vec<V3>>,
    start: Option<Vec<V3>>,
    end: Option<Vec<V3>>,
    columns: Columns,
    is_closed: bool,
    /// The row of each outline
    ring_rows: Vec<usize>,
}

impl Plan {
    fn new(
        rings: &[Track],
        columns: Columns,
        options: &GuidedLoftOptions,
    ) -> Result<Self, FreeformError> {
        let count = columns.at.len();
        let mut rows: Vec<Vec<V3>> = Vec::with_capacity(rings.len() + 2);
        rows.extend(options.start.tip().map(|p| vec![p; count]));
        let first_ring = rows.len();
        rows.extend(
            rings
                .iter()
                .map(|r| columns.at.iter().map(|&u| r.at(u)).collect()),
        );
        rows.extend(options.end.tip().map(|p| vec![p; count]));
        let n = rows.len();
        if n < 2 {
            return Err(Uneven.into());
        }
        if !rows.iter().flatten().all(|p| p.is_in_reach()) {
            return Err(OutOfReach.into());
        }
        let last_ring = &rings[rings.len() - 1];
        let mut start = options
            .start
            .ways(&rings[0], &columns.at, &rows[1], Side::First)?;
        let mut end = options
            .end
            .ways(last_ring, &columns.at, &rows[n - 2], Side::Last)?;
        // the mean distance between rows is the measure of all slopes
        let first_step = mean_gap(&rows[0], &rows[1]);
        let last_step = mean_gap(&rows[n - 2], &rows[n - 1]);
        for (step, row) in [(first_step, 0), (last_step, n - 1)] {
            if step <= SPECK {
                return Err(Doubled.at(rows[row][0]));
            }
        }
        for j in 0..count {
            let one = rows[1][j] - rows[0][j];
            let other = rows[n - 1][j] - rows[n - 2][j];
            let from = start.as_mut().map(|s| &mut s[j]);
            let to = end.as_mut().map(|e| &mut e[j]);
            let [a, b] = match (&from, &to) {
                (Some(s), Some(e)) if n == 2 => legs(one, s.unit(), e.unit()),
                _ => [
                    from.as_ref().map_or(0.0, |s| leg(one, s.unit())),
                    to.as_ref().map_or(0.0, |e| leg(other, e.unit())),
                ],
            };
            if let Some(s) = from {
                *s = *s * (a * options.start_pull / first_step);
            }
            if let Some(e) = to {
                *e = *e * (b * options.end_pull / last_step);
            }
        }
        Ok(Self {
            rows,
            start,
            end,
            columns,
            is_closed: rings[0].line.is_closed,
            ring_rows: (first_ring..first_ring + rings.len()).collect(),
        })
    }

    fn surface(&self) -> Result<FreeSurface, FreeformError> {
        let breaks = &self.columns.breaks;
        let is_smooth = self.is_closed && breaks.is_empty();
        let ends = SurfaceOptions {
            rows: if is_smooth {
                LineEnds::Ring
            } else {
                LineEnds::Open
            },
            columns: LineEnds::Open,
        };
        let g = Grid::new(&self.rows, ends)?;
        let rows = g.points.len();
        let line = |points: &[V3]| broken_poles(&g.step_along, points, ends.rows, breaks);
        let wide: Vec<Vec<V3>> = g.points.iter().map(|r| line(r)).collect();
        let [first, last] = [&self.start, &self.end].map(|slopes| {
            slopes.as_ref().map(|s| {
                let mut s = s.clone();
                if is_smooth {
                    s.push(s[0]);
                }
                line(&s)
            })
        });
        let along = 3 * g.step_along.len() + 1;
        let up = 3 * (rows - 1) + 1;
        let mut poles = vec![Pole::NONE; along * up];
        for c in 0..along {
            let places: Vec<V3> = wide.iter().map(|r| r[c]).collect();
            let from = first.as_ref().map(|s| s[c]);
            let to = last.as_ref().map(|s| s[c]);
            let slopes = if from.is_none() && to.is_none() {
                slopes_over(&g.step_up, &places, Ends::Open)
            } else {
                led_slopes(&g.step_up, &places, from, to)
            };
            let column = poles_between(&g.step_up, &places, &slopes);
            for (r, p) in column.into_iter().enumerate() {
                poles[r * along + c] = Pole::plain(p);
            }
        }
        Ok(FreeSurface {
            net: Net {
                poles,
                along,
                up,
                degree_up: 3,
                degree_along: 3,
                stops_up: stops_after(&g.step_up),
                stops_along: stops_after(&g.step_along),
            },
            ends,
            may_crease: !breaks.is_empty(),
        })
    }

    /// Where the surface leaves the range of its outlines by more than the options allow
    ///
    /// A direction that was asked for may lead out of it to the side, so the way there counts as an
    /// outline
    fn bulge(
        &self,
        net: &Net,
        options: &GuidedLoftOptions,
        rings: &[Track],
    ) -> Result<Option<Bulge>, Limit> {
        let n = self.columns.at.len();
        let spans = self.rows.len() - 1;
        let has_first = options.start.tip().is_some();
        let has_last = options.end.tip().is_some();
        let is_tip = |k: usize| k == 0 && has_first || k == spans && has_last;
        let all: Vec<Ring> = self
            .rows
            .iter()
            .enumerate()
            .map(|(k, points)| Ring {
                points,
                is_tip: is_tip(k),
            })
            .collect();
        // an open outline has no inside, so nothing says to which side it may not go
        let normals: Vec<V3> = if self.is_closed {
            rings.iter().map(|r| r.line.normal).collect()
        } else {
            Vec::new()
        };
        let row: Vec<Vec<V3>> = (0..net.up)
            .map(|r| (0..n).map(|j| net.pole(r, 3 * j).at).collect())
            .collect();
        let mut handles: Vec<Ring> = Vec::new();
        if self.start.is_some() {
            handles.push(Ring {
                points: &row[1],
                is_tip: has_first,
            });
        }
        if self.end.is_some() {
            handles.push(Ring {
                points: &row[net.up - 2],
                is_tip: has_last,
            });
        }
        let mut reach = LoftReach::new(&[n], &all, &normals, &handles);
        for k in 0..spans {
            let poles = [0, 1, 2, 3].map(|i| row[3 * k + i].as_slice());
            reach.look(poles, is_tip(k) || is_tip(k + 1), options.bulge)?;
        }
        Ok(reach.beyond(options.bulge))
    }

    /// The steps between columns in which the surface leaves an outline
    fn coarse(&self, s: &FreeSurface, rings: &[Track]) -> Vec<bool> {
        let steps = (s.net.along - 1) / 3;
        (0..steps)
            .map(|j| {
                let (from, to) = (self.columns.at[j], self.columns.after(j));
                self.ring_rows.iter().zip(rings).any(|(&r, ring)| {
                    let q = [0, 1, 2, 3].map(|k| s.net.pole(3 * r, 3 * j + k).at);
                    let line: Vec<V3> = (0..=PIECE_STEPS)
                        .map(|k| ring.at(from + (to - from) * k as f64 / PIECE_STEPS as f64))
                        .collect();
                    piece_gap(q, &line) > HOLD
                })
            })
            .collect()
    }
}

/// Like [`cubic_poles`], but with a corner at every point in `breaks`
pub(crate) fn broken_poles(
    step: &[f64],
    points: &[V3],
    ends: LineEnds,
    breaks: &[usize],
) -> Vec<V3> {
    if breaks.is_empty() {
        return cubic_poles(step, points, ends.into());
    }
    let mut out = vec![points[0]];
    let mut from = 0;
    for i in 1..points.len() {
        if i + 1 < points.len() && !breaks.contains(&i) {
            continue;
        }
        // marks of several outlines may lie close together, so the ends must bear very uneven steps
        let (steps, part) = (&step[from..i], &points[from..=i]);
        let slopes = led_slopes(steps, part, None, None);
        out.extend_from_slice(&poles_between(steps, part, &slopes)[1..]);
        from = i;
    }
    out
}

/// Slopes of a smooth curve through points, with those at the ends given or free. A free end bends
/// evenly
fn led_slopes(step: &[f64], points: &[V3], first: Option<V3>, last: Option<V3>) -> Vec<V3> {
    let rise: Vec<V3> = points
        .windows(2)
        .zip(step)
        .map(|(w, s)| (w[1] - w[0]) * (1.0 / s))
        .collect();
    let end = rise.len();
    if end == 1 && first.is_none() && last.is_none() {
        return vec![rise[0]; 2];
    }
    // one line of the equations per point, solved from the first to the last and back
    let mut over: Vec<f64> = Vec::with_capacity(end + 1);
    let mut right: Vec<V3> = Vec::with_capacity(end + 1);
    for i in 0..=end {
        let (low, own, high, sum) = if i == 0 {
            match first {
                Some(s) => (0.0, 1.0, 0.0, s),
                None => (0.0, 1.0, 1.0, rise[0] * 2.0),
            }
        } else if i == end {
            match last {
                Some(s) => (0.0, 1.0, 0.0, s),
                None => (1.0, 1.0, 0.0, rise[end - 1] * 2.0),
            }
        } else {
            (
                step[i],
                2.0 * (step[i - 1] + step[i]),
                step[i - 1],
                rise[i - 1] * (3.0 * step[i]) + rise[i] * (3.0 * step[i - 1]),
            )
        };
        let (left, sum) = if i > 0 {
            (own - low * over[i - 1], sum - right[i - 1] * low)
        } else {
            (own, sum)
        };
        over.push(high / left);
        right.push(sum * (1.0 / left));
    }
    for i in (0..end).rev() {
        right[i] = right[i] - right[i + 1] * over[i];
    }
    right
}

/// The place on a cubic at a share of its way
fn cubic_at([a, b, c, d]: [V3; 4], t: f64) -> V3 {
    let s = 1.0 - t;
    a * (s * s * s) + b * (3.0 * s * s * t) + c * (3.0 * s * t * t) + d * (t * t * t)
}

/// How far one piece of a spline and a stretch of a curve, given by many places on it, leave each
/// other
///
/// Both ways, so that a rib between the ends of the piece counts as well
fn piece_gap(q: [V3; 4], line: &[V3]) -> f64 {
    let own: Vec<V3> = (0..=PIECE_STEPS)
        .map(|k| cubic_at(q, k as f64 / PIECE_STEPS as f64))
        .collect();
    let leaves = |from: &[V3], to: &[V3]| {
        from[1..from.len() - 1].iter().fold(0.0, |most: f64, &p| {
            let gap = to
                .windows(2)
                .fold(f64::INFINITY, |gap, w| gap.min(side_gap(p, w[0], w[1])));
            most.max(gap)
        })
    };
    leaves(&own, line).max(leaves(line, &own))
}
