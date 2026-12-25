//! How guides pull the surface between the outlines

use super::ends::{Side, angles, is_tip, mean_gap, ordered, turn_of, turned};
use super::marks::Marks;
use super::outline::{Stop, Track};
use super::rows::{Row, Rows, between, say};
use super::{HOLD, PIECE_STEPS, Plan, TOUCH, cubic_at, piece_gap};
use crate::curve::by_place;
use crate::freeform::error::{
    FreeformError,
    FreeformErrorKind::{Astray, Crosses, Doubled, TooFine},
};
use crate::freeform::net::Net;
use crate::tolerance::SPECK;
use crate::trig::{atan2, exp, ln};
use crate::vector::{V3, v3};

/// A step from an end that is short enough to tell how fast something changes there
const BRINK: f64 = 1e-3;
/// Rows that guides may ask for
const MOST_ROWS: usize = 1024;
/// How often the rows may get closer
const ROUNDS: usize = 12;

/// A guide with its column
struct Lead {
    track: Track,
    column: usize,
    /// By how much it misses each row. The outlines stay as they are, so the guide gives way
    off: Vec<V3>,
}

/// The surface between the outlines before its guides pull it
struct Base {
    net: Net,
    columns: Vec<f64>,
    is_closed: bool,
    leads: Vec<Lead>,
    /// The shares of the way around at the columns of the guides
    places: Vec<f64>,
}

/// The surface with its guides
struct Pull {
    base: Base,
    /// How much faster than the loft allows each column moves away at the first and at the last row
    early: Option<Vec<V3>>,
    late: Option<Vec<V3>>,
}

impl Base {
    fn spans(&self) -> usize {
        self.net.stops_up.len() - 1
    }

    fn place(&self, row: Row, column: usize) -> V3 {
        let q = [0, 1, 2, 3].map(|k| self.net.pole(3 * row.span + k, 3 * column).at);
        cubic_at(q, row.way)
    }

    /// The place on a guide that the surface goes through
    fn lead(&self, l: &Lead, Row { span, way: t }: Row) -> V3 {
        let (from, to) = (self.net.stops_up[span], self.net.stops_up[span + 1]);
        l.track.at(from + (to - from) * t) - l.off[span] * (1.0 - t) - l.off[span + 1] * t
    }

    /// How far each guide lies from the surface that it pulls
    fn miss(&self, row: Row) -> Vec<V3> {
        self.leads
            .iter()
            .map(|l| self.lead(l, row) - self.place(row, l.column))
            .collect()
    }

    /// What the guides have at their own columns, spread smoothly over all
    fn spread(&self, values: &[V3]) -> Vec<V3> {
        between(&self.places, values, &self.columns, self.is_closed)
    }

    /// For each column how much a guide has a say there: 1 on the guide, 0 halfway to the next one
    fn say(&self) -> Vec<f64> {
        say(&self.places, &self.columns, self.is_closed)
    }

    /// How fast each guide pulls away from the surface at the first row, or comes back to it at the
    /// last one. A pull is 0 at the outlines themselves
    fn rates(&self, side: Side) -> Vec<V3> {
        let (span, near, far) = match side {
            Side::First => (0, BRINK, 2.0 * BRINK),
            Side::Last => (self.spans() - 1, 1.0 - BRINK, 1.0 - 2.0 * BRINK),
        };
        let one = self.miss(Row { span, way: near });
        let two = self.miss(Row { span, way: far });
        one.into_iter()
            .zip(two)
            .map(|(one, two)| match side {
                Side::First => (one * 4.0 - two) * (0.5 / BRINK),
                Side::Last => (two - one * 4.0) * (0.5 / BRINK),
            })
            .collect()
    }

    /// How fast each column leaves the first row, or arrives at the last one, before the guides
    /// pull
    fn ways(&self, side: Side) -> Vec<V3> {
        let row = match side {
            Side::First => 0,
            Side::Last => 3 * self.spans() - 1,
        };
        (0..self.columns.len())
            .map(|j| (self.net.pole(row + 1, 3 * j).at - self.net.pole(row, 3 * j).at) * 3.0)
            .collect()
    }

    /// How much faster each column moves than it should beside an outline, where the direction was
    /// asked for
    ///
    /// `rates` is how fast each guide pulls away there. Only close to a guide the loft turns with it
    fn excess(&self, rates: &[V3]) -> Vec<V3> {
        self.spread(rates)
            .into_iter()
            .zip(self.say())
            .map(|(all, say)| all * (1.0 - say))
            .collect()
    }

    /// The same at a tip, where all columns start from one point
    ///
    /// There they have to turn together, or some would cross. So each guide turns and stretches the
    /// way of its own column, and between two guides the angle and the stretch change smoothly. At a
    /// tip that has to be level a guide may end a little steep, and takes only its own column along
    fn excess_at_tip(
        &self,
        rates: &[V3],
        ways: &[V3],
        tip: V3,
        is_level: bool,
    ) -> Result<Vec<V3>, FreeformError> {
        let n = ways.len();
        let normal = turn_of(ways);
        let level = |v: V3| v - normal * v.dot(normal);
        let flat: Vec<V3> = ways.iter().map(|&w| level(w)).collect();
        // the angle in x and the logarithm of the stretch in y
        let turns: Vec<V3> = self
            .leads
            .iter()
            .zip(rates)
            .map(|(l, &rate)| {
                let from = flat[l.column];
                let to = from + level(rate);
                let angle = atan2(from.cross(to).dot(normal), from.dot(to));
                v3(angle, ln(to.len().max(SPECK) / from.len()), 0.0)
            })
            .collect();
        let twist = self.spread(&turns);
        let angle = angles(&flat, normal);
        // counted on beyond the last column, which is one turn later
        let later = |j: usize, turn: f64| if j < n { 0.0 } else { turn };
        let mut goal = flat.clone();
        for (k, l) in self.leads.iter().enumerate() {
            let first = l.column;
            let last = match self.leads.get(k + 1) {
                Some(next) => next.column,
                None => self.leads[0].column + n,
            };
            let stretch: Vec<f64> = (first..=last)
                .map(|j| angle[j % n] + twist[j % n].x + later(j, angle[n]))
                .collect();
            // guides that arrive in another order than they pass the outline
            let is_onward = stretch[last - first] > stretch[0];
            if !is_onward {
                return Err(Crosses.at(tip));
            }
            let places: Vec<f64> = (first..=last)
                .map(|j| self.columns[j % n] + later(j, 1.0))
                .collect();
            let even = ordered(&stretch, &places);
            for j in first..last {
                let own = j % n;
                let turn = even[j - first] - angle[own] - later(j, angle[n]);
                goal[own] = turned(flat[own], normal, turn) * exp(twist[own].y);
            }
        }
        let (all, say) = (self.spread(rates), self.say());
        Ok((0..n)
            .map(|j| {
                let share = if is_level { say[j] } else { 1.0 };
                flat[j] + all[j] - goal[j] - normal * (all[j].dot(normal) * share)
            })
            .collect())
    }
}

impl Pull {
    /// The row at a share of the way from one outline to the next, pulled by the guides
    fn row(&self, row: Row) -> Vec<V3> {
        let Row { span, way: t } = row;
        let mut moved = self.base.spread(&self.base.miss(row));
        if span == 0
            && let Some(e) = &self.early
        {
            for (m, &e) in moved.iter_mut().zip(e) {
                *m = *m - e * (t * (1.0 - t) * (1.0 - t));
            }
        }
        if span + 1 == self.base.spans()
            && let Some(e) = &self.late
        {
            for (m, &e) in moved.iter_mut().zip(e) {
                *m = *m + e * (t * t * (1.0 - t));
            }
        }
        moved
            .into_iter()
            .enumerate()
            .map(|(j, m)| self.base.place(row, j) + m)
            .collect()
    }

    /// The steps in which the surface leaves a guide
    fn coarse(&self, rows: &Rows, net: &Net) -> Vec<bool> {
        rows.at
            .iter()
            .enumerate()
            .map(|(i, &Row { span, way })| {
                let size = rows.size(i);
                self.base.leads.iter().any(|l| {
                    let q = [0, 1, 2, 3].map(|k| net.pole(3 * i + k, 3 * l.column).at);
                    let line: Vec<V3> = (0..=PIECE_STEPS)
                        .map(|k| {
                            let way = way + size * k as f64 / PIECE_STEPS as f64;
                            self.base.lead(l, Row { span, way })
                        })
                        .collect();
                    piece_gap(q, &line) > HOLD
                })
            })
            .collect()
    }
}

impl Plan {
    /// The same rows with more between them, moved so that the surface follows the guides
    ///
    /// Each guide pulls its own column, and what lies between two guides moves by a smooth mean of
    /// both
    pub(super) fn guided(&self, marks: &Marks) -> Result<Self, FreeformError> {
        let net = self.surface()?.net;
        let spans = self.rows.len() - 1;
        let leads = self.leads(marks, &net)?;
        let mut steps = Rows::first(leads.iter().map(|l| &l.track), &net.stops_up);
        let columns = &self.columns.at;
        let base = Base {
            places: leads.iter().map(|l| columns[l.column]).collect(),
            net,
            columns: columns.clone(),
            is_closed: self.is_closed,
            leads,
        };
        let excess = |side: Side, row: &[V3], asked: &Option<Vec<V3>>| {
            if is_tip(row) {
                let rates = base.rates(side);
                let ways = base.ways(side);
                return base
                    .excess_at_tip(&rates, &ways, row[0], asked.is_some())
                    .map(Some);
            }
            Ok(asked.as_ref().map(|_| base.excess(&base.rates(side))))
        };
        let early = excess(Side::First, &self.rows[0], &self.start)?;
        let late = excess(Side::Last, &self.rows[spans], &self.end)?;
        let pull = Pull { base, early, late };
        for _ in 0..ROUNDS {
            // the outlines themselves stay as they are
            let mut rows: Vec<Vec<V3>> = steps
                .at
                .iter()
                .map(|&r| {
                    if r.way == 0.0 {
                        self.rows[r.span].clone()
                    } else {
                        pull.row(r)
                    }
                })
                .collect();
            rows.push(self.rows[spans].clone());
            let n = rows.len();
            let made = Self {
                start: Some(speed_at(
                    &pull,
                    Side::First,
                    [&rows[0], &rows[1]],
                    steps.size(0),
                )?),
                end: Some(speed_at(
                    &pull,
                    Side::Last,
                    [&rows[n - 1], &rows[n - 2]],
                    steps.size(n - 2),
                )?),
                rows,
                columns: self.columns.clone(),
                is_closed: self.is_closed,
                ring_rows: self.ring_rows.iter().map(|&r| steps.row_of(r)).collect(),
            };
            let is_coarse = pull.coarse(&steps, &made.surface()?.net);
            let more = is_coarse.iter().filter(|&&c| c).count();
            if more == 0 {
                return Ok(made);
            }
            if n + more > MOST_ROWS {
                break;
            }
            steps = steps.split(&is_coarse);
        }
        Err(TooFine.into())
    }

    /// The guides in the order of their columns
    fn leads(&self, marks: &Marks, net: &Net) -> Result<Vec<Lead>, FreeformError> {
        // counted from the first column, as the columns are
        let mut guides: Vec<_> = marks.guides.iter().map(|g| (marks.place(g.u), g)).collect();
        guides.sort_by(|a, b| by_place(&a.0, &b.0));
        let mut leads: Vec<Lead> = Vec::with_capacity(guides.len());
        for (u, g) in guides {
            let (mut column, mut gap) = (0, f64::INFINITY);
            for (j, at) in self.columns.at.iter().enumerate() {
                let own = (at - u).abs();
                if own < gap {
                    (column, gap) = (j, own);
                }
            }
            let off = g
                .passes
                .iter()
                .zip(&self.rows)
                .map(|(&pass, row)| g.line.along(pass) - row[column])
                .collect();
            let stops = net
                .stops_up
                .iter()
                .zip(&g.passes)
                .map(|(&u, &pass)| Stop::new(u, pass))
                .collect();
            let track = Track::new(g.line.clone(), stops, |_| false);
            if let Some(last) = leads.last().filter(|l| l.column == column) {
                // two guides in one place are one guide, or they contradict each other
                if let Some(q) = last.track.parting(&track) {
                    return Err(Astray.at(q));
                }
                continue;
            }
            leads.push(Lead { track, column, off });
        }
        Ok(leads)
    }
}

/// The way in or out, by the parabola through three rows close to the end
///
/// `size` is the share of the way between two outlines that the step at the end takes
fn speed_at(
    pull: &Pull,
    side: Side,
    [edge, next]: [&[V3]; 2],
    size: f64,
) -> Result<Vec<V3>, FreeformError> {
    let (span, from, to) = match side {
        Side::First => (0, 0.0, 1.0),
        Side::Last => (pull.base.spans() - 1, 1.0, -1.0),
    };
    let row = |way: f64| pull.row(Row { span, way });
    let (one, two) = (row(from + to * BRINK), row(from + to * 2.0 * BRINK));
    let step = mean_gap(next, edge);
    let is_apart = step > SPECK;
    if !is_apart {
        return Err(Doubled.at(edge[0]));
    }
    let share = to * size / (2.0 * BRINK * step);
    Ok(edge
        .iter()
        .zip(one.into_iter().zip(two))
        .map(|(&edge, (one, two))| (one * 4.0 - two - edge * 3.0) * share)
        .collect())
}

impl Track {
    /// Where two curves that pass the outlines in the same places lie apart between them
    fn parting(&self, other: &Self) -> Option<V3> {
        const LOOKS: u32 = 32;
        // a small bump is a curve of its own, so look at places within each curve of both
        let mut stops = vec![0.0, 1.0];
        for t in [self, other] {
            stops.extend(t.line.joints.iter().map(|&j| t.u_of(j)));
        }
        stops.sort_by(by_place);
        stops
            .windows(2)
            .flat_map(|w| {
                (0..=LOOKS).map(|i| {
                    let share = f64::from(i) / f64::from(LOOKS);
                    (w[0] + (w[1] - w[0]) * share).clamp(0.0, 1.0)
                })
            })
            .map(|v| (self.at(v), other.at(v)))
            .find(|&(p, q)| (q - p).len() > TOUCH)
            .map(|(_, q)| q)
    }
}
