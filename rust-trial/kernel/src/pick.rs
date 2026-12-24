//! `cad/chosen.blood` and `cad/feature_pick.blood`: the edges of a solid near given points

use crate::edges::FLAT_EDGE;
use crate::fault::Fault;
use crate::math::V3;
use crate::solid::{ShapeError, Solid, after};
use std::collections::HashSet;

const PICK: f64 = 0.01;
const SAME_PLACE: f64 = 1e-6;
const PICK_EDGE: f64 = 0.05;
const ROUND_FACE: f64 = 0.02;
const LEVEL_TURN: f64 = 1e-4;
const DIGEST: u64 = 0xcbf2_9ce4_8422_2325;

/// Edges that belong to one solid and are refused by any other
pub struct ChosenEdges {
    of: u64,
    sides: Vec<usize>,
}

impl ChosenEdges {
    pub(crate) fn sides_on(&self, s: &Solid) -> Result<&[usize], ShapeError> {
        if self.of == s.mark() { Ok(&self.sides) } else { Err(ShapeError::WrongSolid) }
    }
}

fn stir(d: u64, word: u64) -> u64 {
    let x = (d ^ word).wrapping_mul(0x0000_0100_0000_01b3);
    x ^ x >> 29
}

/// The square of the distance between two pieces of lines
pub(crate) fn edge_gap2(a: V3, b: V3, c: V3, d: V3) -> f64 {
    let u = b.minus(a);
    let v = d.minus(c);
    let w = a.minus(c);
    let uu = u.dot(u);
    let vv = v.dot(v);
    let uv = u.dot(v);
    let uw = u.dot(w);
    let vw = v.dot(w);
    let wide = uu * vv - uv * uv;
    let s = if wide > 1e-14 * uu * vv { ((uv * vw - vv * uw) / wide).clamp(0.0, 1.0) } else { 0.0 };
    let t = if vv > 0.0 { ((uv * s + vw) / vv).clamp(0.0, 1.0) } else { 0.0 };
    let s = if uu > 0.0 { ((uv * t - uw) / uu).clamp(0.0, 1.0) } else { 0.0 };
    let e = w.plus(u.times(s)).minus(v.times(t));
    e.dot(e)
}

pub(crate) fn midway(a: V3, b: V3) -> V3 {
    a.plus(b).times(0.5)
}

impl Solid {
    fn mark(&self) -> u64 {
        let mut d = DIGEST;
        for p in &self.points {
            for x in [p.x, p.y, p.z] {
                d = stir(d, (x + 0.0).to_bits());
            }
        }
        for &c in &self.corners {
            d = stir(d, c as u64);
        }
        d
    }

    /// The whole edges that pass by the given points
    pub fn edges_at(&self, places: &[V3]) -> Result<ChosenEdges, Fault> {
        let mut sides = vec![];
        for &at in places {
            let mut near: Vec<(usize, f64)> = vec![];
            let mut nearest = PICK;
            let mut sharp = false;
            for h in 0..self.corners.len() {
                if h > self.pair[h] || self.is_level(h) {
                    continue;
                }
                let smooth = self.runs_on(h);
                let gap = edge_gap2(at, at, self.corner(h), self.corner(after(h))).sqrt();
                if gap >= (if smooth { PICK } else { PICK_EDGE }) || sharp && smooth {
                    continue;
                }
                if smooth && self.is_seam(h) {
                    continue;
                }
                if !sharp && !smooth {
                    sharp = true;
                    near.clear();
                    nearest = PICK_EDGE;
                }
                near.push((h, gap));
                nearest = nearest.min(gap);
            }
            let mut best: Option<usize> = None;
            for &(h, gap) in &near {
                if gap > nearest + SAME_PLACE || best.is_some_and(|b| self.bulge(b).abs() >= self.bulge(h).abs()) {
                    continue;
                }
                best = Some(h);
            }
            let mut whole = self.whole_edges(&[best.ok_or(Fault::Missed)?]);
            for &(h, gap) in &near {
                if gap <= nearest + SAME_PLACE && !whole.contains(&h) && !whole.contains(&self.pair[h]) {
                    return Err(Fault::Several);
                }
            }
            sides.append(&mut whole);
        }
        if sides.is_empty() {
            return Err(ShapeError::Nothing.into());
        }
        let mut sides: Vec<usize> = sides.into_iter().map(|h| if self.leads(h) { h } else { self.pair[h] }).collect();
        sides.sort();
        sides.dedup();
        Ok(ChosenEdges { of: self.mark(), sides })
    }

    fn is_level(&self, h: usize) -> bool {
        self.is_smooth(h) && self.bulge(h).abs() < LEVEL_TURN
    }
    fn sag(&self, h: usize, width: f64) -> f64 {
        width * self.bulge(h).abs() / 8.0
    }

    fn facet(&self, first: usize) -> Vec<usize> {
        let mut out = vec![first];
        let mut seen = HashSet::from([first]);
        let mut next = 0;
        while next < out.len() {
            let t = out[next];
            next += 1;
            for k in 3 * t..3 * t + 3 {
                let beside = self.pair[k] / 3;
                if self.is_level(k) && seen.insert(beside) {
                    out.push(beside);
                }
            }
        }
        out
    }

    /// Whether an edge that turns little only lies between the facets of one round face
    fn is_seam(&self, h: usize) -> bool {
        let from = self.corner(h);
        let g = self.pair[h];
        let (one, other) = (self.faces.of[h / 3], self.faces.of[g / 3]);
        if one == other && matches!(self.faces.surfaces[one.index], crate::surface::Surface::Turned { .. }) {
            return true;
        }
        let middle = midway(from, self.corner(after(h)));
        if let (Some(a), Some(b)) = (self.outward_at(h, middle), self.outward_at(g, middle)) {
            return one == other || a.cross(b).len() < FLAT_EDGE && a.dot(b) > 0.0;
        }
        let way = self.along(h);
        for start in [h / 3, g / 3] {
            for t in self.facet(start) {
                for k in 3 * t..3 * t + 3 {
                    if self.is_level(k) || !self.is_smooth(k) || self.bulge(k) * self.bulge(h) < 0.0 {
                        continue;
                    }
                    let first = self.corner(k).minus(from).cross(way).len();
                    let apart = first.max(self.corner(after(k)).minus(from).cross(way).len());
                    if apart > PICK && self.sag(h, apart) < ROUND_FACE {
                        return true;
                    }
                }
            }
        }
        false
    }
}
