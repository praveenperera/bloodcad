//! The places of a surface that are nearest to a point, and how often the surface goes around one

use std::f64::consts::PI;

use crate::bounds::Bounds;
use crate::ids::{Id, Triangle};
use crate::inspect_error::{InspectError, InspectErrorKind};
use crate::solid::{Solid, solid_angle};
use crate::tree::{BoxTree, TreeKind};
use crate::vector::V3;

/// The point of a triangle nearest to `p`
pub(crate) fn closest_on_triangle(p: V3, [a, b, c]: [V3; 3]) -> V3 {
    let n = (b - a).cross(c - a);
    let nn = n.dot(n);
    if nn > 0.0 && is_above(p, [a, b, c], n) {
        return p - n * ((p - a).dot(n) / nn);
    }
    let first = closest_on_segment(p, a, b);
    [closest_on_segment(p, b, c), closest_on_segment(p, c, a)]
        .into_iter()
        .fold(first, |best, q| {
            if (q - p).len() < (best - p).len() {
                q
            } else {
                best
            }
        })
}

/// Whether a point lies straight above or below a triangle with the normal `n`, or on its rim
pub(crate) fn is_above(p: V3, [a, b, c]: [V3; 3], n: V3) -> bool {
    n.dot((b - a).cross(p - a)) >= 0.0
        && n.dot((c - b).cross(p - b)) >= 0.0
        && n.dot((a - c).cross(p - c)) >= 0.0
}

/// The point of a segment nearest to `p`
pub(crate) fn closest_on_segment(p: V3, a: V3, b: V3) -> V3 {
    let d = b - a;
    let dd = d.dot(d);
    if dd > 0.0 {
        a + d * ((p - a).dot(d) / dd).clamp(0.0, 1.0)
    } else {
        a
    }
}

/// Points of a surface that `turns_around` looks at
const SURFACE_SPOTS: usize = 64;

impl Solid {
    /// A search tree over boxes around the triangles, each larger by `grow` on every side
    pub(crate) fn tree(&self, grow: f64) -> BoxTree {
        BoxTree::new(self.places().map(|t| Bounds::of(&t).grown(grow)).collect())
    }

    /// The point of the surface nearest to `p`. `tree` holds the triangles of the solid
    pub(crate) fn nearest_point(&self, tree: &BoxTree, p: V3) -> V3 {
        let probe = Bounds::point(p);
        let mut best = f64::INFINITY;
        let mut at = p;
        let mut stack = vec![0u32];
        while let Some(i) = stack.pop() {
            let node = tree.nodes[i as usize];
            if node.bounds.gap2(probe) >= best {
                continue;
            }
            match node.kind {
                TreeKind::Leaf { first, count } => {
                    for &t in &tree.order[TreeKind::leaf(first, count)] {
                        let x = closest_on_triangle(p, self.triangle(Triangle::new(t as usize)));
                        let d = (x - p).dot(x - p);
                        if d < best {
                            best = d;
                            at = x;
                        }
                    }
                }
                TreeKind::Branch { right } => {
                    let left = i + 1;
                    let gap = |k: u32| tree.nodes[k as usize].bounds.gap2(probe);
                    // the nearer one goes last, so that it comes off first
                    stack.extend(if gap(left) <= gap(right) {
                        [right, left]
                    } else {
                        [left, right]
                    });
                }
            }
        }
        at
    }

    /// Whether a point is inside. A point on the surface may count as either
    pub fn contains(&self, p: V3) -> bool {
        self.winding_at(p) > 0.5
    }

    /// The place of the surface that is nearest to a point. Fails with `BadNumber` for a point that is
    /// out of reach
    pub fn nearest(&self, p: V3) -> Result<V3, InspectError> {
        if !p.is_in_reach() {
            return Err(InspectErrorKind::BadNumber.into());
        }
        Ok(self.nearby().nearest(p))
    }

    /// Shortest distance from a point to the surface, whether the point is inside or outside
    pub fn distance_to(&self, p: V3) -> f64 {
        self.places()
            .map(|t| p.distance_to(closest_on_triangle(p, t)))
            .fold(f64::INFINITY, f64::min)
    }

    /// The winding number of a place: 1 inside and 0 outside, from every triangle by itself
    pub(crate) fn winding_at(&self, p: V3) -> f64 {
        self.places().fold(0.0, |sum, t| sum + solid_angle(t, p)) / (4.0 * PI)
    }

    /// How many times this surface closes around the surface `inner`, which may touch it but not
    /// cross it. Negative for a surface that faces inward. `tree` holds the triangles of this one
    ///
    /// On a contact the number is somewhere between two whole ones, or rounding picks one of them.
    /// So it is taken where `inner` is the farthest from this one
    pub(crate) fn turns_around(&self, tree: &BoxTree, inner: &Self) -> i64 {
        let count = inner.triangle_count();
        let tries = count.min(SURFACE_SPOTS);
        let mut farthest = -1.0;
        let mut spot = inner.triangle(Triangle::new(0))[0];
        for k in 0..tries {
            let [a, b, c] = inner.triangle(Triangle::new(k * count / tries));
            for p in [a, b, c, (a + b + c) * (1.0 / 3.0)] {
                let gap = (self.nearest_point(tree, p) - p).len();
                if gap > farthest {
                    farthest = gap;
                    spot = p;
                }
            }
        }
        self.winding_at(spot).round() as i64
    }
}

/// A solid that is ready to tell the nearest places of its surface for many points
#[derive(Clone, Debug)]
pub struct Nearby<'s> {
    solid: &'s Solid,
    tree: BoxTree,
}

impl Solid {
    /// Prepares for the nearest places to many points, which is faster than to call
    /// [`nearest`](Self::nearest) for each
    pub fn nearby(&self) -> Nearby<'_> {
        Nearby {
            solid: self,
            tree: self.tree(0.0),
        }
    }
}

impl Nearby<'_> {
    /// The place of the surface that is nearest to a point. A point out of reach comes back as it is
    pub fn nearest(&self, p: V3) -> V3 {
        if !p.is_in_reach() {
            return p;
        }
        self.solid.nearest_point(&self.tree, p)
    }
}
