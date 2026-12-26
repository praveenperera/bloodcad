//! Takes points out of a surface one by one, by moving a point onto a neighbor

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

use crate::budget::{Limit, check_triangles, step};
use crate::facet::{DEEP, Facet, are_folded};
use crate::ids::{Id, PointId, Side, Table, Triangle};
use crate::in_file::grain;
use crate::mesh::height_and_normal;
use crate::nearest::closest_on_segment;
use crate::order::{by_key, by_size};
use crate::solid::{Solid, Weaving};
use crate::surface::Surface;
use crate::tolerance::SPECK;
use crate::vector::V3;

use super::ground::Ground;
use super::pieces::{OldPiece, Pieces, USED};
use super::plane_sum::PlaneSum;
use super::proof::{ALIKE, Look, Reach};

/// The most triangles that may meet in one point
///
/// Without a limit, a point in a large flat face can collect thousands, and every move beside it has
/// to look at all of them
const MOST_AROUND: usize = 40;

/// What a square millimeter costs, to choose between moves that keep the shape alike. Far below the
/// cost of those that do not
const EVEN: f64 = 1e-9;

/// A point that may go. The heap hands out the greatest first
#[derive(Clone, Copy, Debug)]
struct Offer {
    gain: f64,
    point: PointId,
    round: usize,
}

impl Ord for Offer {
    fn cmp(&self, other: &Self) -> Ordering {
        by_size(&self.gain, &other.gain)
            .then_with(|| self.point.cmp(&other.point))
            .then_with(|| self.round.cmp(&other.round))
    }
}

impl PartialOrd for Offer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Offer {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Offer {}

/// Which places the search has to leave alone, or to look at with care
pub(super) struct Caution {
    /// The points that may not go
    pub(super) pinned: Table<PointId, bool>,
    /// Old triangles around which every new one has to pass the final check at once
    pub(super) careful: Table<Triangle, bool>,
}

/// A mesh that loses its points
pub(super) struct Thinning<'a> {
    g: &'a Ground<'a>,
    caution: &'a Caution,
    /// The triangles as they are now
    now: Weaving,
    /// Removed triangles stay in the lists
    gone: Table<Triangle, bool>,
    pieces: Pieces,
    /// Whether a side lies on a line that stays
    crease: Table<Side, bool>,
    /// The points that went from each line, by the two ends of the line that replaced them, the
    /// lower one first
    bends: HashMap<[PointId; 2], Vec<V3>>,
    /// A side that starts at each point
    side: Table<PointId, Side>,
    costs: Table<PointId, PlaneSum>,
    /// Counts the changes around each point, so that old offers can be told
    round: Table<PointId, usize>,
    origin: V3,
    heap: BinaryHeap<Offer>,
}

/// A move that passed all checks
struct Move {
    /// The sides that leave the point that goes. The point moves along the first
    fan: Vec<Side>,
    /// The pieces of the old surface at each triangle that is left
    placed: Vec<Vec<OldPiece>>,
    /// What the move does to the line that the point lies on
    bend: Option<Bend>,
}

/// A piece of a line that has to stay, after a point of it went
struct Bend {
    /// Its other end
    far: PointId,
    /// The points that went from it
    line: Vec<V3>,
}

fn ends(a: PointId, b: PointId) -> [PointId; 2] {
    [a.min(b), a.max(b)]
}

impl<'a> Thinning<'a> {
    pub(super) fn new(g: &'a Ground<'a>, caution: &'a Caution) -> Self {
        let s = g.solid;
        let points = s.points();
        let origin = points[PointId::new(0)];
        let mut side = Table::filled(points.len(), Side::new(0));
        let mut costs = Table::filled(points.len(), PlaneSum::default());
        for (h, &p) in s.corners().numbered() {
            side[p] = h;
            let (n, from) = (s.normal(h.triangle()), s.corner(h) - origin);
            costs[p] += PlaneSum::of(from, n.unit(), n.len() / 2.0);
            if g.crease[h] {
                // a wall along the line keeps its points on it
                let along = s.corner(h.after()) - s.corner(h);
                let wall = PlaneSum::of(from, along.cross(n).unit(), along.dot(along));
                costs[p] += wall;
                costs[s.corners()[h.after()]] += wall;
            }
        }
        Self {
            g,
            caution,
            now: s.weaving(),
            gone: Table::filled(s.triangle_count(), false),
            pieces: Pieces::of(g),
            crease: g.crease.clone(),
            bends: HashMap::new(),
            side,
            costs,
            round: Table::filled(points.len(), 0),
            origin,
            heap: BinaryHeap::new(),
        }
    }

    /// Takes points away until none can go
    pub(super) fn run(&mut self) -> Result<(), Limit> {
        for p in self.side.ids() {
            self.offer(p);
        }
        while let Some(next) = self.heap.pop() {
            if self.round[next.point] != next.round {
                continue;
            }
            let Some((h, step)) = self.next_move(next.point)? else {
                continue;
            };
            let goal = self.now.corners[h.after()];
            self.close(step);
            // everything around the changed place gets another chance
            let ring = self.fan(self.side[goal]);
            let ring: Vec<PointId> = ring.iter().map(|k| self.now.corners[k.after()]).collect();
            self.offer(goal);
            for p in ring {
                self.offer(p);
            }
        }
        Ok(())
    }

    /// The cheapest way of a point that passes all checks
    fn next_move(&self, p: PointId) -> Result<Option<(Side, Move)>, Limit> {
        for h in self.ways(p) {
            if let Some(found) = self.checked(h)? {
                return Ok(Some((h, found)));
            }
        }
        Ok(None)
    }

    /// Puts a point into the heap with the cost of its best way
    fn offer(&mut self, p: PointId) {
        self.round[p] += 1;
        if self.caution.pinned[p] {
            return;
        }
        let costs = self.ways_with_costs(p);
        let best = costs.into_iter().min_by(by_key);
        if let Some((cost, _)) = best {
            // where many moves cost the same, as inside a flat face, one point would swallow all
            // others in turn and carry ever more pieces along. So those that stand for the smallest
            // area go first
            self.heap.push(Offer {
                gain: -cost - EVEN * self.costs[p].weight(),
                point: p,
                round: self.round[p],
            });
        }
    }

    fn cost_along(&self, h: Side) -> f64 {
        let goal = self.at(h.after());
        let step = goal - self.at(h);
        // among moves that cost nothing, as inside a flat face, a short one makes better triangles
        self.costs[self.now.corners[h]].at(goal - self.origin) + EVEN * step.dot(step)
    }

    /// The sides along which a point may move. One on a line that stays moves along that only
    fn ways_with_costs(&self, p: PointId) -> Vec<(f64, Side)> {
        let mut fan = self.fan(self.side[p]);
        if fan.iter().any(|&k| self.crease[k]) {
            fan.retain(|&k| self.crease[k]);
        }
        fan.into_iter().map(|k| (self.cost_along(k), k)).collect()
    }

    /// The same, cheapest first
    fn ways(&self, p: PointId) -> Vec<Side> {
        let mut keyed = self.ways_with_costs(p);
        keyed.sort_by(by_key);
        keyed.into_iter().map(|k| k.1).collect()
    }

    fn at(&self, h: Side) -> V3 {
        self.g.solid.points()[self.now.corners[h]]
    }

    fn places(&self, t: Triangle) -> [V3; 3] {
        t.sides().map(|h| self.at(h))
    }

    fn normal_of(&self, t: Triangle) -> V3 {
        let [a, b, c] = self.places(t);
        height_and_normal(a, b, c).1
    }

    /// Sides that leave the start of `h`, in order around the point
    fn fan(&self, h: Side) -> Vec<Side> {
        let next = |k: &Side| Some(self.now.pair[*k].after()).filter(|&k| k != h);
        std::iter::successors(Some(h), next).collect()
    }

    /// Looks whether the start of side `h` can move onto its end, so that the surface stays sound and
    /// close to the old one
    fn checked(&self, h: Side) -> Result<Option<Move>, Limit> {
        step(MOST_AROUND)?;
        let back = self.now.pair[h];
        let fan = self.fan(h);
        if !self.keeps_open(h, &fan) {
            return Ok(None);
        }
        let kept = &fan[2..];
        let Some(fresh) = self.fresh(self.at(h.after()), kept) else {
            return Ok(None);
        };
        // where the two triangles close up, a new one meets one from outside
        let [x, y, x2, y2] =
            [h.after(), h.before(), back.after(), back.before()].map(|k| self.now.pair[k]);
        if self.is_sharper(kept, &fresh, &fan, [(y, x), (x2, y2)]) {
            return Ok(None);
        }
        let bend = if self.crease[h] {
            let Some(bend) = self.bend(h, &fan) else {
                return Ok(None);
            };
            Some(bend)
        } else {
            None
        };
        let Some(placed) = self.pieces.placed(self.g, &fan, &fresh) else {
            return Ok(None);
        };
        if self.needs_care(&fan) && !self.are_close(&fresh, &placed)? {
            return Ok(None);
        }
        Ok(Some(Move { fan, placed, bend }))
    }

    /// Whether the surface does not pinch when the start of `h` goes to the end, and keeps its lines
    fn keeps_open(&self, h: Side, fan: &[Side]) -> bool {
        let back = self.now.pair[h];
        // a triangle whose three sides are lines would lose one of them
        let has_two_lines = |h: Side| {
            [h.after(), h.before()]
                .iter()
                .all(|&k| self.crease[self.now.pair[k]])
        };
        if has_two_lines(h) || has_two_lines(back) {
            return false;
        }
        let theirs = self.fan(back);
        if theirs.len() + fan.len() > MOST_AROUND + 4 {
            return false;
        }
        // the ends may share only the tips of the two triangles that go away. A tip with three
        // neighbors would be left with two
        let end = |k: &Side| self.now.corners[k.after()];
        let shared = theirs
            .iter()
            .filter(|k| fan.iter().any(|m| end(m) == end(k)));
        shared.count() == 2 && self.fan(h.before()).len() > 3 && self.fan(back.before()).len() > 3
    }

    /// The triangles that are left, with their start at `to`. `None` when one of them turns over, is
    /// too flat, or folds onto its neighbor
    fn fresh(&self, to: V3, kept: &[Side]) -> Option<Vec<Facet>> {
        let shape = |k: Side| [to, self.at(k.after()), self.at(k.before())];
        // new triangles stay as far from flat and folded as a file needs, which is coarser than the
        // kernel
        let speck = kept
            .iter()
            .fold(SPECK, |speck, &k| speck.max(grain(&shape(k))));
        let fresh = kept.iter().map(|&k| {
            let f = Facet::new(shape(k), DEEP);
            let (was, before) = height_and_normal(self.at(k), f.at[1], f.at[2]);
            let is_turned = was > SPECK && f.normal.dot(before) < ALIKE;
            (f.height > 5.0 * speck && !is_turned).then_some(f)
        });
        let fresh: Vec<Facet> = fresh.collect::<Option<_>>()?;
        let is_folded = (0..kept.len()).any(|i| {
            // the neighbor across the side that stays, and the next new triangle
            let across = self.now.pair[kept[i].after()].triangle();
            are_folded(fresh[i].at, self.places(across), 2.0 * speck)
                || i > 0 && are_folded(fresh[i].at, fresh[i - 1].at, 2.0 * speck)
        });
        (!is_folded).then_some(fresh)
    }

    /// Whether new triangles would meet in an edge that is sharp, and sharper than any that was
    /// there. Lines that stay do not count
    ///
    /// A smooth surface could get thin ridges otherwise, which are close enough and still wrong.
    /// `closing` holds sides that come to lie on each other, the first one in a triangle that stays
    fn is_sharper(
        &self,
        kept: &[Side],
        fresh: &[Facet],
        fan: &[Side],
        closing: [(Side, Side); 2],
    ) -> bool {
        let mut least = self.g.sharp;
        for &k in fan {
            let own = self.normal_of(k.triangle());
            for h in [k, k.after()] {
                if !self.crease[h] {
                    least = least.min(own.dot(self.normal_of(self.now.pair[h].triangle())));
                }
            }
        }
        // a move along an edge leaves its angle as it was, apart from rounding
        least -= 1e-4;
        let turns = |normal: V3, other: Triangle| normal.dot(self.normal_of(other)) < least;
        kept.iter().zip(fresh).enumerate().any(|(i, (&k, f))| {
            let outer = k.after();
            let closes = |&(inside, outside): &(Side, Side)| {
                inside.triangle() == k.triangle()
                    && !self.crease[inside]
                    && !self.crease[outside]
                    && turns(f.normal, outside.triangle())
            };
            !self.crease[outer] && turns(f.normal, self.now.pair[outer].triangle())
                || i > 0 && !self.crease[k.before()] && f.normal.dot(fresh[i - 1].normal) < least
                || closing.iter().any(closes)
        })
    }

    /// The line that is left when the start of `h`, which lies on it, goes to the end. `None` when it
    /// would be too far from one of the points that it lost
    fn bend(&self, h: Side, fan: &[Side]) -> Option<Bend> {
        let (old, goal) = (self.now.corners[h], self.now.corners[h.after()]);
        let other = fan.iter().rfind(|&&k| k != h && self.crease[k])?;
        let far = self.now.corners[other.after()];
        if far == goal {
            return None;
        }
        let lost = |a, b| self.bends.get(&ends(a, b)).into_iter().flatten().copied();
        let line: Vec<V3> = lost(old, goal)
            .chain([self.at(h)])
            .chain(lost(old, far))
            .collect();
        let (from, to) = (self.at(h.after()), self.g.solid.points()[far]);
        let most = USED * self.g.within;
        line.iter()
            .all(|&p| (closest_on_segment(p, from, to) - p).len() <= most)
            .then_some(Bend { far, line })
    }

    fn needs_care(&self, fan: &[Side]) -> bool {
        fan.iter()
            .flat_map(|k| self.pieces.on(k.triangle()))
            .any(|piece| self.caution.careful[piece.from])
    }

    /// Whether every point of the new triangles is close to the old surface
    fn are_close(&self, fresh: &[Facet], placed: &[Vec<OldPiece>]) -> Result<bool, Limit> {
        // skipping a move costs one point, so a check that takes unusually long is not worth it
        let look = Look {
            limit: self.g.within,
            most_steps: 200 + 20 * placed.iter().map(Vec::len).sum::<usize>(),
        };
        // only whether it holds counts here, not the distance
        let (mut any, mut stack) = (f64::INFINITY, Vec::new());
        for f in fresh {
            let old = &self.g.old;
            let reach = old.reach_of(f.at, f.normal, look, &mut any, &mut stack)?;
            if matches!(reach, Reach::TooFar(_)) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Moves the point
    fn close(&mut self, Move { fan, placed, bend }: Move) {
        let h = fan[0];
        let back = self.now.pair[h];
        let (old, goal) = (self.now.corners[h], self.now.corners[h.after()]);
        let closing = [h, back].map(|h| [h.after(), h.before()].map(|k| self.now.pair[k]));
        self.pieces.replace(&fan, placed);
        if let Some(Bend { far, line }) = bend {
            self.bends.remove(&ends(old, goal));
            self.bends.remove(&ends(old, far));
            self.bends.insert(ends(goal, far), line);
        }
        let moved = self.costs[old];
        self.costs[goal] += moved;
        for &k in &fan {
            self.now.corners[k] = goal;
        }
        self.gone[h.triangle()] = true;
        self.gone[back.triangle()] = true;
        for [a, b] in closing {
            let stays = self.crease[a] || self.crease[b];
            self.crease[a] = stays;
            self.crease[b] = stays;
            self.now.pair[a] = b;
            self.now.pair[b] = a;
        }
        for k in closing.into_iter().flatten() {
            self.side[self.now.corners[k]] = k;
        }
        self.round[old] += 1;
    }

    /// The new solid
    ///
    /// A flat face that was taken for a part of a curve is not flat any more, and its plane goes
    pub(super) fn solid(self) -> Result<Solid, Limit> {
        let s = self.g.solid;
        check_triangles(self.gone.iter().filter(|&&gone| !gone).count())?;
        let mut faces = s.faces().clone();
        for t in s.triangles().filter(|&t| !self.gone[t]) {
            let number = s.face_numbers()[t];
            if let Surface::Flat { through, outward } = faces.surfaces[number] {
                let height = |p: V3| (p - through).dot(outward.vector()).abs();
                if self.places(t).into_iter().any(|p| height(p) > SPECK) {
                    faces.set_surface(number, Surface::Free);
                }
            }
        }
        // the outline of a face can move inward and make it smaller, which takes no named part away
        faces.names = s.rows_now();
        Ok(s.rewoven(&self.now, &self.gone, &faces)
            .with_names_measured())
    }

    /// The pieces of the old surface at each triangle
    #[cfg(test)]
    pub(super) fn pieces(&self) -> &Pieces {
        &self.pieces
    }
}
