//! The triangles around edges that are sharp again

use std::collections::HashMap;

use crate::faces::FaceNumber;
use crate::heal::{Patchwork, RemoveError, flat_loop};
use crate::ids::{Id, PointId, Side, Table, Triangle};
use crate::region::Region;
use crate::solid::Solid;
use crate::surface::Surface;
use crate::topology::{Face, FaceId, Topology};
use crate::vector::{V2, V3};

use super::RimCorner;
use crate::order::by_key;

/// How a facet of a wall meets the new points along one of its sides, which lie beside its plane
/// where the wall is round
#[derive(Clone, Copy, Debug)]
pub(super) enum FacetFill {
    /// It stays flat, and a sliver along the side fills the rest
    Whole,
    /// It becomes a fan of narrower ones, of which each reaches the side
    Bent,
}

/// Where the points of the rims went
pub(super) struct SharpEdges {
    /// The number that each point has now
    number: Table<PointId, PointId>,
    /// The places of all numbers
    places: Table<PointId, V3>,
    /// The points that moved, in order
    ends: Vec<PointId>,
    /// The faces that meet at each of these. None for any other point
    on: Table<PointId, Option<Vec<FaceId>>>,
}

/// A solid with edges that are sharp again
pub(super) struct Joined {
    pub(super) solid: Solid,
    /// The middle of each piece of these edges
    pub(super) edges: Vec<V3>,
    /// How long they are together, in mm
    pub(super) length: f64,
}

impl SharpEdges {
    pub(super) fn new(s: &Solid) -> Self {
        Self {
            number: s.points().ids().collect(),
            places: s.points().clone(),
            ends: Vec::new(),
            on: Table::filled(s.points().len(), None),
        }
    }

    /// Whether a point has its new place
    pub(super) fn has(&self, v: PointId) -> bool {
        self.on[v].is_some()
    }

    /// Moves a point to a corner. Both rims of a strip come to the same places, up to `near`
    pub(super) fn add(&mut self, v: PointId, corner: RimCorner, near: f64) {
        self.on[v] = Some(corner.on);
        let is_same = |e: &&PointId| (self.places[**e] - corner.to).len() <= near;
        if let Some(&same) = self.ends.iter().find(is_same) {
            self.number[v] = same;
        } else {
            self.ends.push(v);
            self.places[v] = corner.to;
        }
    }

    fn faces_at(&self, v: PointId) -> &[FaceId] {
        self.on[v].as_deref().unwrap_or(&[])
    }

    /// The points that lie on the new edge between two of them, in order
    ///
    /// The rims of a strip need not have their points opposite to each other. A new edge gets those
    /// of both
    fn between(&self, a: PointId, b: PointId, slack: f64) -> impl Iterator<Item = PointId> {
        let way = self.places[b] - self.places[a];
        let mut found: Vec<(f64, PointId)> = Vec::new();
        for &v in self.ends.iter().filter(|&&v| v != a && v != b) {
            let to = self.places[v] - self.places[a];
            let along = to.dot(way) / way.dot(way);
            let is_inside = along > 0.0 && along < 1.0;
            if !is_inside || (to - way * along).len() > slack + 0.2 * way.len() {
                continue;
            }
            // on a curve the points of the other side lie beside the straight line, but on the same
            // two faces
            let mut shared = self
                .faces_at(a)
                .iter()
                .filter(|f| self.faces_at(b).contains(f));
            if shared.all(|f| self.faces_at(v).contains(f)) {
                found.push((along, v));
            }
        }
        found.sort_by(by_key);
        found.into_iter().map(|(_, v)| v)
    }

    /// The new points along one side of a triangle, from its corner to the next. A side beside a
    /// strip got those of both rims
    fn side_of(
        &self,
        s: &Solid,
        h: Side,
        gone: &Table<Triangle, bool>,
        slack: f64,
    ) -> Vec<PointId> {
        let [a, b] = [h, h.after()].map(|h| self.number[s.corners()[h]]);
        if a == b {
            return vec![a];
        }
        let mut out = vec![a];
        if gone[s.pair()[h].triangle()] {
            out.extend(self.between(a, b, slack));
        }
        out.push(b);
        out
    }

    /// The solid with these edges
    pub(super) fn closed(
        &self,
        t: &Topology<'_>,
        gone: &Table<Triangle, bool>,
        slack: f64,
        fill: FacetFill,
    ) -> Result<Joined, RemoveError> {
        let s = t.solid();
        let mut edges = Vec::new();
        let mut length = 0.0;
        let mut all = Patchwork::new(s, self.places.clone());
        for f in t.faces() {
            if gone[f.triangles()[0]] {
                continue;
            }
            let mut own: Vec<([PointId; 3], FaceNumber)> = Vec::new();
            let mut folds = false;
            for &k in f.triangles() {
                // the triangle as a polygon, with the points that its rims got
                let sides = k.sides().map(|h| self.side_of(s, h, gone, slack));
                for (h, line) in k.sides().into_iter().zip(&sides) {
                    if !gone[s.pair()[h].triangle()] {
                        continue;
                    }
                    for piece in line.windows(2) {
                        let [from, to] = [piece[0], piece[1]].map(|v| self.places[v]);
                        edges.push((from + to) * 0.5);
                        // the faces on both sides have each piece
                        length += (to - from).len() / 2.0;
                    }
                }
                let row: Vec<PointId> = sides
                    .iter()
                    .flat_map(|line| &line[..line.len() - 1])
                    .copied()
                    .collect();
                if row.len() < 3 {
                    continue;
                }
                let before = s.normal(k);
                let cut = match fill {
                    FacetFill::Whole => self.cut_flat(row, before),
                    FacetFill::Bent => self.cut_up(&row, before),
                };
                for t in cut {
                    let [x, y, z] = t.map(|v| self.places[v]);
                    let n = (y - x).cross(z - x);
                    folds |= n.dot(before) < -slack * before.len().sqrt() * n.len().sqrt();
                    own.push((t, s.face_numbers()[k]));
                }
            }
            if folds {
                // a corner that moves far can cross other triangles of a flat face, which gets new
                // ones then
                own = self.filled(t, f, gone, slack)?;
            }
            for (t, number) in own {
                all.push(t, number);
            }
        }
        Ok(Joined {
            solid: all.finished(gone)?,
            edges,
            length,
        })
    }

    /// New triangles for a whole flat face, within the outlines that it has now
    fn filled(
        &self,
        t: &Topology<'_>,
        f: &Face,
        gone: &Table<Triangle, bool>,
        slack: f64,
    ) -> Result<Vec<([PointId; 3], FaceNumber)>, RemoveError> {
        let s = t.solid();
        let first = f.triangles()[0];
        let no_edge = |v: PointId| RemoveError::NoEdge(self.places[v]);
        let start = self.number[s.corners()[first.side(0)]];
        let number = s.face_numbers()[first];
        // pieces of one face can have numbers of their own, and new triangles run across them
        let is_one = f.triangles().iter().all(|&k| s.face_numbers()[k] == number);
        let outward = match f.surface() {
            Surface::Flat { outward, .. } if is_one => outward,
            _ => return Err(no_edge(start)),
        };
        let mut next: HashMap<PointId, PointId> = HashMap::new();
        let mut starts: Vec<PointId> = Vec::new();
        for h in f.triangles().iter().flat_map(|k| k.sides()) {
            if t.face_of()[s.pair()[h].triangle()] == t.face_of()[first] {
                continue;
            }
            for pair in self.side_of(s, h, gone, slack).windows(2) {
                // outlines that touch in a point can be joined in two ways
                if next.insert(pair[0], pair[1]).is_some() {
                    return Err(no_edge(pair[0]));
                }
                starts.push(pair[0]);
            }
        }
        let mut order: Vec<PointId> = Vec::new();
        let mut loops: Vec<Vec<V2>> = Vec::new();
        for start in starts {
            let mut row = Vec::new();
            let mut at = start;
            while let Some(to) = next.remove(&at) {
                row.push(at);
                at = to;
            }
            if row.is_empty() {
                continue;
            }
            if at != start || row.len() < 3 {
                return Err(no_edge(start));
            }
            loops.push(flat_loop(&self.places, &row, outward.vector()));
            order.extend(row);
        }
        if loops.is_empty() {
            return Err(no_edge(start));
        }
        let region = Region::new(loops)?;
        let filled = region.triangles()?.into_iter();
        Ok(filled
            .map(|t| (t.map(|c| order[c.row()]), number))
            .collect())
    }

    /// Triangles that fill a triangle whose sides have more points, the widest first
    fn cut_flat(&self, mut left: Vec<PointId>, normal: V3) -> Vec<[PointId; 3]> {
        let mut out = Vec::with_capacity(left.len() - 2);
        while left.len() > 3 {
            let n = left.len();
            let ear = |i: usize| [left[i], left[(i + 1) % n], left[(i + 2) % n]];
            let (mut best, mut most) = (0, f64::NEG_INFINITY);
            for i in 0..n {
                let wide = self.breadth(ear(i), normal);
                if wide > most {
                    (best, most) = (i, wide);
                }
            }
            out.push(ear(best));
            left.remove((best + 1) % n);
        }
        out.push([left[0], left[1], left[2]]);
        out
    }

    /// How broad a triangle is for its longest side, as seen along a normal and scaled by its length
    fn breadth(&self, t: [PointId; 3], normal: V3) -> f64 {
        let [a, b, c] = t.map(|v| self.places[v]);
        let long = (c - a).len().max((b - a).len()).max((c - b).len());
        (b - a).cross(c - a).dot(normal) / (long * long)
    }

    /// Triangles that fill a triangle whose sides have more points, so that the narrowest is as wide
    /// as it can be
    ///
    /// Points on one side stay with that side: a triangle of three of them has no width, and on a
    /// curved wall it would lie across the wall
    fn cut_up(&self, row: &[PointId], normal: V3) -> Vec<[PointId; 3]> {
        /// For the part of the outline from one point to another, its narrowest triangle and the
        /// point that the line between them meets
        #[derive(Clone, Copy)]
        struct Part {
            least: f64,
            tip: usize,
        }
        let n = row.len();
        let nothing = Part {
            least: f64::INFINITY,
            tip: 0,
        };
        let mut parts = vec![nothing; n * n];
        for long in 2..n {
            for i in 0..n - long {
                let k = i + long;
                let mut best = Part {
                    least: f64::NEG_INFINITY,
                    tip: i + 1,
                };
                for m in i + 1..k {
                    let wide = self
                        .breadth([row[i], row[m], row[k]], normal)
                        .min(parts[i * n + m].least)
                        .min(parts[m * n + k].least);
                    if wide > best.least || m == i + 1 {
                        best = Part {
                            least: wide,
                            tip: m,
                        };
                    }
                }
                parts[i * n + k] = best;
            }
        }
        let mut out = Vec::with_capacity(n - 2);
        let mut work = vec![(0, n - 1)];
        while let Some((i, k)) = work.pop() {
            if k < i + 2 {
                continue;
            }
            let m = parts[i * n + k].tip;
            out.push([row[i], row[m], row[k]]);
            work.push((i, m));
            work.push((m, k));
        }
        out
    }
}
