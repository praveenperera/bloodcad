//! Triangles in file order, with one number for each place

use std::fmt;
use std::sync::Arc;

use rustc_hash::FxHashMap;

use crate::point::{Bounds, Point};

/// Crossings shallower than this do not count, in mm. No printer shows a fiftieth of a micron
pub(crate) const DEEP: f64 = 2e-5;

/// A 32-bit number has 23 bits after the first, so it is rounded to its size over this
pub(crate) const STEPS: f64 = 8_388_608.0;

/// Coordinates beyond this are refused. A binary file cannot hold them, and their products would run over
pub(crate) const FARTHEST: f64 = f32::MAX as f64;

/// A triangle with its box and the numbers of its corners. Equal places have equal numbers
#[derive(Clone, Copy, Debug)]
pub(crate) struct Triangle {
    pub at: [Point; 3],
    pub ids: [u32; 3],
    pub bounds: Bounds,
}

impl Triangle {
    pub(crate) fn new(at: [Point; 3], ids: [u32; 3]) -> Self {
        Self {
            at,
            ids,
            bounds: Bounds::around(&at),
        }
    }

    /// The two sides that begin at the first corner
    pub(crate) fn sides(&self) -> (Point, Point) {
        (self.at[1] - self.at[0], self.at[2] - self.at[0])
    }

    /// A vector across the triangle, out of the material and as long as twice its area
    pub(crate) fn cross(&self) -> Point {
        let (u, v) = self.sides();
        u.cross(v)
    }

    /// The way out of the material. Not a number for a flat triangle
    pub(crate) fn normal(&self) -> Point {
        self.cross().unit()
    }

    /// The way out of the material, or nothing when the triangle is flat
    pub(crate) fn unit_normal(&self) -> Option<Point> {
        let n = self.cross();
        let long = n.len();
        (long > 0.0).then(|| n * (1.0 / long))
    }

    pub(crate) fn longest(&self) -> f64 {
        let (u, v) = self.sides();
        u.len().max(v.len()).max((v - u).len())
    }

    /// The smallest height
    pub(crate) fn height(&self) -> f64 {
        self.cross().len() / self.longest()
    }

    /// The largest box coordinate, which decides how much rounding can move a corner
    pub(crate) fn grain(&self, other: &Self) -> f64 {
        self.bounds.join(other.bounds).grain()
    }

    /// How many corners two triangles have in common
    pub(crate) fn shared_corners(&self, other: &Self) -> usize {
        self.ids
            .iter()
            .map(|i| other.ids.iter().filter(|&j| i == j).count())
            .sum()
    }

    /// The nearest place of the triangle by the regions around it, after "Real-Time Collision Detection" 5.1.5
    pub(crate) fn nearest(&self, p: Point) -> Point {
        let (ab, ac) = self.sides();
        let ap = p - self.at[0];
        let (d1, d2) = (ab.dot(ap), ac.dot(ap));
        if d1 <= 0.0 && d2 <= 0.0 {
            return self.at[0];
        }
        let bp = p - self.at[1];
        let (d3, d4) = (ab.dot(bp), ac.dot(bp));
        if d3 >= 0.0 && d4 <= d3 {
            return self.at[1];
        }
        let vc = d1 * d4 - d3 * d2;
        if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
            return self.at[0].along(ab, d1 / (d1 - d3));
        }
        let cp = p - self.at[2];
        let (d5, d6) = (ab.dot(cp), ac.dot(cp));
        if d6 >= 0.0 && d5 <= d6 {
            return self.at[2];
        }
        let vb = d5 * d2 - d1 * d6;
        if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
            return self.at[0].along(ac, d2 / (d2 - d6));
        }
        let va = d3 * d6 - d5 * d4;
        if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
            return self.at[1].along(ac - ab, (d4 - d3) / (d4 - d3 + d5 - d6));
        }
        let s = 1.0 / (va + vb + vc);
        self.at[0].along(ab, vb * s).along(ac, vc * s)
    }

    /// The squared distance of a place
    ///
    /// The steps are those of `nearest`, but every difference is taken from the place, which keeps a small distance far
    /// from the origin accurate
    pub(crate) fn distance2(&self, p: Point) -> f64 {
        let (ab, ac) = self.sides();
        let ap = p - self.at[0];
        let (d1, d2) = (ab.dot(ap), ac.dot(ap));
        if d1 <= 0.0 && d2 <= 0.0 {
            return ap.dot(ap);
        }
        let bp = p - self.at[1];
        let (d3, d4) = (ab.dot(bp), ac.dot(bp));
        if d3 >= 0.0 && d4 <= d3 {
            return bp.dot(bp);
        }
        let vc = d1 * d4 - d3 * d2;
        if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
            let e = ap.along(ab, -d1 / (d1 - d3));
            return e.dot(e);
        }
        let cp = p - self.at[2];
        let (d5, d6) = (ab.dot(cp), ac.dot(cp));
        if d6 >= 0.0 && d5 <= d6 {
            return cp.dot(cp);
        }
        let vb = d5 * d2 - d1 * d6;
        if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
            let e = ap.along(ac, -d2 / (d2 - d6));
            return e.dot(e);
        }
        let va = d3 * d6 - d5 * d4;
        if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
            let e = bp.along(ac - ab, -(d4 - d3) / (d4 - d3 + d5 - d6));
            return e.dot(e);
        }
        let s = 1.0 / (va + vb + vc);
        let e = ap.along(ab, -vb * s).along(ac, -vc * s);
        e.dot(e)
    }

    /// Where an edge of one triangle goes through the inside of the other
    pub(crate) fn crossing_with(&self, other: &Self, deep: f64) -> Option<Point> {
        self.pierced_at(other, deep)
            .or_else(|| other.pierced_at(self, deep))
    }

    /// Where an edge of `other` goes through the inside of this one
    pub(crate) fn pierced_at(&self, other: &Self, deep: f64) -> Option<Point> {
        let n = self.cross();
        let size = n.len();
        if size == 0.0 {
            return None;
        }
        (0..3).find_map(|k| {
            let (p, q) = (other.at[k], other.at[(k + 1) % 3]);
            let dp = (p - self.at[0]).dot(n) / size;
            let dq = (q - self.at[0]).dot(n) / size;
            if !(dp > deep && dq < -deep || dp < -deep && dq > deep) {
                return None;
            }
            let x = p.along(q - p, dp / (dp - dq));
            let is_inside = (0..3).all(|e| {
                let d = self.at[(e + 1) % 3] - self.at[e];
                // written so that a side without length does not rule the place out, as nothing can be told from it
                let far = d.cross(x - self.at[e]).dot(n) / (size * d.len());
                far > deep || far.is_nan()
            });
            is_inside.then_some(x)
        })
    }

    /// Whether all of `other` lies on one side of the plane of this one, by `deep` times the length of `up`
    pub(crate) fn is_beside(&self, other: &Self, up: Point, deep: f64) -> bool {
        let far = other.at.map(|p| (p - self.at[0]).dot(up));
        far.iter().all(|&x| x > deep) || far.iter().all(|&x| x < -deep)
    }
}

/// A surface of at least one triangle, in file order
#[derive(Clone)]
pub struct Mesh {
    triangles: Arc<[Triangle]>,
    corners: usize,
}

impl fmt::Debug for Mesh {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let b = self.bounds();
        write!(
            f,
            "Mesh({} triangles from ({}) to ({}))",
            self.triangles.len(),
            crate::text::spot_fixed(b.low, 4),
            crate::text::spot_fixed(b.high, 4)
        )
    }
}

impl Mesh {
    /// Numbers equal places, in the order in which they come. Nothing when there is no triangle
    pub(crate) fn new(corners: &[[Point; 3]]) -> Option<Self> {
        if corners.is_empty() {
            return None;
        }
        let mut seen: FxHashMap<[u64; 3], u32> = FxHashMap::default();
        seen.reserve(corners.len() / 2 + 2);
        let triangles: Vec<Triangle> = corners
            .iter()
            .map(|&at| {
                let ids = at.map(|p| {
                    let next = seen.len() as u32;
                    *seen.entry(p.key()).or_insert(next)
                });
                Triangle::new(at, ids)
            })
            .collect();
        Some(Self {
            triangles: triangles.into(),
            corners: seen.len(),
        })
    }

    pub(crate) fn triangles(&self) -> &[Triangle] {
        &self.triangles
    }

    pub(crate) fn shared(&self) -> Arc<[Triangle]> {
        Arc::clone(&self.triangles)
    }

    /// How many triangles it has, which is never 0
    pub fn count(&self) -> usize {
        self.triangles.len()
    }

    /// How many different places its corners have
    pub(crate) fn corners(&self) -> usize {
        self.corners
    }

    /// The corners of each triangle, in file order
    pub fn faces(&self) -> impl ExactSizeIterator<Item = [Point; 3]> + '_ {
        self.triangles.iter().map(|t| t.at)
    }

    /// The same triangles with every corner somewhere else. Corners that were at one place stay together
    pub(crate) fn moved(&self, to: impl Fn(Point) -> Point) -> Self {
        let triangles: Vec<Triangle> = self
            .triangles
            .iter()
            .map(|t| Triangle::new(t.at.map(&to), t.ids))
            .collect();
        Self {
            triangles: triangles.into(),
            corners: self.corners,
        }
    }

    /// The same surface somewhere else
    pub fn shifted(&self, by: Point) -> Self {
        self.moved(|p| p + by)
    }

    /// The box around it
    pub fn bounds(&self) -> Bounds {
        self.triangles
            .iter()
            .fold(Bounds::NOTHING, |all, t| all.join(t.bounds))
    }

    /// The area of all triangles, in mm2
    pub fn area(&self) -> f64 {
        self.triangles.iter().map(|t| t.cross().len() / 2.0).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_to_the_inside_an_edge_and_a_corner_of_a_triangle() {
        let p = Point::new;
        let t = Triangle::new(
            [p(0.0, 0.0, 0.0), p(4.0, 0.0, 0.0), p(0.0, 4.0, 0.0)],
            [0, 1, 2],
        );
        let cases = [
            (p(1.0, 1.0, 3.0), 9.0),
            (p(2.0, -2.0, 0.0), 4.0),
            (p(-3.0, -4.0, 0.0), 25.0),
            (p(4.0, 4.0, 1.0), 9.0),
        ];
        for (at, want) in cases {
            assert!((t.distance2(at) - want).abs() < 1e-12, "{at:?}");
        }
    }
}
