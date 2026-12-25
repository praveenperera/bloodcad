//! How two solids sit in relation to each other, and where they are nearest

use crate::bounds::Bounds;
use crate::budget::{Limit, step};
use crate::error::ShapeErrorKind;
use crate::ids::{Id, Table, Triangle};
use crate::nearest::{closest_on_segment, closest_on_triangle, is_above};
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
pub(crate) const MEETING: f64 = HAIR;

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

/// Why two solids are not proven apart
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Doubt {
    /// Their surfaces meet
    Meet,
    /// One lies inside the other
    Inside,
    /// A point lies so close to a surface that nobody can tell on which side
    Unclear,
    /// The budget is used up
    Over(Limit),
}

impl From<Limit> for Doubt {
    fn from(limit: Limit) -> Self {
        Self::Over(limit)
    }
}

/// What a question about two triangles counts for
const PAIR: usize = 32;

/// The squared distance between two triangles
pub fn triangle_gap2(p: [V3; 3], q: [V3; 3]) -> f64 {
    if pierce_point(p, q).is_some() || pierce_point(q, p).is_some() {
        return 0.0;
    }
    let mut best = f64::INFINITY;
    for i in 0..3 {
        best = best
            .min(point_triangle_gap2(p[i], q))
            .min(point_triangle_gap2(q[i], p));
        for j in 0..3 {
            best = best.min(segment_gap2([p[i], p[(i + 1) % 3]], [q[j], q[(j + 1) % 3]]));
        }
    }
    best
}

/// Where an edge of `p` passes through `q`
///
/// Where rounding makes this miss, an edge or corner is so close that the distance comes out near
/// zero anyway
fn pierce_point(p: [V3; 3], q: [V3; 3]) -> Option<V3> {
    let n = (q[1] - q[0]).cross(q[2] - q[0]);
    let h = p.map(|x| (x - q[0]).dot(n));
    (0..3).find_map(|i| {
        let j = (i + 1) % 3;
        if (h[i] > 0.0) == (h[j] > 0.0) {
            return None;
        }
        let x = p[i] + (p[j] - p[i]) * (h[i] / (h[i] - h[j]));
        let is_inside = (0..3).all(|e| n.dot((q[(e + 1) % 3] - q[e]).cross(x - q[e])) >= 0.0);
        is_inside.then_some(x)
    })
}

/// The squared distance from a point to a triangle
pub(crate) fn point_triangle_gap2(p: V3, [a, b, c]: [V3; 3]) -> f64 {
    let n = (b - a).cross(c - a);
    let nn = n.dot(n);
    if nn > 0.0 && is_above(p, [a, b, c], n) {
        let d = (p - a).dot(n);
        return d * d / nn;
    }
    point_segment_gap2(p, [a, b])
        .min(point_segment_gap2(p, [b, c]))
        .min(point_segment_gap2(p, [c, a]))
}

/// The squared distance from a point to a segment
pub(crate) fn point_segment_gap2(p: V3, s: [V3; 2]) -> f64 {
    segment_gap2([p, p], s)
}

/// The squared distance between two segments, either of which may be a point
pub(crate) fn segment_gap2([a, b]: [V3; 2], [c, d]: [V3; 2]) -> f64 {
    let (u, v, w) = (b - a, d - c, a - c);
    let (uu, vv, uv, uw, vw) = (u.dot(u), v.dot(v), u.dot(v), u.dot(w), v.dot(w));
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
pub(crate) fn closest_on_triangles(p: [V3; 3], q: [V3; 3]) -> [V3; 2] {
    if let Some(x) = pierce_point(p, q).or_else(|| pierce_point(q, p)) {
        return [x, x];
    }
    let corners = (0..3).flat_map(|i| {
        [
            [p[i], closest_on_triangle(p[i], q)],
            [closest_on_triangle(q[i], p), q[i]],
        ]
        .into_iter()
        .chain(
            (0..3)
                .map(move |j| closest_on_segments([p[i], p[(i + 1) % 3]], [q[j], q[(j + 1) % 3]])),
        )
    });
    let first = [p[0], closest_on_triangle(p[0], q)];
    corners.fold(first, |best, pair| {
        if (pair[0] - pair[1]).len() < (best[0] - best[1]).len() {
            pair
        } else {
            best
        }
    })
}

/// The square of the least distance between the triangles of two solids. Stops at the first pair
/// that is no farther apart than `enough`
///
/// Goes down both trees at once, always to the nearer halves first, so a short distance turns up
/// early and rules out nearly all others
fn least_gap2(
    first: (&Solid, &BoxTree),
    second: (&Solid, &BoxTree),
    enough: f64,
) -> Result<f64, Limit> {
    let (p, q) = (first.1, second.1);
    let mut best = f64::INFINITY;
    let gap = |i: u32, j: u32| {
        let (a, b) = (&p.nodes[i as usize], &q.nodes[j as usize]);
        a.bounds.gap2(b.bounds)
    };
    let mut work: Vec<(u32, u32, f64)> = vec![(0, 0, gap(0, 0))];
    while let Some((i, j, near)) = work.pop() {
        step(1)?;
        if near >= best {
            continue;
        }
        let (a, b) = (p.nodes[i as usize], q.nodes[j as usize]);
        let halves = match (a.kind, b.kind) {
            (TreeKind::Leaf { first: x, count: m }, TreeKind::Leaf { first: y, count: n }) => {
                for &t in &p.order[TreeKind::leaf(x, m)] {
                    let around = p.boxes[t as usize];
                    for &u in &q.order[TreeKind::leaf(y, n)] {
                        if q.boxes[u as usize].gap2(around) >= best {
                            continue;
                        }
                        step(PAIR)?;
                        let [t, u] = [t, u].map(|k| Triangle::new(k as usize));
                        best = best.min(triangle_gap2(first.0.triangle(t), second.0.triangle(u)));
                        if best <= enough {
                            return Ok(best);
                        }
                    }
                }
                continue;
            }
            (TreeKind::Branch { right }, TreeKind::Leaf { .. }) => [(i + 1, j), (right, j)],
            (TreeKind::Leaf { .. }, TreeKind::Branch { right }) => [(i, j + 1), (i, right)],
            (TreeKind::Branch { right }, TreeKind::Branch { right: far }) => {
                if a.bounds.size().len() >= b.bounds.size().len() {
                    [(i + 1, j), (right, j)]
                } else {
                    [(i, j + 1), (i, far)]
                }
            }
        };
        let [one, other] = halves.map(|(i, j)| (i, j, gap(i, j)));
        work.extend(if one.2 <= other.2 {
            [other, one]
        } else {
            [one, other]
        });
    }
    Ok(best)
}

impl Solid {
    /// The closest triangles of this solid and `other`. Of several pairs that are equally near, the
    /// one with the lowest number here
    fn closest_triangles(&self, other: &Self) -> Result<TrianglePair, Limit> {
        let tree = other.tree(0.0);
        let least = least_gap2((self, &self.tree(0.0)), (other, &tree), 0.0)?;
        // a little more than the least distance, so that rounding hides no pair that is as near
        let mut best = least * (1.0 + 1e-9) + f64::MIN_POSITIVE;
        let mut pair = TrianglePair {
            gap: least.sqrt(),
            first: Triangle::new(0),
            second: Triangle::new(0),
        };
        let mut stack: Vec<u32> = Vec::new();
        for (t, p) in self.places().enumerate() {
            let around = Bounds::of(&p);
            stack.push(0);
            while let Some(i) = stack.pop() {
                step(1)?;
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
                            step(PAIR)?;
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
        Ok(pair)
    }

    /// Whether a surface of this solid lies inside the other one. Nothing when that is not clear,
    /// as for a point on its surface
    fn has_surface_inside(&self, other: &Self) -> Result<Option<bool>, Limit> {
        let shells = self.shells();
        let mut is_known = Table::filled(shells.count, false);
        let mut is_inside = false;
        for (t, &shell) in shells.of.numbered() {
            // one point of each surface tells for all of it, as the surfaces do not meet
            if std::mem::replace(&mut is_known[shell], true) {
                continue;
            }
            step(PAIR * other.triangle_count())?;
            let times = other.winding_at(self.triangle(t)[0]);
            if (times - times.round()).abs() > 0.01 {
                return Ok(None);
            }
            is_inside |= times > 0.5;
        }
        Ok(Some(is_inside))
    }

    /// The distance between two solids that are proven apart. Their surfaces do not meet, and
    /// neither lies inside the other. Fails only when the budget is used up
    pub fn gap_to(&self, other: &Self) -> Result<Option<f64>, Limit> {
        match self.apart_from(other) {
            Ok(gap) => Ok(Some(gap)),
            Err(Doubt::Over(limit)) => Err(limit),
            Err(Doubt::Meet | Doubt::Inside | Doubt::Unclear) => Ok(None),
        }
    }

    fn apart_from(&self, other: &Self) -> Result<f64, Doubt> {
        let trees = [self, other].map(|s| s.tree(0.0));
        let least = least_gap2(
            (self, &trees[0]),
            (other, &trees[1]),
            0.99 * MEETING * MEETING,
        )?;
        let gap = least.sqrt();
        if gap <= MEETING {
            return Err(Doubt::Meet);
        }
        // the surfaces do not meet, so a shell lies wholly inside or wholly outside the other solid
        match (
            self.has_surface_inside(other)?,
            other.has_surface_inside(self)?,
        ) {
            (Some(false), Some(false)) => Ok(gap),
            (None, _) | (_, None) => Err(Doubt::Unclear),
            _ => Err(Doubt::Inside),
        }
    }

    /// Compares two solids: do they share volume, or how far apart are they. Fails only when the
    /// budget is used up
    pub fn meeting(&self, other: &Self) -> Result<Meeting, Limit> {
        match self.apart_from(other) {
            Ok(gap) => return Ok(Meeting::Apart { gap }),
            Err(Doubt::Unclear) => return Ok(Meeting::Unclear),
            Err(Doubt::Over(limit)) => return Err(limit),
            Err(Doubt::Meet | Doubt::Inside) => {}
        }
        // no intersection proves nothing, as shared parts thinner than a speck are dropped
        match self.intersect(other) {
            Ok(shared) => Ok(Meeting::Overlaps {
                volume: shared.volume(),
            }),
            Err(e) => match e.kind {
                ShapeErrorKind::OverBudget(limit) => Err(limit),
                _ => Ok(Meeting::Unclear),
            },
        }
    }

    /// The shortest distance between the surfaces of two solids, with the points where it occurs
    ///
    /// A solid inside the material of another has a distance to its surface too, so ask
    /// [`Solid::meeting`] whether two solids share volume. Fails only when the budget is used up
    pub fn closest_points(&self, other: &Self) -> Result<Closest, Limit> {
        let pair = self.closest_triangles(other)?;
        let [first, second] =
            closest_on_triangles(self.triangle(pair.first), other.triangle(pair.second));
        Ok(Closest {
            // where the distance rounds to nothing, one point serves for both
            distance: if pair.gap == 0.0 {
                0.0
            } else {
                (second - first).len()
            },
            first,
            second,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::affine::Affine;
    use crate::primitive::{RingOptions, sphere};
    use crate::tolerance::Tolerance;
    use crate::vector::v3;

    const FLOOR: [V3; 3] = [v3(0.0, 0.0, 0.0), v3(4.0, 0.0, 0.0), v3(0.0, 4.0, 0.0)];

    #[test]
    fn triangles_are_as_far_apart_as_their_nearest_places() {
        let lifted = FLOOR.map(|p| p + v3(1.0, 1.0, 3.0));
        assert!((triangle_gap2(FLOOR, lifted) - 9.0).abs() < 1e-12);
        let [a, b] = closest_on_triangles(FLOOR, lifted);
        assert!(((a - b).len() - 3.0).abs() < 1e-12);
        // side by side in one plane, only their edges face each other
        let beside = FLOOR.map(|p| p + v3(-6.0, 0.0, 0.0));
        assert!((triangle_gap2(FLOOR, beside) - 4.0).abs() < 1e-12);
    }

    #[test]
    fn a_triangle_through_another_leaves_no_gap() {
        let upright = [v3(1.0, 1.0, -1.0), v3(1.0, 1.0, 2.0), v3(9.0, 9.0, 2.0)];
        assert_eq!(triangle_gap2(FLOOR, upright), 0.0);
        assert_eq!(triangle_gap2(upright, FLOOR), 0.0);
        assert_eq!(pierce_point(upright, FLOOR), Some(v3(1.0, 1.0, 0.0)));
        // they share a line from (1, 1, 0) to the rim of the floor, and any place on it will do
        let [a, b] = closest_on_triangles(FLOOR, upright);
        assert_eq!((a, b), (v3(2.0, 2.0, 0.0), v3(2.0, 2.0, 0.0)));
    }

    /// `proofs/geometry/clearance/verus/pruned.rs` has a model of the search
    #[test]
    fn the_least_gap_of_two_bodies_is_that_of_all_pairs_of_triangles() {
        let round = |radius: f64, z: f64| {
            let options = RingOptions {
                tolerance: Tolerance::new(0.1, 30.0).unwrap(),
                ..RingOptions::default()
            };
            let ball = sphere(radius, options).unwrap();
            let turned = Affine::turn_z(z * 40.0);
            ball.moved(turned).unwrap()
        };
        let mut state = 11u64;
        let mut next = || {
            state = state * 48271 % 2_147_483_647;
            (state % 2000) as f64 / 100.0 - 10.0
        };
        let a = round(3.0, 0.1);
        for k in 0..30 {
            let far = v3(next(), next(), next());
            let b = round(0.5 + f64::from(k) / 20.0, 0.7)
                .moved(Affine::shift(far))
                .unwrap();
            let all = a
                .places()
                .flat_map(|p| b.places().map(move |q| triangle_gap2(p, q)));
            let want = all.fold(f64::INFINITY, f64::min);
            let found = least_gap2((&a, &a.tree(0.0)), (&b, &b.tree(0.0)), 0.0);
            assert_eq!(found.ok(), Some(want));
        }
    }

    #[test]
    fn points_and_segments_without_length_have_a_distance_too() {
        assert_eq!(point_triangle_gap2(v3(1.0, 1.0, 5.0), FLOOR), 25.0);
        assert_eq!(point_triangle_gap2(v3(-3.0, -4.0, 0.0), FLOOR), 25.0);
        let spot = v3(7.0, 0.0, 0.0);
        assert_eq!(segment_gap2([spot, spot], [FLOOR[0], FLOOR[1]]), 9.0);
        assert_eq!(segment_gap2([spot, spot], [spot, spot]), 0.0);
    }
}
