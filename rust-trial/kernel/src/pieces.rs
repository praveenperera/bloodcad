//! `cad/surfaces.blood`, with `split_shells`, `turns_around_by` and `nearest_point` that it needs

use crate::bounds::Bounds;
use crate::math::{V3, atan2};
use crate::tangle::Facet;
use crate::tree::{BoxTree, TreeKind};
use std::cmp::Ordering;
use std::collections::HashMap;

const SURFACE_SPOTS: usize = 64;

/// The surfaces of a mesh, to find the body that a cavity belongs to
///
/// Blood builds a whole `Solid` for each one, with new point and face numbers. Only the corners matter here, so this
/// part does less than Blood does. It runs only for a cavity that nearly touches another surface
pub struct Pieces {
    of: Vec<Vec<[V3; 3]>>,
    volumes: Vec<f64>,
    boxes: Vec<Bounds>,
    by_size: Vec<usize>,
    trees: HashMap<usize, BoxTree>,
    homes: HashMap<usize, Option<usize>>,
}

impl Pieces {
    pub fn new(facets: &[Facet], pair: &[usize], shell: &[usize], count: usize) -> Pieces {
        debug_assert!(pair.len() == 3 * facets.len());
        let mut of: Vec<Vec<[V3; 3]>> = (0..count).map(|_| vec![]).collect();
        for (t, f) in facets.iter().enumerate() {
            of[shell[t]].push(f.at);
        }
        let volumes: Vec<f64> = of.iter().map(|p| volume(p)).collect();
        let mut by_size: Vec<usize> = (0..count).filter(|&i| volumes[i] > 0.0).collect();
        by_size.sort_by(|&a, &b| {
            if volumes[a] < volumes[b] {
                Ordering::Less
            } else if volumes[a] > volumes[b] {
                Ordering::Greater
            } else {
                a.cmp(&b)
            }
        });
        let boxes = of.iter().map(|p| Bounds::of(p.as_flattened())).collect();
        Pieces { of, volumes, boxes, by_size, trees: HashMap::new(), homes: HashMap::new() }
    }

    /// The body that a surface belongs to, by the number of its outside
    pub fn home(&mut self, i: usize) -> Option<usize> {
        if self.volumes[i] > 0.0 {
            return Some(i);
        }
        if let Some(&known) = self.homes.get(&i) {
            return known;
        }
        let home = self.innermost(i);
        self.homes.insert(i, home);
        home
    }

    fn innermost(&mut self, i: usize) -> Option<usize> {
        for &o in &self.by_size {
            if !self.boxes[o].holds(&self.boxes[i]) {
                continue;
            }
            let body = &self.of[o];
            let tree =
                self.trees.entry(o).or_insert_with(|| BoxTree::new(body.iter().map(|t| Bounds::of(t)).collect()));
            if turns_around_by(body, tree, &self.of[i]) > 0 {
                return Some(o);
            }
        }
        None
    }
}

fn volume(p: &[[V3; 3]]) -> f64 {
    let o = p[0][0];
    let mut six = 0.0;
    for t in p {
        six += t[0].minus(o).dot(t[1].minus(o).cross(t[2].minus(o)));
    }
    six / 6.0
}

fn turns_around_by(s: &[[V3; 3]], tree: &BoxTree, inner: &[[V3; 3]]) -> i64 {
    let count = inner.len();
    let tries = count.min(SURFACE_SPOTS);
    let mut spot = inner[0][0];
    let mut farthest = -1.0;
    for k in 0..tries {
        let t = inner[k * count / tries];
        for p in [t[0], t[1], t[2], t[0].plus(t[1]).plus(t[2]).times(1.0 / 3.0)] {
            let gap = nearest_point(s, tree, p).minus(p).len();
            if gap > farthest {
                farthest = gap;
                spot = p;
            }
        }
    }
    let mut sum = 0.0;
    for &t in s {
        sum += solid_angle(t, spot);
    }
    (sum / (4.0 * std::f64::consts::PI)).round() as i64
}

pub(crate) fn solid_angle(t: [V3; 3], p: V3) -> f64 {
    let a = t[0].minus(p);
    let b = t[1].minus(p);
    let c = t[2].minus(p);
    let bottom = a.len() * b.len() * c.len() + a.dot(b) * c.len() + b.dot(c) * a.len() + c.dot(a) * b.len();
    2.0 * atan2(a.dot(b.cross(c)), bottom)
}

fn nearest_point(s: &[[V3; 3]], tree: &BoxTree, p: V3) -> V3 {
    let probe = Bounds { low: p, high: p };
    let mut best = f64::INFINITY;
    let mut at = p;
    let mut stack = vec![0];
    while let Some(i) = stack.pop() {
        let node = &tree.nodes[i];
        if node.bounds.gap2(&probe) >= best {
            continue;
        }
        match node.kind {
            TreeKind::Leaf { first, count } => {
                for k in first..first + count {
                    let t = s[tree.order[k]];
                    let x = closest_on_triangle(p, t[0], t[1], t[2]);
                    let d = x.minus(p).dot(x.minus(p));
                    if d < best {
                        best = d;
                        at = x;
                    }
                }
            }
            TreeKind::Branch { right } => {
                let near_left = tree.nodes[i + 1].bounds.gap2(&probe) <= tree.nodes[right].bounds.gap2(&probe);
                stack.push(if near_left { right } else { i + 1 });
                stack.push(if near_left { i + 1 } else { right });
            }
        }
    }
    at
}

fn closest_on_triangle(p: V3, a: V3, b: V3, c: V3) -> V3 {
    let n = b.minus(a).cross(c.minus(a));
    let nn = n.dot(n);
    if nn > 0.0 {
        let inside = n.dot(b.minus(a).cross(p.minus(a))) >= 0.0
            && n.dot(c.minus(b).cross(p.minus(b))) >= 0.0
            && n.dot(a.minus(c).cross(p.minus(c))) >= 0.0;
        if inside {
            return p.minus(n.times(p.minus(a).dot(n) / nn));
        }
    }
    let mut best = closest_on_segment(p, a, b);
    for q in [closest_on_segment(p, b, c), closest_on_segment(p, c, a)] {
        if q.minus(p).len() < best.minus(p).len() {
            best = q;
        }
    }
    best
}

fn closest_on_segment(p: V3, a: V3, b: V3) -> V3 {
    let d = b.minus(a);
    let dd = d.dot(d);
    if dd > 0.0 { a.plus(d.times((p.minus(a).dot(d) / dd).clamp(0.0, 1.0))) } else { a }
}
