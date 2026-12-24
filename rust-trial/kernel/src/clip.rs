//! `cad/clip.blood`

use crate::bounds::Bounds;
use crate::clip_ears::{Ear, EarIndex, Hindrance, Rating, runs_inside};
use crate::clip_holes::LoopIndex;
use crate::math::{V2, v2, v3};
use crate::region::segment_gap;
use crate::tolerance::SPECK;
use std::cmp::Ordering;

/// One side of a mesh edge during assembly
#[derive(Clone, Copy)]
pub enum Side {
    /// A side of a polygon edge, and `k ^ 1` its other side
    Edge(usize),
    /// A finished triangle side
    Half(usize),
}

/// Triangles with the sides that lie opposite each other
#[derive(Default)]
pub struct Weave {
    pub corners: Vec<usize>,
    pub joins: Vec<(Side, Side)>,
}

impl Weave {
    fn join(&mut self, a: Side, b: Side) {
        self.joins.push((a, b));
    }
}

/// A polygon corner. `opposite` lies across the edge from this corner to `next`
#[derive(Clone, Copy)]
pub struct Node {
    pub at: V2,
    pub vertex: usize,
    pub opposite: Side,
    pub prev: usize,
    pub next: usize,
    pub quality: f64,
}

/// Cuts polygons with holes into triangles by removing ears
#[derive(Default)]
pub struct Clipper {
    pub nodes: Vec<Node>,
    pub loops: Vec<usize>,
    pub next_edge: usize,
}

/// Heights below this count as flat while choosing ears
pub const FLAT: f64 = 1e-9;
/// Quality of a corner that cannot be an ear
pub const BLOCKED: f64 = -1.0;
/// Quality of a corner that goes before all others
const FIRST: f64 = 2.0;

/// Signed distance of `p` to the left of the line from `a` to `b`
pub fn left_of(a: V2, b: V2, p: V2) -> f64 {
    let d = b.minus(a);
    let n = d.len();
    if n > 0.0 { d.cross(p.minus(a)) / n } else { 0.0 }
}

fn in_wedge(prev: V2, at: V2, next: V2, m: V2) -> bool {
    let convex = next.minus(at).cross(prev.minus(at)) >= 0.0;
    let after = next.minus(at).cross(m.minus(at)) >= 0.0;
    let before = m.minus(at).cross(prev.minus(at)) >= 0.0;
    if convex { after && before } else { after || before }
}

impl Clipper {
    pub fn clear(&mut self) {
        self.nodes.clear();
        self.loops.clear();
    }

    pub fn add(&mut self, at: V2, vertex: usize, opposite: Side, next: usize) {
        self.nodes.push(Node { at, vertex, opposite, prev: 0, next, quality: BLOCKED });
    }

    /// Links the loop through `head` backwards and registers it
    pub fn close_loop(&mut self, head: usize) {
        let mut i = head;
        loop {
            let next = self.nodes[i].next;
            self.nodes[next].prev = i;
            i = next;
            if i == head {
                break;
            }
        }
        self.loops.push(head);
    }

    pub fn area(&self, head: usize) -> f64 {
        let mut twice = 0.0;
        let origin = self.nodes[head].at;
        let mut i = self.nodes[head].next;
        while i != head {
            let next = self.nodes[i].next;
            twice += self.nodes[i].at.minus(origin).cross(self.nodes[next].at.minus(origin));
            i = next;
        }
        twice / 2.0
    }

    fn encloses(&self, head: usize, p: V2) -> bool {
        let mut inside = false;
        let mut i = head;
        loop {
            if self.passes_right(i, p) {
                inside = !inside;
            }
            i = self.nodes[i].next;
            if i == head {
                break;
            }
        }
        inside
    }

    fn bridge(&mut self, a: usize, b: usize) {
        let edge = self.next_edge;
        self.next_edge += 1;
        let na = self.nodes[a];
        let nb = self.nodes[b];
        let a2 = self.nodes.len();
        let b2 = a2 + 1;
        self.nodes.push(Node { prev: b2, ..na });
        self.nodes.push(Node { next: a2, opposite: Side::Edge(2 * edge), ..nb });
        self.nodes[na.next].prev = a2;
        self.nodes[nb.prev].next = b2;
        self.nodes[b2].prev = nb.prev;
        self.nodes[a].next = b;
        self.nodes[a].opposite = Side::Edge(2 * edge + 1);
        self.nodes[b].prev = a;
    }

    fn visible(&self, index: &mut LoopIndex, head: usize, m: V2) -> Option<usize> {
        let mut best = None;
        let mut hit = f64::INFINITY;
        let mut near = vec![];
        let right = Bounds { low: v3(m.x - FLAT, m.y, 0.0), high: v3(f64::INFINITY, m.y, 0.0) };
        index.near(self, head, &right, &mut near);
        for &i in &near {
            let next = self.nodes[i].next;
            let a = self.nodes[i].at;
            let b = self.nodes[next].at;
            if a.y <= m.y && b.y > m.y {
                let x = a.x + (b.x - a.x) * (m.y - a.y) / (b.y - a.y);
                if x >= m.x - FLAT && x < hit {
                    hit = x;
                    best = Some(if a.x > b.x { i } else { next });
                }
            }
        }
        let first = best?;
        let target = self.nodes[first].at;
        let crossing = v2(hit, m.y);
        let mut winner = first;
        let mut slope = if target.x > m.x { (target.y - m.y).abs() / (target.x - m.x) } else { f64::INFINITY };
        let up = target.y >= m.y;
        let farthest = hit.max(target.x);
        let low = v3(m.x, m.y.min(target.y), 0.0);
        let view = Bounds { low, high: v3(farthest, m.y.max(target.y), 0.0) }.grown(SPECK);
        index.near(self, head, &view, &mut near);
        for &i in &near {
            let p = self.nodes[i].at;
            let same = p.x == target.x && p.y == target.y;
            if !same && p.x > m.x && p.x <= farthest {
                let inside = if up {
                    left_of(m, crossing, p) >= -FLAT
                        && left_of(crossing, target, p) >= -FLAT
                        && left_of(target, m, p) >= -FLAT
                } else {
                    left_of(m, target, p) >= -FLAT
                        && left_of(target, crossing, p) >= -FLAT
                        && left_of(crossing, m, p) >= -FLAT
                };
                if inside {
                    let s = (p.y - m.y).abs() / (p.x - m.x);
                    let best = self.nodes[winner].at;
                    let off = if p.x < best.x { left_of(m, best, p) } else { left_of(m, p, best) };
                    if if off.abs() <= FLAT { p.x < best.x } else { s < slope } {
                        slope = s;
                        winner = i;
                    }
                }
            }
        }
        let at = self.nodes[winner].at;
        let spot = v3(at.x, at.y, 0.0);
        index.near(self, head, &Bounds { low: spot, high: spot }, &mut near);
        for &i in &near {
            let n = self.nodes[i];
            if n.at.x == at.x && n.at.y == at.y && in_wedge(self.nodes[n.prev].at, n.at, self.nodes[n.next].at, m) {
                return Some(i);
            }
        }
        Some(winner)
    }

    fn home_of(&self, hole: usize, outer: &[usize]) -> Option<usize> {
        let mut home = None;
        let mut least = SPECK;
        let mut smallest = f64::INFINITY;
        for &head in outer {
            let mut out: f64 = 0.0;
            let mut i = hole;
            loop {
                let p = self.nodes[i].at;
                if !self.encloses(head, p) {
                    out = out.max(self.gap(head, p));
                }
                i = self.nodes[i].next;
                if i == hole || out > least {
                    break;
                }
            }
            if out <= FLAT {
                out = 0.0;
            }
            let area = self.area(head);
            if out < least || out == least && area < smallest {
                least = out;
                smallest = area;
                home = Some(head);
            }
        }
        home
    }

    fn gap(&self, head: usize, p: V2) -> f64 {
        let mut least = f64::INFINITY;
        let mut i = head;
        loop {
            let next = self.nodes[i].next;
            least = least.min(segment_gap(p, self.nodes[i].at, self.nodes[next].at));
            i = next;
            if i == head {
                break;
            }
        }
        least
    }

    fn closest(&self, head: usize, p: V2) -> usize {
        let mut best = head;
        let mut i = self.nodes[head].next;
        while i != head {
            if self.nodes[i].at.minus(p).len() < self.nodes[best].at.minus(p).len() {
                best = i;
            }
            i = self.nodes[i].next;
        }
        best
    }

    fn absorb_holes(&mut self, scanned: usize) -> Vec<usize> {
        let mut index =
            if self.nodes.len() > scanned && self.loops.len() > 1 { LoopIndex::new(self) } else { LoopIndex::none() };
        let mut outer = vec![];
        let mut holes: Vec<(f64, usize)> = vec![];
        for i in 0..self.loops.len() {
            let head = self.loops[i];
            if self.area(head) >= 0.0 {
                outer.push(head);
                index.stand(head);
            } else {
                let mut right = head;
                let mut k = self.nodes[head].next;
                while k != head {
                    if self.nodes[k].at.x > self.nodes[right].at.x {
                        right = k;
                    }
                    k = self.nodes[k].next;
                }
                holes.push((self.nodes[right].at.x, right));
            }
        }
        holes.sort_by(|a, b| {
            if a.0 > b.0 {
                Ordering::Less
            } else if a.0 < b.0 {
                Ordering::Greater
            } else {
                a.1.cmp(&b.1)
            }
        });
        for (_, hole) in holes {
            let home = if index.is_used() { index.home_of(self, hole, &outer) } else { self.home_of(hole, &outer) };
            if let Some(head) = home {
                let at = self.nodes[hole].at;
                let corner = self.visible(&mut index, head, at).unwrap_or_else(|| self.closest(head, at));
                self.bridge(corner, hole);
                index.absorb(self, head, corner, hole);
            } else {
                outer.push(hole);
                index.stand(hole);
            }
        }
        outer
    }

    fn shape(&self, i: usize) -> Rating {
        let n = self.nodes[i];
        let ear = Ear { a: self.nodes[n.prev].at, b: n.at, d: self.nodes[n.next].at };
        let u = ear.b.minus(ear.a);
        let v = ear.d.minus(ear.b);
        if u.len() <= FLAT || v.len() <= FLAT {
            return Rating::Known(FIRST);
        }
        if u.dot(v) < 0.0 && u.cross(v).abs() / u.len().max(v.len()) <= FLAT {
            return Rating::Known(FIRST);
        }
        if left_of(ear.a, ear.d, ear.b) >= -FLAT { Rating::Known(BLOCKED) } else { Rating::Open(ear) }
    }

    fn rate(&self, i: usize) -> f64 {
        let ear = match self.shape(i) {
            Rating::Known(quality) => return quality,
            Rating::Open(ear) => ear,
        };
        let n = self.nodes[i];
        let mut close = false;
        let mut k = self.nodes[n.next].next;
        while k != n.prev {
            match ear.hindrance(self.nodes[k].at) {
                Hindrance::None => {}
                Hindrance::Close => close = true,
                Hindrance::Blocks => return BLOCKED,
            }
            k = self.nodes[k].next;
        }
        let sides = ear.sides();
        let mut here = ear.depths(&sides, ear.d);
        k = n.next;
        while k != n.prev {
            k = self.nodes[k].next;
            let there = ear.depths(&sides, self.nodes[k].at);
            if runs_inside(here, there) {
                return BLOCKED;
            }
            here = there;
        }
        ear.quality(close)
    }

    /// Triangulates every loop into `w`
    pub fn clip(&mut self, w: &mut Weave) {
        self.clip_with(w, crate::clip_ears::SCANNED);
    }

    pub fn clip_with(&mut self, w: &mut Weave, scanned: usize) {
        for head in self.absorb_holes(scanned) {
            self.clip_loop(head, scanned, w);
        }
    }

    fn clip_loop(&mut self, start: usize, scanned: usize, w: &mut Weave) {
        let mut head = start;
        let mut count = 0;
        let mut i = head;
        loop {
            count += 1;
            i = self.nodes[i].next;
            if i == head {
                break;
            }
        }
        let mut index = if count > scanned { EarIndex::new(&self.nodes, head) } else { EarIndex::none() };
        if count > 3 {
            self.grade_all(head, count, &mut index);
        }
        let mut fresh = true;
        while count > 3 {
            let mut best = self.best_from(head, &index);
            if self.nodes[best].quality == BLOCKED {
                if !fresh {
                    self.grade_all(head, count, &mut index);
                    fresh = true;
                    continue;
                }
                best = self.flattest(head);
            }
            let n = self.nodes[best];
            self.emit(best, w);
            if index.is_used() {
                index.remove(best, n.prev, self.nodes[n.next].at);
            }
            head = n.prev;
            count -= 1;
            self.grade(n.prev, &mut index);
            self.grade(n.next, &mut index);
            fresh = false;
        }
        if count == 3 {
            self.emit(head, w);
        }
        if count == 2 {
            w.join(self.nodes[head].opposite, self.nodes[self.nodes[head].next].opposite);
        }
    }

    fn grade(&mut self, i: usize, index: &mut EarIndex) {
        if !index.is_used() {
            self.nodes[i].quality = self.rate(i);
            return;
        }
        let quality = match self.shape(i) {
            Rating::Known(quality) => quality,
            Rating::Open(ear) => index.judge(&ear),
        };
        self.nodes[i].quality = quality;
        index.rate(i, quality);
    }

    fn grade_all(&mut self, head: usize, count: usize, index: &mut EarIndex) {
        let mut i = head;
        for _ in 0..count {
            self.grade(i, index);
            i = self.nodes[i].next;
        }
    }

    fn best_from(&self, head: usize, index: &EarIndex) -> usize {
        if index.is_used() {
            return index.best_from(head);
        }
        let mut best = head;
        let mut i = self.nodes[head].next;
        while i != head {
            if self.nodes[i].quality > self.nodes[best].quality {
                best = i;
            }
            i = self.nodes[i].next;
        }
        best
    }

    fn flattest(&self, head: usize) -> usize {
        let mut best = head;
        let mut least = f64::INFINITY;
        let mut i = head;
        loop {
            let n = self.nodes[i];
            let a = self.nodes[n.prev].at;
            let d = self.nodes[n.next].at;
            let turn = n.at.minus(a).cross(d.minus(n.at));
            let cost = if turn < 0.0 { -2.0 * turn } else { turn };
            if cost < least {
                least = cost;
                best = i;
            }
            i = n.next;
            if i == head {
                break;
            }
        }
        best
    }

    fn emit(&mut self, i: usize, w: &mut Weave) {
        let n = self.nodes[i];
        let p = self.nodes[n.prev];
        let q = self.nodes[n.next];
        let h = w.corners.len();
        w.corners.push(p.vertex);
        w.corners.push(n.vertex);
        w.corners.push(q.vertex);
        w.join(Side::Half(h), p.opposite);
        w.join(Side::Half(h + 1), n.opposite);
        if q.next == n.prev {
            w.join(Side::Half(h + 2), q.opposite);
        }
        self.nodes[n.prev].next = n.next;
        self.nodes[n.prev].opposite = Side::Half(h + 2);
        self.nodes[n.next].prev = n.prev;
    }
}
