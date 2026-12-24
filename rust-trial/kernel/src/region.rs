//! `cad/region.blood`

use crate::bounds::Bounds;
use crate::clip::{Clipper, Side, Weave};
use crate::curve::Bounds2;
use crate::math::{V2, V3};
use crate::plane::Affine;
use crate::solid::{ShapeError, after, before};
use crate::tolerance::{JOIN, SPECK};
use crate::tree::{BoxTree, by_key};
use std::collections::HashMap;

pub fn segment_gap(p: V2, a: V2, b: V2) -> f64 {
    let d = b.minus(a);
    let n = d.dot(d);
    let t = if n > 0.0 { p.minus(a).dot(d) / n } else { 0.0 };
    // like Blood's clamp, which lets no number through as it is
    let t = t.clamp(0.0, 1.0);
    p.minus(a.plus(d.times(t))).len()
}

/// Loops of points that stay apart: an outline and its holes
#[derive(Clone, Debug)]
pub struct Region {
    pub loops: Vec<Vec<V2>>,
}

fn segments_meet(a: V2, b: V2, c: V2, d: V2) -> bool {
    if a.x.max(b.x) + JOIN < c.x.min(d.x) || c.x.max(d.x) + JOIN < a.x.min(b.x) {
        return false;
    }
    if a.y.max(b.y) + JOIN < c.y.min(d.y) || c.y.max(d.y) + JOIN < a.y.min(b.y) {
        return false;
    }
    let ab = b.minus(a);
    let cd = d.minus(c);
    let c_side = ab.cross(c.minus(a));
    let d_side = ab.cross(d.minus(a));
    let a_side = cd.cross(a.minus(c));
    let b_side = cd.cross(b.minus(c));
    if (c_side > 0.0) != (d_side > 0.0) && (a_side > 0.0) != (b_side > 0.0) {
        return true;
    }
    segment_gap(a, c, d) <= JOIN
        || segment_gap(b, c, d) <= JOIN
        || segment_gap(c, a, b) <= JOIN
        || segment_gap(d, a, b) <= JOIN
}

pub fn encloses(points: &[V2], p: V2) -> bool {
    let mut inside = false;
    let mut a = points[points.len() - 1];
    for &b in points {
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (b.x - a.x) * (p.y - a.y) / (b.y - a.y) {
            inside = !inside;
        }
        a = b;
    }
    inside
}

struct Segment {
    from: V2,
    to: V2,
    at: usize,
    next: usize,
}

pub fn check_apart(loops: &[Vec<V2>]) -> Result<(), ShapeError> {
    let mut segments: Vec<Segment> = vec![];
    for l in loops {
        let n = l.len();
        if n < 3 {
            return Err(ShapeError::Degenerate);
        }
        if l.iter().any(|p| !p.in_reach()) {
            return Err(ShapeError::OutOfReach);
        }
        let start = segments.len();
        for j in 0..n {
            let (p, q, r) = (l[j], l[(j + 1) % n], l[(j + 2) % n]);
            if p.minus(q).len() <= JOIN {
                return Err(ShapeError::Degenerate);
            }
            if segment_gap(r, p, q) <= JOIN || segment_gap(p, q, r) <= JOIN {
                return Err(ShapeError::SelfCrossing);
            }
            segments.push(Segment { from: p, to: q, at: start + j, next: start + (j + 1) % n });
        }
    }
    segments.sort_by(|a, b| by_key((a.from.x.min(a.to.x), a.at), (b.from.x.min(b.to.x), b.at)));
    for i in 0..segments.len() {
        let a = &segments[i];
        let end = a.from.x.max(a.to.x) + JOIN;
        for b in &segments[i + 1..] {
            if b.from.x.min(b.to.x) > end {
                break;
            }
            if a.next == b.at || b.next == a.at {
                continue;
            }
            if segments_meet(a.from, a.to, b.from, b.to) {
                return Err(ShapeError::SelfCrossing);
            }
        }
    }
    Ok(())
}

fn loop_box(points: &[V2]) -> Bounds {
    points.iter().fold(Bounds2::around(points[0]), |b, &p| b.with(p)).flat()
}

fn polygon_area(points: &[V2]) -> f64 {
    let mut twice = 0.0;
    let mut last = points[points.len() - 1];
    for &p in points {
        twice += last.cross(p);
        last = p;
    }
    twice / 2.0
}

fn flat_height(points: &[V2], ids: [usize; 3]) -> f64 {
    let (a, b, c) = (points[ids[0]], points[ids[1]], points[ids[2]]);
    b.minus(a).cross(c.minus(a)) / b.minus(a).len().max(c.minus(b).len()).max(a.minus(c).len())
}

impl Region {
    pub fn new(loops: Vec<Vec<V2>>) -> Result<Region, ShapeError> {
        check_apart(&loops)?;
        let tree = BoxTree::new(loops.iter().map(|l| loop_box(l)).collect());
        let (mut stack, mut near) = (vec![], vec![]);
        for i in 1..loops.len() {
            let p = loops[i][0];
            if !encloses(&loops[0], p) {
                return Err(ShapeError::StrayHole);
            }
            near.clear();
            tree.collect(&Bounds2::around(p).flat(), &mut stack, &mut near);
            if near.iter().any(|&m| m != i && m != 0 && encloses(&loops[m], p)) {
                return Err(ShapeError::StrayHole);
            }
        }
        Ok(Region { loops })
    }
    pub fn point_count(&self) -> usize {
        self.loops.iter().map(Vec::len).sum()
    }
    pub fn outline(&self) -> Vec<usize> {
        self.loops.iter().map(Vec::len).collect()
    }
    pub fn placed(&self, by: &Affine) -> Vec<V3> {
        self.loops.iter().flatten().map(|&p| by.flat(p)).collect()
    }
    /// Whether triangles that all turn left have the area of the region
    pub fn is_covered(&self, triangles: &[usize]) -> bool {
        let points = self.loops.concat();
        let near = self.loops[0][0];
        let mut area = 0.0;
        for l in &self.loops {
            area += polygon_area(&l.iter().map(|p| p.minus(near)).collect::<Vec<V2>>());
        }
        let mut sum = 0.0;
        for t in triangles.as_chunks::<3>().0 {
            let a = points[t[0]];
            let twice = points[t[1]].minus(a).cross(points[t[2]].minus(a));
            if !(twice > 0.0) {
                return false;
            }
            sum += twice / 2.0;
        }
        (sum - area).abs() <= 1e-9 * area
    }
    pub fn triangles(&self) -> Vec<usize> {
        let mut clipper = Clipper::default();
        let mut start = 0;
        for l in &self.loops {
            let n = l.len();
            for i in 0..n {
                clipper.add(l[i], start + i, Side::Edge(2 * (start + i)), start + (i + 1) % n);
            }
            clipper.close_loop(start);
            start += n;
        }
        clipper.next_edge = start;
        let mut weave = Weave::default();
        clipper.clip(&mut weave);
        self.turn_needles(&mut weave.corners);
        weave.corners
    }
    fn turn_needles(&self, corners: &mut [usize]) {
        let points = self.loops.concat();
        let mut low: Vec<usize> = (0..corners.len() / 3)
            .filter(|t| flat_height(&points, [corners[3 * t], corners[3 * t + 1], corners[3 * t + 2]]) < SPECK)
            .collect();
        if low.is_empty() {
            return;
        }
        let mut sides: HashMap<(usize, usize), usize> =
            (0..corners.len()).map(|h| ((corners[h], corners[after(h)]), h)).collect();
        while let Some(t) = low.pop() {
            let span = |corners: &[usize], h: usize| points[corners[after(h)]].minus(points[corners[h]]).len();
            let mut long = 3 * t;
            for h in 3 * t..3 * t + 3 {
                if span(corners, h) > span(corners, long) {
                    long = h;
                }
            }
            let (a, b, c) = (corners[long], corners[after(long)], corners[before(long)]);
            let Some(&across) = sides.get(&(b, a)) else { continue };
            let (u, d) = (across / 3, corners[before(across)]);
            let now = flat_height(&points, [a, b, c]);
            let (one, two) = ([a, d, c], [d, b, c]);
            if now >= SPECK
                || flat_height(&points, one).min(flat_height(&points, two)) <= now.min(flat_height(&points, [b, a, d]))
            {
                continue;
            }
            for k in 0..3 {
                corners[3 * t + k] = one[k];
                corners[3 * u + k] = two[k];
                sides.insert((one[k], one[(k + 1) % 3]), 3 * t + k);
                sides.insert((two[k], two[(k + 1) % 3]), 3 * u + k);
            }
            low.push(t);
            low.push(u);
        }
    }
}
