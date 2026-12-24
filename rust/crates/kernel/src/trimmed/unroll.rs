//! The cuts that open a round or free surface until every outline on it lies flat

use super::error::TrimmedErrorKind::{self, BadOutlines};
use super::rings::{Node, ring_of, rounds};
use super::roll::{Roll, RollRing, Rolled, Tip};
use super::way::Way;
use super::work::{Want, Work};
use crate::curve::by_place;
use crate::faces::FaceNumber;
use crate::ids::{Id, PointId, Table};
use crate::region::polygon_area;
use crate::vector::{V2, V3};

/// Something that lies flat without gaps, or a place on an edge that needs a point for that
pub(super) enum Plan<T> {
    Ready(T),
    Wants(Want),
}

/// Where an outline crosses a line. The face goes on from here along the line, or ends here
#[derive(Clone, Copy)]
struct Cross {
    along: f64,
    node: Node,
    starts: bool,
}

/// Points and where each goes on to
#[derive(Default)]
struct Links {
    ids: Table<Node, PointId>,
    next: Table<Node, Node>,
}

/// Places closer than this to a line lie on it, in mm
const NEAR: f64 = 1e-7;

/// How far a value is past the last line, and the number of that line. A value a hair before a line
/// is on it
fn line_before(x: f64, period: f64) -> (f64, f64) {
    let n = ((x + NEAR) / period).floor();
    (x - n * period, n)
}

impl Links {
    fn push(&mut self, id: PointId, next: Node) -> Node {
        self.ids.push(id);
        self.next.push(next)
    }

    /// Another node at the same point that goes on to the same one
    fn copy(&mut self, of: Node) -> Node {
        self.push(self.ids[of], self.next[of])
    }

    /// Leads from one node over these points to another
    fn lead(&mut self, from: Node, over: impl Iterator<Item = PointId>, to: Node) {
        let mut at = from;
        for id in over {
            let node = self.push(id, to);
            self.next[at] = node;
            at = node;
        }
        self.next[at] = to;
    }

    fn rings(self) -> Vec<Vec<PointId>> {
        rounds(&self.next)
            .into_iter()
            .map(|round| {
                let mut ring: Vec<PointId> = round.into_iter().map(|i| self.ids[i]).collect();
                // the tip and other ends of a seam can follow themselves
                ring.dedup();
                if ring.len() > 1 && ring.first() == ring.last() {
                    ring.pop();
                }
                ring
            })
            .filter(|ring| ring.len() > 1)
            .collect()
    }
}

impl Roll {
    /// Opens the surface along lines until every outline lies flat and closed
    pub(super) fn unrolled(
        &mut self,
        face: FaceNumber,
        rings: &[Vec<PointId>],
        w: &mut Work,
    ) -> Result<Plan<Vec<RollRing>>, TrimmedErrorKind> {
        let mut ids = rings.to_vec();
        let mut done = Vec::new();
        loop {
            let now: Vec<RollRing> = ids.iter().map(|r| self.walked(r, &w.points)).collect();
            let Some(way) = self.way_to_open(&now) else {
                return Ok(Plan::Ready(now));
            };
            if done.contains(&way) {
                return Err(BadOutlines { face });
            }
            done.push(way);
            let sum: i64 = now.iter().map(|o| o.turns[way]).sum();
            // an outline around a cone that has nothing below it has the tip there, and one around a
            // whole ball has both
            let is_whole = now.iter().all(|o| o.turns[way] == 0);
            let mut tips = self.tips();
            tips.retain(|t| {
                way == Way::X && ((sum == -1 && t.above) || (sum == 1 && !t.above) || is_whole)
            });
            let wanted = if is_whole { 0 } else { tips.len() };
            if sum.unsigned_abs() != wanted as u64 {
                return Err(BadOutlines { face });
            }
            let line = self.cuts[way].unwrap_or_else(|| self.best_line(&now, way));
            self.cuts[way] = Some(line);
            match self.opened(&now, way, line, &tips, w) {
                Some(Plan::Ready(next)) => ids = next,
                Some(Plan::Wants(want)) => return Ok(Plan::Wants(want)),
                None => return Err(BadOutlines { face }),
            }
        }
    }

    /// The way that some outline goes around the surface, or none when all lie flat
    fn way_to_open(&self, rings: &[RollRing]) -> Option<Way> {
        if matches!(self.surface, Rolled::Ball(_)) {
            return None;
        }
        [Way::X, Way::Y]
            .into_iter()
            .find(|&way| rings.iter().any(|o| o.turns[way] != 0))
            .or_else(|| {
                // a surface with nothing but holes goes all the way around
                let has_outside = rings.iter().any(|o| polygon_area(&o.at) > 0.0);
                (self.is_closed() && !has_outside).then(|| {
                    if self.period(Way::X).is_some() {
                        Way::X
                    } else {
                        Way::Y
                    }
                })
            })
    }

    /// A line that goes through points which are there anyway, and passes the others at a distance
    fn best_line(&self, rings: &[RollRing], way: Way) -> f64 {
        let period = self.period(way).unwrap_or(1.0);
        let mut all: Vec<f64> = rings
            .iter()
            .flat_map(|o| &o.at)
            .map(|&p| line_before(way.of(p), period).0)
            .collect();
        if all.is_empty() {
            return 0.0;
        }
        let mut good: Vec<f64> = rings
            .iter()
            .filter(|o| o.turns[way] != 0)
            .flat_map(|o| &o.at)
            .map(|&p| way.of(p))
            .collect();
        if good.is_empty() {
            good.clone_from(&all);
        }
        let mut tries: Vec<f64> = good.iter().copied().step_by(good.len() / 48 + 1).collect();
        // the middle of the widest gaps meets no point at all
        all.sort_by(by_place);
        let next = all.iter().skip(1).copied().chain([all[0] + period]);
        let mut gaps: Vec<(f64, f64)> = all
            .iter()
            .zip(next)
            .map(|(&a, b)| (b - a, (b + a) / 2.0))
            .collect();
        gaps.sort_by(|a, b| by_place(&b.0, &a.0));
        tries.extend(gaps.iter().take(8).map(|g| g.1));
        let mut best = (f64::INFINITY, 0.0);
        for line in tries {
            let cost = self.cost(rings, way, line, period);
            if cost < best.0 {
                best = (cost, line);
            }
        }
        best.1
    }

    /// How bad a line is for a cut, less for a better one
    fn cost(&self, rings: &[RollRing], way: Way, line: f64, period: f64) -> f64 {
        let mut cost = 0.0;
        let mut gap = period;
        for o in rings {
            for (i, &at) in o.at.iter().enumerate() {
                let (past, m) = line_before(way.of(at) - line, period);
                let (then, n) = line_before(way.of(self.step_end(o, i)) - line, period);
                let (here, there) = (past.abs() <= NEAR, then.abs() <= NEAR);
                // a step along the line would lie on the seam
                if here && there {
                    cost += 1000.0;
                }
                if m != n && !here && !there {
                    cost += 10.0;
                }
                if !here {
                    gap = gap.min(past).min(period - past);
                }
            }
        }
        // points this close to the line would make needles
        if gap < 1e-3 * period {
            cost += 5.0;
        }
        cost - gap / period
    }

    /// The outlines after a cut along a line across `way`, or none when they do not go around a
    /// piece of the surface
    fn opened(
        &self,
        rings: &[RollRing],
        way: Way,
        line: f64,
        tips: &[Tip],
        w: &mut Work,
    ) -> Option<Plan<Vec<Vec<PointId>>>> {
        let period = self.period(way)?;
        let mut links = Links::default();
        let mut crosses = Vec::new();
        for o in rings {
            for (i, (node, after)) in ring_of(links.ids.len(), o.at.len()).enumerate() {
                links.push(o.ids[i], after);
                let (here, there) = (o.at[i], self.step_end(o, i));
                let (past, m) = line_before(way.of(here) - line, period);
                let (then, l) = line_before(way.of(there) - line, period);
                if m == l {
                    continue;
                }
                if (m - l).abs() > 1.0 {
                    return None;
                }
                let up = l > m;
                let starts = up == (way == Way::X);
                let (at, node) = if up && then.abs() <= NEAR {
                    (there, after)
                } else if !up && past.abs() <= NEAR {
                    (here, node)
                } else {
                    let (from, to) = (o.ids[i], o.ids[(i + 1) % o.ids.len()]);
                    let ends = [w.points[from], w.points[to]];
                    let at = self.crossing(ends, here, way, line + m.max(l) * period);
                    return Some(Plan::Wants(Want { from, to, at }));
                };
                crosses.push(Cross {
                    along: way.other().of(at),
                    node,
                    starts,
                });
            }
        }
        for t in tips {
            let node = Node::new(links.ids.len());
            links.push(w.points.push(t.at), node);
            crosses.push(Cross {
                along: t.y,
                node,
                starts: t.above,
            });
        }
        let other = self.period(way.other());
        if crosses.is_empty() {
            let mut seam = self.seam(way, line, [0.0, other?], w);
            seam.push(w.points.push(self.place(way.place(line, 0.0))));
            let back = seam.iter().rev().copied().collect();
            let mut out: Vec<Vec<PointId>> = rings.iter().map(|o| o.ids.clone()).collect();
            out.extend([seam, back]);
            return Some(Plan::Ready(out));
        }
        if let Some(length) = other {
            for c in &mut crosses {
                c.along = line_before(c.along, length).0;
            }
        }
        crosses.sort_by(|a, b| by_place(&a.along, &b.along));
        // on a ring the face may go on over the place where the count starts anew
        if !crosses[0].starts && other.is_some() {
            crosses.rotate_left(1);
        }
        let (pairs, rest) = crosses.as_chunks::<2>();
        if !rest.is_empty() || pairs.iter().any(|[p, q]| !p.starts || q.starts) {
            return None;
        }
        for &[p, q] in pairs {
            // two cuts at one place have the whole way around between them
            let to = match other {
                Some(length) if q.along <= p.along + NEAR => q.along + length,
                _ => q.along,
            };
            let seam = self.seam(way, line, [p.along, to], w);
            // the seam lies on both sides of the cut, once each way
            let (p2, q2) = (links.copy(p.node), links.copy(q.node));
            links.lead(p.node, seam.iter().copied(), q2);
            links.lead(q.node, seam.iter().rev().copied(), p2);
        }
        Some(Plan::Ready(links.rings()))
    }

    /// The place between two points where a line passes
    fn crossing(&self, [a, b]: [V3; 2], start: V2, way: Way, value: f64) -> V3 {
        let period = self.period(way).unwrap_or(1.0);
        let (mut low, mut high) = (0.0, 1.0);
        let up = way.of(start) < value;
        for _ in 0..60 {
            let t = (low + high) / 2.0;
            let mut x = way.of(self.flat(a + (b - a) * t, Some(start)));
            x += period * ((value - x) / period).round();
            if (x < value) == up {
                low = t;
            } else {
                high = t;
            }
        }
        a + (b - a) * ((low + high) / 2.0)
    }
}
