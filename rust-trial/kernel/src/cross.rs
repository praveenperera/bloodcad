//! `cad/boolean_cross.blood`

use crate::bounds::Bounds;
use crate::exact::{Nudged, is_before, meet_plane, side_of_line, side_of_plane};
use crate::math::{ORIGIN, V3, v3};
use crate::near::{Cutout, is_stuck};
use crate::solid::{Solid, after};
use crate::tolerance::{HAIR, SPECK};
use crate::tree::BoxTree;

/// Two solids, ready for questions about them
pub struct Pairing {
    pub p: Cutout,
    pub q: Cutout,
    pub moved: Vec<V3>,
    pub normals: Vec<V3>,
    pub grow: f64,
}

/// Which solid owns the edge in an edge-triangle question
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Role {
    FirstCuts,
    SecondCuts,
}

/// A place where an edge passes through a triangle
#[derive(Clone, Copy)]
pub struct Hit {
    pub edge: usize,
    pub face: usize,
    pub s: i64,
    pub at: V3,
    pub nudged: V3,
}

#[inline]
fn one_if(b: bool) -> i64 {
    i64::from(b)
}

fn clear_side(p: V3, q: V3, at: V3) -> i64 {
    let one = (q.x - p.x) * (at.y - p.y);
    let two = (q.y - p.y) * (at.x - p.x);
    let doubt = 1e-14 * (one.abs() + two.abs());
    if one - two > doubt {
        1
    } else if two - one > doubt {
        -1
    } else {
        0
    }
}

impl Cutout {
    #[inline]
    fn stands(&self, h: usize) -> bool {
        self.pair[h].is_none() || self.leads(h)
    }
}

impl Pairing {
    pub fn new(p: &Solid, near_p: Cutout, near_q: Cutout, grow: f64, stuck_reach: f64) -> Pairing {
        let (normals, leanings) = p.outward(&near_p);
        let reach: Vec<f64> =
            leanings.iter().map(|&x| if is_stuck(x) { stuck_reach } else { 1.0 / x.max(0.25) }).collect();
        let moved = (0..near_p.at.len()).map(|i| near_p.at[i].plus(normals[i].times(grow * HAIR * reach[i]))).collect();
        Pairing { p: near_p, q: near_q, moved, normals, grow }
    }

    fn nudged(&self, v: usize, first: bool) -> Nudged {
        if first {
            Nudged { at: self.moved[v], push: self.normals[v].times(self.grow), first }
        } else {
            Nudged { at: self.q.at[v], push: ORIGIN, first }
        }
    }

    #[inline]
    fn point_at(&self, h: usize, first: bool) -> usize {
        if first { self.p.corners[h] } else { self.q.corners[h] }
    }
    #[inline]
    fn leads(&self, h: usize, first: bool) -> bool {
        if first { self.p.leads(h) } else { self.q.leads(h) }
    }

    fn ends(&self, h: usize, first: bool) -> (usize, usize) {
        let (a, b) = (self.point_at(h, first), self.point_at(after(h), first));
        if a < b { (a, b) } else { (b, a) }
    }

    fn over(&self, v: usize, h: usize, role: Role) -> i64 {
        let first = role == Role::FirstCuts;
        let at = self.nudged(v, first);
        let (low, high) = self.ends(h, !first);
        let from = self.nudged(low, !first);
        let to = self.nudged(high, !first);
        let s = if first {
            one_if(is_before(&at, &to)) - one_if(is_before(&at, &from))
        } else {
            one_if(is_before(&from, &at)) - one_if(is_before(&to, &at))
        };
        if s == 0 {
            return 0;
        }
        let side = side_of_line(&from, &to, &at) * s;
        if if first { side < 0 } else { side > 0 } { s } else { 0 }
    }

    fn crossed(&self, a: usize, b: usize) -> i64 {
        let (from_a, to_a) = self.ends(a, true);
        let (from_b, to_b) = self.ends(b, false);
        let s = self.over(to_a, b, Role::FirstCuts) - self.over(from_a, b, Role::FirstCuts)
            + self.over(to_b, a, Role::SecondCuts)
            - self.over(from_b, a, Role::SecondCuts);
        if s == 0 {
            return 0;
        }
        let side = side_of_plane(
            &self.nudged(from_a, true),
            &self.nudged(to_a, true),
            &self.nudged(to_b, false),
            &self.nudged(from_b, false),
        );
        if side * s < 0 { s } else { 0 }
    }

    fn above(&self, v: usize, t: usize, role: Role) -> i64 {
        let first = role == Role::FirstCuts;
        let mut s = 0;
        for h in 3 * t..3 * t + 3 {
            let o = self.over(v, h, role);
            s += if first == self.leads(h, !first) { -o } else { o };
        }
        if s == 0 {
            return 0;
        }
        let f = self.face_corners(t, !first);
        let side = side_of_plane(&f[0], &f[1], &f[2], &self.nudged(v, first)) * s;
        if if first { side > 0 } else { side < 0 } { s } else { 0 }
    }

    fn face_corners(&self, t: usize, first: bool) -> [Nudged; 3] {
        [
            self.nudged(self.point_at(3 * t, first), first),
            self.nudged(self.point_at(3 * t + 1, first), first),
            self.nudged(self.point_at(3 * t + 2, first), first),
        ]
    }

    fn pierce(&self, edge: usize, face: usize, role: Role) -> Option<Hit> {
        let first = role == Role::FirstCuts;
        let from = self.point_at(edge, first);
        let to = self.point_at(after(edge), first);
        if self.passes_beside(from, to, face, first) {
            return None;
        }
        let mut s = self.above(from, face, role) - self.above(to, face, role);
        if !first {
            s = -s;
        }
        for h in 3 * face..3 * face + 3 {
            let c = if first { self.crossed(edge, h) } else { self.crossed(h, edge) };
            s -= if self.leads(h, !first) { c } else { -c };
        }
        if s == 0 {
            return None;
        }
        let f = self.face_corners(face, !first);
        let at = meet_plane(&self.nudged(from, first), &self.nudged(to, first), &f[0], &f[1], &f[2]);
        Some(Hit { edge, face, s, at: self.settled(edge, face, first, at), nudged: at })
    }

    fn passes_beside(&self, from: usize, to: usize, face: usize, first: bool) -> bool {
        let (a, b) = (self.nudged(from, first).at, self.nudged(to, first).at);
        for i in 0..3 {
            let p = self.nudged(self.point_at(3 * face + i, !first), !first).at;
            let q = self.nudged(self.point_at(3 * face + (i + 1) % 3, !first), !first).at;
            let tip = self.nudged(self.point_at(3 * face + (i + 2) % 3, !first), !first).at;
            let inside = clear_side(p, q, tip);
            if inside != 0 && clear_side(p, q, a) == -inside && clear_side(p, q, b) == -inside {
                return true;
            }
        }
        false
    }

    fn settled(&self, edge: usize, face: usize, first: bool, at: V3) -> V3 {
        let g =
            [self.still_at(3 * face, !first), self.still_at(3 * face + 1, !first), self.still_at(3 * face + 2, !first)];
        let from = self.still_at(edge, first);
        let to = self.still_at(after(edge), first);
        let up = g[1].minus(g[0]).cross(g[2].minus(g[0])).unit();
        let low = from.minus(g[0]).dot(up);
        let high = to.minus(g[0]).dot(up);
        let d = to.minus(from);
        let t = low / (low - high);
        let there = if t < 0.5 { from.plus(d.times(t)) } else { to.plus(d.times(high / (low - high))) };
        let clear = low * high < 0.0 && low.abs().min(high.abs()) > 1000.0 * HAIR;
        if there.minus(at).len() <= (if clear { 10000.0 } else { 100.0 }) * HAIR {
            return there;
        }
        let (starts, ends) = (low.abs() <= 0.01 * HAIR, high.abs() <= 0.01 * HAIR);
        if starts && high.abs() > 100.0 * HAIR {
            return from;
        }
        if ends && low.abs() > 100.0 * HAIR {
            return to;
        }
        if !starts || !ends {
            return at;
        }
        let along = at.minus(from).dot(d.unit()).clamp(0.0, d.len());
        if along <= SPECK {
            return from;
        }
        if along >= d.len() - SPECK {
            return to;
        }
        for i in 0..3 {
            let inward = up.cross(g[(i + 1) % 3].minus(g[i])).unit();
            if at.minus(g[i]).dot(inward).abs() > SPECK {
                continue;
            }
            let start = from.minus(g[i]).dot(inward);
            let spot = from.plus(d.times(start / (start - to.minus(g[i]).dot(inward))));
            if spot.minus(at).len() <= 1000.0 * HAIR {
                return spot;
            }
        }
        from.plus(d.unit().times(along))
    }

    fn still_at(&self, h: usize, first: bool) -> V3 {
        if first { self.p.at[self.p.corners[h]] } else { self.q.at[self.q.corners[h]] }
    }

    /// Every crossing of an edge of one solid with a triangle of the other
    pub fn hits(&self, tree: &BoxTree, role: Role) -> Vec<Hit> {
        let mut hits = vec![];
        let mut stack = vec![];
        let mut near = vec![];
        let first = role == Role::FirstCuts;
        let sides = if first { self.p.corners.len() } else { self.q.corners.len() };
        for h in 0..sides {
            if !self.leads(h, first) {
                continue;
            }
            let from = self.nudged(self.point_at(h, first), first).at;
            let to = self.nudged(self.point_at(after(h), first), first).at;
            near.clear();
            tree.collect_unless(
                &Bounds::of(&[from, to]),
                |i| tree.nodes[i].bounds.is_passed_by(from, to),
                &mut stack,
                &mut near,
            );
            near.sort();
            for &f in &near {
                if let Some(hit) = self.pierce(h, f, role) {
                    hits.push(hit);
                }
            }
        }
        hits
    }

    /// How many times the other solid surrounds each point of the one that `role` names
    pub fn winding(&self, tree: &BoxTree, role: Role, hits: &[Hit]) -> Vec<i64> {
        if role == Role::FirstCuts {
            self.winding_along(&self.p, &self.moved, self.q.bounds, tree, role, hits)
        } else {
            self.winding_along(&self.q, &self.q.at, self.p.bounds, tree, role, hits)
        }
    }

    fn winding_along(
        &self,
        own: &Cutout,
        at: &[V3],
        other: Bounds,
        tree: &BoxTree,
        role: Role,
        hits: &[Hit],
    ) -> Vec<i64> {
        let n = at.len();
        let mut change = vec![0i32; own.corners.len()];
        for h in hits {
            change[h.edge] += h.s as i32;
        }
        let mut first = vec![0usize; n + 1];
        for h in 0..own.corners.len() {
            if !own.stands(h) {
                continue;
            }
            first[own.corners[h] + 1] += 1;
            first[own.corners[after(h)] + 1] += 1;
        }
        for v in 0..n {
            first[v + 1] += first[v];
        }
        let mut next = first.clone();
        let mut sides = vec![0usize; first[n]];
        for h in 0..own.corners.len() {
            if !own.stands(h) {
                continue;
            }
            for v in [own.corners[h], own.corners[after(h)]] {
                sides[next[v]] = h;
                next[v] += 1;
            }
        }
        let mut result = vec![0i64; n];
        let mut known = vec![false; n];
        let mut stack = vec![];
        let mut near = vec![];
        let mut work = vec![];
        let around = other.grown(8.0 * HAIR);
        for searches in [false, true] {
            for start in 0..n {
                if known[start] {
                    continue;
                }
                if searches {
                    result[start] = self.winding_at(start, tree, role, &mut stack, &mut near);
                } else if around.touches(&Bounds { low: at[start], high: at[start] }) {
                    continue;
                }
                known[start] = true;
                work.push(start);
                while let Some(v) = work.pop() {
                    for &h in &sides[first[v]..first[v + 1]] {
                        let step = i64::from(change[h]);
                        let (to, value) = if own.corners[h] == v {
                            (own.corners[after(h)], result[v] - step)
                        } else {
                            (own.corners[h], result[v] + step)
                        };
                        if known[to] {
                            continue;
                        }
                        known[to] = true;
                        result[to] = value;
                        work.push(to);
                    }
                }
            }
        }
        result
    }

    fn winding_at(&self, v: usize, tree: &BoxTree, role: Role, stack: &mut Vec<usize>, near: &mut Vec<usize>) -> i64 {
        let first = role == Role::FirstCuts;
        let at = if first { self.moved[v] } else { self.q.at[v] };
        let probe = if first {
            Bounds { low: at, high: v3(at.x, at.y, f64::INFINITY) }
        } else {
            Bounds { low: v3(at.x, at.y, f64::NEG_INFINITY), high: at }
        };
        near.clear();
        tree.collect(&probe, stack, near);
        let mut sum = 0;
        for &f in near.iter() {
            sum += self.above(v, f, role);
        }
        if first { sum } else { -sum }
    }
}
