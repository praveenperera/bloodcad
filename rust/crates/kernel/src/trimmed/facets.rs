//! The triangles of all faces of a body, and how they come apart where the body touches itself

use std::collections::{HashMap, HashSet};
use std::f64::consts::PI;

use crate::faces::FaceNumber;
use crate::ids::{Id, PointId, Side, Table, Triangle};
use crate::trig::atan2;
use crate::vector::V3;

/// Triangles between numbered points, each with its face
#[derive(Default)]
pub(super) struct Facets {
    corners: Table<Side, PointId>,
    pub(super) of: Table<Triangle, FaceNumber>,
}

type Points = Table<PointId, V3>;

/// The middle between two points
fn middle_of(points: &mut Points, a: PointId, b: PointId) -> PointId {
    let p = (points[a] + points[b]) * 0.5;
    points.push(p)
}

impl Facets {
    pub(super) fn push(&mut self, t: [PointId; 3], face: FaceNumber) {
        self.corners.extend(t);
        self.of.push(face);
    }

    /// The points where a side starts and ends
    fn ends(&self, h: Side) -> (PointId, PointId) {
        (self.corners[h], self.corners[h.after()])
    }

    /// Cuts a triangle in two with a line from a point on side `h` to the corner across
    fn split(&mut self, h: Side, middle: PointId) {
        let (to, far) = (self.corners[h.after()], self.corners[h.before()]);
        self.corners[h.after()] = middle;
        self.push([middle, to, far], self.of[h.triangle()]);
    }

    /// Splits lines that run inside of two faces between the same two points, as over and under a
    /// flat cap
    pub(super) fn part_doubled(&mut self, points: &mut Points) {
        loop {
            let mut sides = HashSet::new();
            let split: Vec<Side> = self
                .corners
                .ids()
                .filter(|&h| !sides.insert(self.ends(h)))
                .collect();
            let before = self.corners.ids();
            let mut touched = HashSet::new();
            for h in split {
                // the neighbor lies in the same face, as an edge of the body is there only once each
                // way
                let (a, b) = self.ends(h);
                let other = before.clone().rev().find(|&g| {
                    self.ends(g) == (b, a) && self.of[g.triangle()] == self.of[h.triangle()]
                });
                let Some(g) = other else { continue };
                let both = [h.triangle(), g.triangle()];
                if both.iter().any(|t| touched.contains(t)) {
                    continue;
                }
                touched.extend(both);
                let middle = middle_of(points, a, b);
                self.split(h, middle);
                self.split(g, middle);
            }
            if touched.is_empty() {
                return;
            }
        }
    }

    /// The same line for each side, seen from both of its triangles, or none where a triangle is
    /// missing. Where several meet, the material below a triangle ends at the next one around the
    /// line
    fn pairs(&self, points: &Points) -> Option<Table<Side, Side>> {
        let mut sides: HashMap<(PointId, PointId), Vec<Side>> = HashMap::new();
        for h in self.corners.ids() {
            sides.entry(self.ends(h)).or_default().push(h);
        }
        let mut pair = Table::with_capacity(self.corners.len());
        for h in self.corners.ids() {
            let (a, b) = self.ends(h);
            let others = sides.get(&(b, a))?;
            let mut best = None;
            if let &[only] = others.as_slice() {
                best = Some(only);
            } else {
                let mut least = f64::INFINITY;
                for &g in others {
                    let angle = self.angle_below(points, h, g);
                    if angle < least {
                        (least, best) = (angle, Some(g));
                    }
                }
            }
            pair.push(best?);
        }
        let is_even = pair.numbered().all(|(h, &g)| pair[g] == h);
        is_even.then_some(pair)
    }

    /// Gives each sheet of triangles around a point its own copy, where the body touches itself in a
    /// point or along an edge
    ///
    /// Leaves a gap as it is, which is refused later
    pub(super) fn part_sheets(&mut self, points: &mut Points) {
        let Some(pair) = self.pairs(points) else {
            return;
        };
        let mut seen = Table::filled(self.corners.len(), false);
        let mut taken = HashSet::new();
        for h in pair.ids() {
            if seen[h] {
                continue;
            }
            let mut id = self.corners[h];
            if !taken.insert(id) {
                let copy = points[id];
                id = points.push(copy);
            }
            let mut k = h;
            while !seen[k] {
                seen[k] = true;
                self.corners[k] = id;
                k = pair[k].after();
            }
        }
    }

    /// Puts a point on every line that more than two triangles share, so each sheet can get its own
    /// copy of that point. Returns whether there was one
    pub(super) fn split_touching(&mut self, points: &mut Points) -> bool {
        let old = points.len();
        loop {
            let mut sides: HashMap<(PointId, PointId), Vec<Side>> = HashMap::new();
            let mut shared = Vec::new();
            for h in self.corners.ids() {
                let (a, b) = self.ends(h);
                let way = (a.min(b), a.max(b));
                let row = sides.entry(way).or_default();
                row.push(h);
                // the halves are still shared until the points get their copies
                if row.len() == 3 && way.1.row() < old {
                    shared.push(way);
                }
            }
            let mut touched = HashSet::new();
            for way in shared {
                let row = &sides[&way];
                // a triangle with two such lines waits for the next round
                if row.iter().any(|h| touched.contains(&h.triangle())) {
                    continue;
                }
                let middle = middle_of(points, way.0, way.1);
                for &h in row {
                    touched.insert(h.triangle());
                    self.split(h, middle);
                }
            }
            if touched.is_empty() {
                return points.len() > old;
            }
        }
    }

    /// The angle from the triangle of side `h` through the material to that of side `g`, which runs
    /// the other way
    fn angle_below(&self, points: &Points, h: Side, g: Side) -> f64 {
        let at = |h: Side| points[self.corners[h]];
        let from = at(h);
        let along = (at(h.after()) - from).unit();
        let (a, b) = (at(h.before()) - from, at(g.before()) - from);
        let x = (a - along * a.dot(along)).unit();
        let y = b - along * b.dot(along);
        let angle = atan2(-along.cross(x).dot(y), x.dot(y));
        if angle > 1e-9 {
            angle
        } else {
            angle + 2.0 * PI
        }
    }

    /// The points that some triangle uses, in their old order, and the triangles between them
    pub(super) fn used(&self, points: &Points) -> (Points, Vec<[PointId; 3]>) {
        let mut is_used = Table::filled(points.len(), false);
        for &c in self.corners.iter() {
            is_used[c] = true;
        }
        let mut kept = Table::new();
        let fresh: Table<PointId, Option<PointId>> = points
            .numbered()
            .map(|(i, &p)| is_used[i].then(|| kept.push(p)))
            .collect();
        let corners: Vec<PointId> = self.corners.iter().filter_map(|&c| fresh[c]).collect();
        let (triangles, _) = corners.as_chunks();
        (kept, triangles.to_vec())
    }
}
