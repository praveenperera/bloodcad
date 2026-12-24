//! `cad/boolean_near.blood`

use crate::boolean::{Kept, settle_joins};
use crate::bounds::Bounds;
use crate::clip::{Side, Weave};
use crate::cross::Hit;
use crate::faces::FaceNumber;
use crate::flatten::ROUNDING;
use crate::math::{ORIGIN, V3, atan2};
use crate::solid::{Solid, after, before};
use crate::tree::BoxTree;

/// The part of a solid that can meet another one, with numbers of its own
pub struct Cutout {
    pub triangles: Vec<usize>,
    pub points: Vec<usize>,
    pub place: Vec<usize>,
    pub at: Vec<V3>,
    pub corners: Vec<usize>,
    pub pair: Vec<Option<usize>>,
    pub bounds: Bounds,
}

#[inline]
fn is_inside(beyond: &[u8], corners: &[usize], t: usize) -> bool {
    beyond[corners[3 * t]] & beyond[corners[3 * t + 1]] & beyond[corners[3 * t + 2]] == 0
}

/// Whether a flat looks away from the normal by more than rounding
#[inline]
pub fn is_stuck(leaning: f64) -> bool {
    leaning < -1e-9
}

impl Solid {
    pub(crate) fn cutout(&self, bounds: Bounds, room: Bounds) -> Cutout {
        let count = self.triangle_count();
        let is_near = room.touches(&bounds);
        let beyond: Vec<u8> = if is_near { self.points.iter().map(|&p| room.beyond(p)).collect() } else { vec![] };
        let mut triangles = vec![];
        for t in 0..count {
            if is_near && is_inside(&beyond, &self.corners, t) || self.is_line(t) {
                triangles.push(t);
            }
        }
        if triangles.len() == count {
            return self.cutout_whole(bounds);
        }
        let mut used = vec![false; self.points.len()];
        for &t in &triangles {
            for h in 3 * t..3 * t + 3 {
                used[self.corners[h]] = true;
            }
        }
        let points: Vec<usize> = (0..used.len()).filter(|&v| used[v]).collect();
        let mut place = vec![points.len(); self.points.len()];
        for i in 0..points.len() {
            place[points[i]] = i;
        }
        let mut number = vec![count; count];
        for i in 0..triangles.len() {
            number[triangles[i]] = i;
        }
        let mut corners = Vec::with_capacity(3 * triangles.len());
        let mut pair = Vec::with_capacity(3 * triangles.len());
        for &t in &triangles {
            for h in 3 * t..3 * t + 3 {
                corners.push(place[self.corners[h]]);
                let other = number[self.pair[h] / 3];
                pair.push(if other < count { Some(3 * other + self.pair[h] % 3) } else { None });
            }
        }
        Cutout { at: points.iter().map(|&v| self.points[v]).collect(), triangles, points, place, corners, pair, bounds }
    }

    /// The triangles whose boxes meet `room`
    pub(crate) fn triangles_in(&self, room: Bounds) -> Vec<usize> {
        let beyond: Vec<u8> = self.points.iter().map(|&p| room.beyond(p)).collect();
        (0..self.triangle_count()).filter(|&t| is_inside(&beyond, &self.corners, t)).collect()
    }

    fn is_line(&self, t: usize) -> bool {
        let at = self.triangle(t);
        let (u, w) = (at[1].minus(at[0]), at[2].minus(at[0]));
        let n = u.cross(w);
        let reach = u.dot(u).max(w.dot(w));
        n.dot(n) <= 16.0 * ROUNDING * ROUNDING * reach * reach
    }

    pub(crate) fn cutout_whole(&self, bounds: Bounds) -> Cutout {
        Cutout {
            triangles: (0..self.triangle_count()).collect(),
            points: (0..self.points.len()).collect(),
            place: (0..self.points.len()).collect(),
            at: self.points.clone(),
            corners: self.corners.clone(),
            pair: self.pair.iter().map(|&h| Some(h)).collect(),
            bounds,
        }
    }

    /// The normals of the points of a cutout, and how much the flat that leans away most still looks along each
    pub(crate) fn outward(&self, c: &Cutout) -> (Vec<V3>, Vec<f64>) {
        let none = c.points.len();
        let mut normals = vec![ORIGIN; none];
        for h in 0..self.corners.len() {
            let v = c.place[self.corners[h]];
            if v == none {
                continue;
            }
            let at = self.corner(h);
            let u = self.corner(after(h)).minus(at);
            let w = self.corner(before(h)).minus(at);
            let n = u.cross(w);
            let angle = atan2(n.len(), u.dot(w));
            normals[v] = normals[v].plus(n.unit().times(angle));
        }
        for n in &mut normals {
            *n = n.unit();
        }
        let mut least = vec![1.0f64; none];
        for t in 0..self.triangle_count() {
            let around =
                [c.place[self.corners[3 * t]], c.place[self.corners[3 * t + 1]], c.place[self.corners[3 * t + 2]]];
            if around[0] == none && around[1] == none && around[2] == none {
                continue;
            }
            let up = self.normal(t).unit();
            for v in around {
                if v != none {
                    least[v] = least[v].min(normals[v].dot(up));
                }
            }
        }
        (normals, least)
    }

    /// Whether some corner has no way outward
    pub(crate) fn has_stuck_corner(&self) -> bool {
        self.outward(&self.cutout_whole(self.bounds())).1.iter().any(|&x| is_stuck(x))
    }

    #[inline]
    fn leader(&self, h: usize) -> usize {
        if self.leads(h) { h } else { self.pair[h] }
    }

    fn turn_of_copy(&self, t: usize) -> usize {
        let (a, b, c) = (self.leader(3 * t), self.leader(3 * t + 1), self.leader(3 * t + 2));
        if a < b {
            if a < c { 1 } else { 2 }
        } else if b < c {
            0
        } else {
            2
        }
    }
}

impl Cutout {
    #[inline]
    pub fn side_in_whole(&self, h: usize) -> usize {
        3 * self.triangles[h / 3] + h % 3
    }

    #[inline]
    pub fn leads(&self, h: usize) -> bool {
        self.corners[h] < self.corners[after(h)]
    }

    pub fn normal(&self, t: usize, at: &[V3]) -> V3 {
        let a = at[self.corners[3 * t]];
        at[self.corners[3 * t + 1]].minus(a).cross(at[self.corners[3 * t + 2]].minus(a))
    }

    pub fn tree(&self, grow: f64) -> BoxTree {
        BoxTree::new(
            (0..self.triangles.len())
                .map(|t| {
                    Bounds::of(&[
                        self.at[self.corners[3 * t]],
                        self.at[self.corners[3 * t + 1]],
                        self.at[self.corners[3 * t + 2]],
                    ])
                    .grown(grow)
                })
                .collect(),
        )
    }

    /// Which triangles come out of a Boolean as they went in
    pub fn untouched(&self, kept: &Kept, cuts: &[Hit], pierces: &[Hit]) -> Vec<bool> {
        let mut same: Vec<bool> = (0..self.triangles.len()).map(|t| kept.times[self.corners[3 * t]] == 1).collect();
        for h in cuts {
            same[h.edge / 3] = false;
            if let Some(g) = self.pair[h.edge] {
                same[g / 3] = false;
            }
        }
        for h in pierces {
            same[h.face] = false;
        }
        same
    }

    /// The sides here whose edge a left-out triangle stands for, with the number of the side there
    pub fn borrowed(&self, whole: &Solid) -> Vec<(usize, usize)> {
        let mut found = vec![];
        for h in 0..self.corners.len() {
            if self.pair[h].is_none() && !self.leads(h) {
                found.push((whole.pair[self.side_in_whole(h)], h));
            }
        }
        found.sort();
        found
    }
}

/// A side of a triangle that was left out, where the surface goes on from a cut one
#[derive(Clone, Copy)]
pub struct Rim {
    pub seam: usize,
    pub side: usize,
}

/// The solid that a Boolean puts together, before it is cleaned
pub struct Raw {
    pub solid: Solid,
    pub fresh: Vec<bool>,
}

const NO_COPY: usize = usize::MAX;

/// The new surface as it grows
pub struct Assembly {
    points: Vec<V3>,
    corners: Vec<usize>,
    of: Vec<FaceNumber>,
    fresh: Vec<bool>,
    row: Vec<usize>,
    copy: Vec<usize>,
}

/// The new triangles of a Boolean, with the triangle that each one comes from
pub struct Woven<'a> {
    pub corners: &'a [usize],
    pub from: &'a [usize],
}

impl Assembly {
    pub fn new(points: &[V3]) -> Assembly {
        Assembly { points: points.to_vec(), corners: vec![], of: vec![], fresh: vec![], row: vec![], copy: vec![] }
    }

    /// Adds what is left of one solid, the first one first
    #[expect(clippy::too_many_arguments, reason = "the same list as in Blood")]
    pub fn add(
        &mut self,
        whole: &Solid,
        near: &Cutout,
        keeps: bool,
        woven: &Woven,
        old: &[bool],
        first: usize,
        names: usize,
    ) {
        let count = whole.triangle_count();
        let copies = keeps && near.triangles.len() < count;
        let place = self.points.len();
        if copies {
            for &p in &whole.points {
                self.points.push(p);
            }
        }
        let mut at = 0;
        for t in 0..count {
            let name = FaceNumber { index: names + whole.faces.of[t].index };
            if at < near.triangles.len() && near.triangles[at] == t {
                self.copy.push(NO_COPY);
                let mut next = self.row.len();
                while next < woven.from.len() && woven.from[next] == first + at {
                    self.row.push(self.of.len());
                    for &c in &woven.corners[3 * next..3 * next + 3] {
                        self.corners.push(c);
                    }
                    self.of.push(name);
                    self.fresh.push(!whole.at_rest || !old[at]);
                    next += 1;
                }
                at += 1;
                continue;
            }
            if !copies {
                self.copy.push(NO_COPY);
                continue;
            }
            let turn = whole.turn_of_copy(t);
            self.copy.push(3 * self.of.len() + turn);
            for k in 0..3 {
                self.corners.push(place + whole.corners[3 * t + (k + 3 - turn) % 3]);
            }
            self.of.push(name);
            self.fresh.push(!whole.at_rest);
        }
    }

    #[inline]
    fn side(&self, h: usize) -> usize {
        let c = self.copy[h / 3];
        c - c % 3 + (h + c) % 3
    }

    fn settled(&self, h: usize, count: usize, rims: &[Rim]) -> usize {
        if h < count { 3 * self.row[h / 3] + h % 3 } else { self.side(rims[h - count].side) }
    }

    /// Resolves which sides lie opposite each other, or gives nothing back when nothing is left
    pub fn finish(self, p: &Solid, q: &Solid, woven: &Weave, rims: &[Rim], turns: bool) -> Option<Raw> {
        if self.corners.is_empty() {
            return None;
        }
        let mut pair = vec![0; self.corners.len()];
        self.link_copies(p, 0, &mut pair);
        self.link_copies(q, 3 * p.triangle_count(), &mut pair);
        let count = woven.corners.len();
        let mut joins = woven.joins.clone();
        for (i, rim) in rims.iter().enumerate() {
            joins.push((Side::Half(count + i), Side::Edge(rim.seam ^ 1)));
        }
        for link in settle_joins(&joins) {
            let (one, other) = (self.settled(link.0, count, rims), self.settled(link.1, count, rims));
            pair[one] = other;
            pair[other] = one;
        }
        let Assembly { points, corners, of, fresh, .. } = self;
        let mut faces = p.faces.followed_by(&q.faces, of);
        if turns {
            for i in p.face_count()..faces.surfaces.len() {
                faces.surfaces[i] = faces.surfaces[i].flipped();
            }
        }
        Some(Raw { solid: Solid::from_sides(&points, &corners, pair, faces), fresh })
    }

    fn link_copies(&self, whole: &Solid, first: usize, pair: &mut [usize]) {
        for h in 0..whole.corners.len() {
            let other = first + whole.pair[h];
            if self.copy[(first + h) / 3] != NO_COPY && self.copy[other / 3] != NO_COPY {
                pair[self.side(first + h)] = self.side(other);
            }
        }
    }
}
