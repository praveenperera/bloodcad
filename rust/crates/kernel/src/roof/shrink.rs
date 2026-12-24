//! An outline whose sides all move in at the same speed until nothing is left

use std::f64::consts::TAU;
use std::mem::take;

use super::SkeletonLine;
use crate::budget::check_budget;
use crate::error::{ShapeError, ShapeErrorKind::Tangled};
use crate::ids::{Id, PointId, Table, id};
use crate::region::Region;
use crate::trig;
use crate::vector::{V2, V3, v2};

/// Corners of a shrinking outline that come closer than this have met, in mm
const MET: f64 = 1e-7;

id! {
    /// One side of the outline
    FrontId
}

/// A corner of the shrinking outline between the front it ends and the one it starts
#[derive(Clone, Copy)]
struct Eave {
    at: V2,
    place: PointId,
    enters: FrontId,
    leaves: FrontId,
}

/// One side of the outline after a step, between two places
#[derive(Clone, Copy)]
struct Remnant {
    from: PointId,
    to: PointId,
    front: FrontId,
}

/// The surface that the sides sweep, with time as its height, and the lines between them
pub(super) struct Swept {
    pub(super) places: Table<PointId, V3>,
    pub(super) strips: Vec<[PointId; 3]>,
    pub(super) lines: Vec<SkeletonLine>,
}

/// What is left of the outline while all sides move in together, and what they have swept
struct Shrinking {
    /// The way that each side runs. It moves to its left, one mm per mm of time
    fronts: Table<FrontId, V2>,
    rings: Vec<Vec<Eave>>,
    time: f64,
    swept: Swept,
}

/// Moves all sides in until nothing is left
///
/// The places begin with the corners of the outline, in order. Fails with `Tangled` where the
/// sides meet in a way that rounding makes unclear
pub(super) fn shrink_away(flat: &Region) -> Result<Swept, ShapeError> {
    let mut s = Shrinking::of(flat);
    // every meeting ends a side or parts a ring, so more steps mean that nothing moves on
    let most = 4 * s.fronts.len() + 16;
    for _ in 0..most {
        if s.rings.is_empty() {
            return Ok(s.swept);
        }
        check_budget()?;
        let step = s.next_meeting();
        if !step.is_finite() {
            return Err(s.stuck());
        }
        s.advance(step)?;
    }
    Err(s.stuck())
}

fn pairs<T: Copy>(ring: &[T]) -> impl Iterator<Item = (T, T)> {
    let n = ring.len();
    (0..n).map(move |i| (ring[i], ring[(i + 1) % n]))
}

impl Shrinking {
    fn of(flat: &Region) -> Self {
        let mut fronts = Table::new();
        let mut places = Table::new();
        let mut rings = Vec::new();
        for l in flat.loops() {
            let n = l.len();
            let start = fronts.len();
            let ring = l.iter().enumerate().map(|(i, &at)| Eave {
                at,
                place: PointId::new(start + i),
                enters: FrontId::new(start + (i + n - 1) % n),
                leaves: FrontId::new(start + i),
            });
            rings.push(ring.collect());
            for (from, to) in pairs(l) {
                let way = to - from;
                fronts.push(way * (1.0 / way.len()));
                places.push(from.at_height(0.0));
            }
        }
        Self {
            fronts,
            rings,
            time: 0.0,
            swept: Swept {
                places,
                strips: Vec::new(),
                lines: Vec::new(),
            },
        }
    }

    /// The failure at a corner of what is left
    fn stuck(&self) -> ShapeError {
        match self.rings.first().and_then(|r| r.first()) {
            Some(eave) => Tangled.in_sketch(eave.at),
            None => Tangled.into(),
        }
    }

    fn place(&self, p: PointId) -> V2 {
        let V3 { x, y, .. } = self.swept.places[p];
        v2(x, y)
    }

    /// How a corner moves while both of its fronts move by one
    fn pace(&self, e: Eave) -> V2 {
        let (a, b) = (self.fronts[e.enters], self.fronts[e.leaves]);
        let k = 1.0 + a.dot(b);
        // fronts that run straight back in a spike that is about to vanish
        if k < 1e-9 {
            return a.left();
        }
        (a.left() + b.left()) * (1.0 / k)
    }

    /// Time until the next side shrinks to a point or the next inner corner runs into a side
    fn next_meeting(&self) -> f64 {
        let mut least = f64::INFINITY;
        for (a, b) in self.rings.iter().flat_map(|r| pairs(r)) {
            let along = self.fronts[a.leaves];
            let closing = (self.pace(a) - self.pace(b)).dot(along);
            if closing > 1e-12 {
                least = least.min(((b.at - a.at).dot(along) / closing).max(0.0));
            }
        }
        for &v in self.rings.iter().flatten() {
            // only corners that point into what is left can run into another side
            if self.fronts[v.enters].cross(self.fronts[v.leaves]) >= -1e-12 {
                continue;
            }
            least = self.next_split(v, least);
        }
        least
    }

    /// Time until an inner corner runs into a side, if that is before `least`
    fn next_split(&self, v: Eave, mut least: f64) -> f64 {
        let pace = self.pace(v);
        for (a, b) in self.rings.iter().flat_map(|r| pairs(r)) {
            if a.place == v.place || b.place == v.place {
                continue;
            }
            let side = self.fronts[a.leaves];
            let gap = side.left().dot(v.at - a.at);
            let closing = 1.0 - pace.dot(side.left());
            if gap < -MET || closing <= 1e-12 {
                continue;
            }
            let t = gap.max(0.0) / closing;
            if t >= least {
                continue;
            }
            let at = v.at + pace * t;
            let from = a.at + self.pace(a) * t;
            let to = b.at + self.pace(b) * t;
            if (at - from).dot(side) >= -MET && (at - to).dot(side) <= MET {
                least = t;
            }
        }
        least
    }

    /// Moves everything by one step, adds the strips that the sides sweep, and sorts out what has
    /// met
    fn advance(&mut self, step: f64) -> Result<(), ShapeError> {
        self.time += step;
        let first = self.swept.places.len();
        let rings = take(&mut self.rings);
        let moved: Vec<Vec<PointId>> = rings
            .iter()
            .map(|ring| ring.iter().map(|&e| self.lifted(e, step, first)).collect())
            .collect();
        let mut sides = Vec::new();
        for (ring, moved) in rings.iter().zip(&moved) {
            for ((a, b), (from, to)) in pairs(ring).zip(pairs(moved)) {
                self.sweep(a, b, [from, to], first, &mut sides);
            }
        }
        self.rings = self.relinked(&sides)?;
        Ok(())
    }

    /// The place of a corner after a step. Corners that have met share one
    fn lifted(&mut self, e: Eave, step: f64, first: usize) -> PointId {
        let at = e.at + self.pace(e) * step;
        let met = (first..self.swept.places.len())
            .rev()
            .map(PointId::new)
            .find(|&p| (self.place(p) - at).len() <= MET);
        let place = met.unwrap_or_else(|| self.swept.places.push(at.at_height(self.time)));
        if step > MET {
            self.swept.lines.push(SkeletonLine {
                from: self.swept.places[e.place],
                to: self.swept.places[place],
            });
        }
        place
    }

    /// Adds the strip that a side sweeps in a step, and what is left of the side above it
    fn sweep(
        &mut self,
        a: Eave,
        b: Eave,
        [from, to]: [PointId; 2],
        first: usize,
        sides: &mut Vec<Remnant>,
    ) {
        let mut row = vec![from];
        if from != to {
            row.extend(self.stops(self.fronts[a.leaves], [from, to], first));
            row.push(to);
        }
        for w in row.windows(2) {
            self.strip([a.place, w[1], w[0]]);
            sides.push(Remnant {
                from: w[0],
                to: w[1],
                front: a.leaves,
            });
        }
        self.strip([a.place, b.place, to]);
    }

    fn strip(&mut self, [a, b, c]: [PointId; 3]) {
        if a != b && b != c && c != a {
            self.swept.strips.push([a, b, c]);
        }
    }

    /// The corners that ran into a side and divide it, in the order along the side
    fn stops(
        &self,
        along: V2,
        [from, to]: [PointId; 2],
        first: usize,
    ) -> impl Iterator<Item = PointId> {
        let start = self.place(from);
        let length = (self.place(to) - start).dot(along);
        let mut stops: Vec<(f64, PointId)> = (first..self.swept.places.len())
            .map(PointId::new)
            .filter(|&p| p != from && p != to)
            .filter_map(|p| {
                let d = self.place(p) - start;
                let t = d.dot(along);
                (t > 0.0 && t < length && d.cross(along).abs() <= MET).then_some((t, p))
            })
            .collect();
        stops.sort_by(|a, b| a.0.total_cmp(&b.0));
        stops.into_iter().map(|(_, p)| p)
    }

    /// Links the sides that are left into rings, with what is left on their left side
    fn relinked(&mut self, sides: &[Remnant]) -> Result<Vec<Vec<Eave>>, ShapeError> {
        let left = self.without_ridges(sides);
        // where several rings touch, each side goes on to the one that bounds the same wedge
        let mut next = Vec::with_capacity(left.len());
        for a in &left {
            let back = self.place(a.from) - self.place(a.to);
            let turn = |b: &Remnant| {
                let out = self.place(b.to) - self.place(b.from);
                trig::atan2(out.cross(back), out.dot(back)).rem_euclid(TAU)
            };
            let best = left
                .iter()
                .enumerate()
                .filter(|(_, b)| b.from == a.to)
                .map(|(j, b)| (turn(b), j))
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .ok_or_else(|| Tangled.in_sketch(self.place(a.to)))?;
            next.push(best.1);
        }
        let mut seen = vec![false; left.len()];
        let mut rings = Vec::new();
        for start in 0..left.len() {
            if seen[start] {
                continue;
            }
            let mut ring = Vec::new();
            let mut k = start;
            while !seen[k] {
                seen[k] = true;
                let after = next[k];
                ring.push(Eave {
                    at: self.place(left[after].from),
                    place: left[after].from,
                    enters: left[k].front,
                    leaves: left[after].front,
                });
                k = after;
            }
            if k != start || ring.len() < 3 {
                return Err(Tangled.in_sketch(self.place(left[start].from)));
            }
            rings.push(ring);
        }
        Ok(rings)
    }

    /// The sides without pairs that met along their whole length, each of which leaves a ridge
    fn without_ridges(&mut self, sides: &[Remnant]) -> Vec<Remnant> {
        let mut left = Vec::new();
        let mut used = vec![false; sides.len()];
        for (i, a) in sides.iter().enumerate() {
            if used[i] {
                continue;
            }
            let met = (i + 1..sides.len())
                .find(|&j| !used[j] && sides[j].from == a.to && sides[j].to == a.from);
            let Some(j) = met else {
                left.push(*a);
                continue;
            };
            used[j] = true;
            self.swept.lines.push(SkeletonLine {
                from: self.swept.places[a.from],
                to: self.swept.places[a.to],
            });
        }
        left
    }
}
