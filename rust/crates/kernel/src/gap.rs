//! How two solids sit in relation to each other, and where they are nearest

use crate::bounds::Bounds;
use crate::ids::{Id, Table, Triangle};
use crate::nearest::{closest_on_segment, closest_on_triangle};
use crate::solid::Solid;
use crate::tolerance::HAIR;
use crate::tree::{BoxTree, TreeKind};
use crate::vector::V3;

/// How two solids sit in relation to each other
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Meeting {
    /// The solids share this volume in mm³
    Overlaps {
        /// In mm³
        volume: f64,
    },
    /// Proven apart. No two triangles are closer than `gap`, and neither solid lies inside the
    /// other
    Apart {
        /// In mm
        gap: f64,
    },
    /// The surfaces meet, and no shared volume was found. That is contact, or an overlap too thin
    /// to measure
    Unclear,
}

/// Surfaces this close count as meeting, in mm. A Boolean joins them too, so a larger gap stays a
/// gap in both
const MEETING: f64 = HAIR;

/// The nearest points of two surfaces
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Closest {
    /// Shortest distance in mm, 0 where the surfaces meet
    pub distance: f64,
    /// The point on the first solid. Several points can be equally near, and this is one of them
    pub first: V3,
    /// The point on the second solid
    pub second: V3,
}

/// A triangle of each of two solids, and the distance between them
#[derive(Clone, Copy)]
struct TrianglePair {
    gap: f64,
    first: Triangle,
    second: Triangle,
}

/// Where an edge of `p` passes through `q`
///
/// Where rounding makes this miss, an edge or corner is so close that the distance comes out near
/// zero anyway
fn pierce_point(p: [V3; 3], q: [V3; 3]) -> Option<V3> {
    let n = (q[1] - q[0]).cross(q[2] - q[0]);
    let h = p.map(|x| (x - q[0]).dot(n));
    for i in 0..3 {
        let j = (i + 1) % 3;
        if (h[i] > 0.0) == (h[j] > 0.0) {
            continue;
        }
        let x = p[i] + (p[j] - p[i]) * (h[i] / (h[i] - h[j]));
        let is_beside = |e: usize| n.dot((q[(e + 1) % 3] - q[e]).cross(x - q[e])) < 0.0;
        if !(0..3).any(is_beside) {
            return Some(x);
        }
    }
    None
}

/// Squared distance from a point to a triangle
fn point_gap2(p: V3, [a, b, c]: [V3; 3]) -> f64 {
    let n = (b - a).cross(c - a);
    let nn = n.dot(n);
    if nn > 0.0 {
        let is_over = n.dot((b - a).cross(p - a)) >= 0.0
            && n.dot((c - b).cross(p - b)) >= 0.0
            && n.dot((a - c).cross(p - c)) >= 0.0;
        if is_over {
            let d = (p - a).dot(n);
            return d * d / nn;
        }
    }
    edge_gap2([p, p], [a, b])
        .min(edge_gap2([p, p], [b, c]))
        .min(edge_gap2([p, p], [c, a]))
}

/// Squared distance between two segments, either of which may be a point
fn edge_gap2([a, b]: [V3; 2], [c, d]: [V3; 2]) -> f64 {
    let (u, v, w) = (b - a, d - c, a - c);
    let (uu, vv, uv) = (u.dot(u), v.dot(v), u.dot(v));
    let (uw, vw) = (u.dot(w), v.dot(w));
    let wide = uu * vv - uv * uv;
    let s = if wide > 1e-14 * uu * vv {
        ((uv * vw - vv * uw) / wide).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let t = if vv > 0.0 {
        ((uv * s + vw) / vv).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let s = if uu > 0.0 {
        ((uv * t - uw) / uu).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let e = w + u * s - v * t;
    e.dot(e)
}

fn edge(t: [V3; 3], i: usize) -> [V3; 2] {
    [t[i], t[(i + 1) % 3]]
}

/// Squared distance between two triangles
pub fn triangle_gap2(p: [V3; 3], q: [V3; 3]) -> f64 {
    if pierce_point(p, q).is_some() || pierce_point(q, p).is_some() {
        return 0.0;
    }
    let mut best = f64::INFINITY;
    for i in 0..3 {
        best = best.min(point_gap2(p[i], q)).min(point_gap2(q[i], p));
        for j in 0..3 {
            best = best.min(edge_gap2(edge(p, i), edge(q, j)));
        }
    }
    best
}

/// The points of two segments that are closest to each other
fn closest_on_segments([a, b]: [V3; 2], [c, d]: [V3; 2]) -> [V3; 2] {
    let (u, v, w) = (b - a, d - c, a - c);
    let wide = u.dot(u) * v.dot(v) - u.dot(v) * u.dot(v);
    let s = if wide > 1e-14 * u.dot(u) * v.dot(v) {
        ((u.dot(v) * v.dot(w) - v.dot(v) * u.dot(w)) / wide).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let q = closest_on_segment(a + u * s, c, d);
    [closest_on_segment(q, a, b), q]
}

/// The points of two triangles that are closest to each other
fn closest_on_triangles(p: [V3; 3], q: [V3; 3]) -> [V3; 2] {
    if let Some(x) = pierce_point(p, q).or_else(|| pierce_point(q, p)) {
        return [x, x];
    }
    let mut best = [p[0], closest_on_triangle(p[0], q)];
    let mut consider = |pair: [V3; 2]| {
        if (pair[0] - pair[1]).len() < (best[0] - best[1]).len() {
            best = pair;
        }
    };
    for i in 0..3 {
        consider([p[i], closest_on_triangle(p[i], q)]);
        consider([closest_on_triangle(q[i], p), q[i]]);
        for j in 0..3 {
            consider(closest_on_segments(edge(p, i), edge(q, j)));
        }
    }
    best
}

impl Solid {
    /// The closest triangles of this solid and `other`, which `tree` holds
    fn closest_triangles(&self, other: &Self, tree: &BoxTree) -> TrianglePair {
        let mut best = f64::INFINITY;
        let mut pair = TrianglePair {
            gap: best,
            first: Triangle::new(0),
            second: Triangle::new(0),
        };
        let mut stack: Vec<u32> = Vec::new();
        for (t, p) in self.places().enumerate() {
            let around = Bounds::of(&p);
            stack.push(0);
            while let Some(i) = stack.pop() {
                let node = tree.nodes[i as usize];
                if node.bounds.gap2(around) >= best {
                    continue;
                }
                match node.kind {
                    TreeKind::Leaf { first, count } => {
                        for &f in &tree.order[TreeKind::leaf(first, count)] {
                            if tree.boxes[f as usize].gap2(around) >= best {
                                continue;
                            }
                            let second = Triangle::new(f as usize);
                            let d = triangle_gap2(p, other.triangle(second));
                            if d < best {
                                best = d;
                                pair = TrianglePair {
                                    gap: d.sqrt(),
                                    first: Triangle::new(t),
                                    second,
                                };
                            }
                        }
                    }
                    TreeKind::Branch { right } => {
                        let left = i + 1;
                        let gap = |k: u32| tree.nodes[k as usize].bounds.gap2(around);
                        // look at the nearer half first so the other one is often skipped
                        stack.extend(if gap(left) <= gap(right) {
                            [right, left]
                        } else {
                            [left, right]
                        });
                    }
                }
            }
        }
        pair
    }

    /// Whether a surface of this solid lies inside the other one. Nothing when that is not clear,
    /// as for a point on its surface
    fn has_surface_inside(&self, other: &Self) -> Option<bool> {
        let shells = self.shells();
        let mut is_known = Table::filled(shells.count, false);
        let mut is_inside = false;
        for (t, &shell) in shells.of.numbered() {
            // one point of each surface tells for all of it, as the surfaces do not meet
            if std::mem::replace(&mut is_known[shell], true) {
                continue;
            }
            let times = other.winding_at(self.triangle(t)[0]);
            if (times - times.round()).abs() > 0.01 {
                return None;
            }
            is_inside |= times > 0.5;
        }
        Some(is_inside)
    }

    /// Compares two solids: do they share volume, or how far apart are they
    pub fn meeting(&self, other: &Self) -> Meeting {
        let gap = self.closest_triangles(other, &other.tree(0.0)).gap;
        if gap > MEETING {
            // the surfaces do not meet, so a shell lies wholly inside or wholly outside the other
            // solid
            match (
                self.has_surface_inside(other),
                other.has_surface_inside(self),
            ) {
                (Some(false), Some(false)) => return Meeting::Apart { gap },
                (None, _) | (_, None) => return Meeting::Unclear,
                _ => {}
            }
        }
        // no intersection proves nothing, as shared parts thinner than a speck are dropped
        match self.intersect(other) {
            Ok(shared) => Meeting::Overlaps {
                volume: shared.volume(),
            },
            Err(_) => Meeting::Unclear,
        }
    }

    /// The shortest distance between the surfaces of two solids, with the points where it occurs
    ///
    /// A solid inside the material of another has a distance to its surface too, so ask
    /// [`Solid::meeting`] whether two solids share volume
    pub fn closest_points(&self, other: &Self) -> Closest {
        let pair = self.closest_triangles(other, &other.tree(0.0));
        let [first, second] =
            closest_on_triangles(self.triangle(pair.first), other.triangle(pair.second));
        Closest {
            // where the distance rounds to nothing, one point serves for both
            distance: if pair.gap == 0.0 {
                0.0
            } else {
                (second - first).len()
            },
            first,
            second,
        }
    }
}
