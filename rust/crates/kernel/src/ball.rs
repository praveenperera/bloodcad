//! The widest ball inside of a solid

use crate::bounds::Bounds;
use crate::ids::{Id, Triangle};
use crate::solid::Solid;
use crate::tree::{BoxTree, TreeKind, TreeNode};
use crate::vector::V3;

pub(crate) mod over;

/// A ball inside of a solid
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InnerBall {
    /// The middle
    pub center: V3,
    /// In mm
    pub radius: f64,
}

/// How exact the radius of the widest ball is, in mm
pub(crate) const BALL_STEP: f64 = 1e-7;

/// The places on a triangle that a ball may touch, in quarters of the way to each corner. The
/// corners hold no ball, but the middle of a face can be on the edge of two triangles
const SPOTS: [[f64; 3]; 12] = [
    [0.0, 0.25, 0.75],
    [0.0, 0.5, 0.5],
    [0.0, 0.75, 0.25],
    [0.25, 0.0, 0.75],
    [0.25, 0.25, 0.5],
    [0.25, 0.5, 0.25],
    [0.25, 0.75, 0.0],
    [0.5, 0.0, 0.5],
    [0.5, 0.25, 0.25],
    [0.5, 0.5, 0.0],
    [0.75, 0.0, 0.25],
    [0.75, 0.25, 0.0],
];

/// What to do at a place where a wider ball fits than the most that was asked for
#[derive(Clone, Copy)]
enum Wider {
    Shrinks,
    IsLeftOut,
}

/// A surface that is ready for the distances of many points
#[derive(Clone)]
pub(crate) struct NearSurface {
    /// In the order of the tree
    triangles: Vec<[V3; 3]>,
    nodes: Vec<TreeNode>,
}

impl Solid {
    /// The widest ball inside that touches one of twelve places on each triangle
    ///
    /// It tells how deep two parts reach into each other, from what they share. Where walls
    /// overlap, that is a thin skin, and the ball is as wide as the skin at its thickest place.
    /// Where one part sits inside of the other, the ball is large. In a corner where two pressed
    /// walls meet, a ball between those places would be wider than the skin of both walls, by 17
    /// percent at a right angle. No limit for the walls could allow for that, so such places are
    /// not searched
    ///
    /// It is a lower end only: a wider ball can fit in between those places, twice as wide and more
    /// under a part that lies askew. [`ball_over`](Self::ball_over) proves that there is none
    ///
    /// Only a ball wider than the radius `over` counts, and the search stops at `most`. Both make
    /// it faster
    pub fn widest_ball(&self, over: f64, most: f64) -> Option<InnerBall> {
        self.widest_at_spots(over, most, Wider::Shrinks)
    }

    /// The same, without the places where a wider ball fits than one of the radius `most`
    ///
    /// Once [`ball_over`](Self::ball_over) has proven that such a ball only fits into corners of
    /// pressed walls, this gives the widest one that was found anywhere else
    pub fn widest_ball_within(&self, most: f64) -> Option<InnerBall> {
        self.widest_at_spots(0.0, most, Wider::IsLeftOut)
    }

    fn widest_at_spots(&self, over: f64, most: f64, wider: Wider) -> Option<InnerBall> {
        let size = self.bounds().size();
        // no ball inside is wider than the narrowest side of the box
        let narrowest = size.x.min(size.y).min(size.z) / 2.0;
        let limit = most.min(narrowest);
        let leaves_out = matches!(wider, Wider::IsLeftOut) && most < narrowest;
        if limit <= over {
            return None;
        }
        let mut radius = over;
        let mut best = None;
        let near = NearSurface::of(self);
        for [a, b, c] in self.places() {
            let across = (b - a).cross(c - a);
            if across.len() == 0.0 {
                continue;
            }
            let inward = across.unit() * -1.0;
            for [i, j, k] in SPOTS {
                let p = a * i + b * j + c * k;
                // balls that touch the surface in one place lie inside each other, so a wider one
                // is worth a search
                let least = (radius + BALL_STEP).min(limit);
                if least <= radius {
                    return best;
                }
                if !near.holds_ball(p, inward, least) {
                    continue;
                }
                let (mut low, mut high) = (least, limit);
                if near.holds_ball(p, inward, high) {
                    if leaves_out {
                        continue;
                    }
                    low = high;
                }
                while high - low > BALL_STEP {
                    let half = (low + high) / 2.0;
                    if near.holds_ball(p, inward, half) {
                        low = half;
                    } else {
                        high = half;
                    }
                }
                // the direction of a sliver can come out the wrong way around, and its ball then
                // lies outside
                let center = p + inward * low;
                if !self.contains(center) {
                    continue;
                }
                radius = low;
                best = Some(InnerBall { center, radius });
            }
        }
        best
    }
}

impl NearSurface {
    pub(crate) fn of(s: &Solid) -> Self {
        let BoxTree { order, nodes, .. } = s.tree(0.0);
        let place = |&t: &u32| s.triangle(Triangle::new(t as usize));
        Self {
            triangles: order.iter().map(place).collect(),
            nodes,
        }
    }

    fn holds_ball(&self, at: V3, inward: V3, radius: f64) -> bool {
        let least = (radius * (1.0 - 1e-9) - 1e-9).max(0.0);
        // nobody needs to know how far away the surface is beyond that
        self.nearest2(at + inward * radius, least * least) >= least * least
    }

    /// Squared distance to the nearest triangle, or `limit` if none is nearer
    pub(crate) fn nearest2(&self, p: V3, limit: f64) -> f64 {
        let probe = Bounds::point(p);
        let mut best = limit;
        let mut stack = vec![(0.0, 0u32)];
        while let Some((gap, i)) = stack.pop() {
            if gap >= best {
                continue;
            }
            match self.nodes[i as usize].kind {
                TreeKind::Leaf { first, count } => {
                    for &t in &self.triangles[TreeKind::leaf(first, count)] {
                        best = best.min(facet_gap2(p, t));
                    }
                }
                TreeKind::Branch { right } => {
                    let there = |k: u32| (self.nodes[k as usize].bounds.gap2(probe), k);
                    let (a, b) = (there(i + 1), there(right));
                    // the nearer half comes off the stack first, so the other one is often skipped
                    let pair = if a.0 <= b.0 { [b, a] } else { [a, b] };
                    stack.extend(pair.into_iter().filter(|x| x.0 < best));
                }
            }
        }
        best
    }
}

/// Squared distance from a point to a triangle, by the part of it that is nearest
pub(crate) fn facet_gap2(p: V3, t: [V3; 3]) -> f64 {
    let ab = t[1] - t[0];
    let ac = t[2] - t[0];
    let ap = p - t[0];
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return ap.dot(ap);
    }
    let bp = p - t[1];
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return bp.dot(bp);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let e = ap - ab * (d1 / (d1 - d3));
        return e.dot(e);
    }
    let cp = p - t[2];
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return cp.dot(cp);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let e = ap - ac * (d2 / (d2 - d6));
        return e.dot(e);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        let e = bp - (ac - ab) * ((d4 - d3) / (d4 - d3 + d5 - d6));
        return e.dot(e);
    }
    let n = ab.cross(ac);
    let h = ap.dot(n);
    h * h / n.dot(n)
}
