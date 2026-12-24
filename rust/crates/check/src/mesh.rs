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

/// Whether shares of the corners, which are not scaled yet, are those of a place inside a triangle
fn is_inside(va: f64, vb: f64, vc: f64) -> bool {
    va >= 0.0 && vb >= 0.0 && vc >= 0.0 && va + vb + vc > f64::MIN_POSITIVE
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
        if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 && d1 > d3 {
            return self.at[0].along(ab, d1 / (d1 - d3));
        }
        let cp = p - self.at[2];
        let (d5, d6) = (ab.dot(cp), ac.dot(cp));
        if d6 >= 0.0 && d5 <= d6 {
            return self.at[2];
        }
        let vb = d5 * d2 - d1 * d6;
        if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 && d2 > d6 {
            return self.at[0].along(ac, d2 / (d2 - d6));
        }
        let va = d3 * d6 - d5 * d4;
        if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
            return self.at[1].along(ac - ab, (d4 - d3) / (d4 - d3 + d5 - d6));
        }
        if !is_inside(va, vb, vc) {
            let (from, side, share) = self.nearest_side(p);
            return from.along(side, share);
        }
        let s = 1.0 / (va + vb + vc);
        self.at[0].along(ab, vb * s).along(ac, vc * s)
    }

    /// The side that is nearest to a place, as its start, its way and the share of it
    ///
    /// Asked where rounding leaves no region for the place, as in a triangle without area
    fn nearest_side(&self, p: Point) -> (Point, Point, f64) {
        let side = |k: usize| {
            let (from, way) = (self.at[k], self.at[(k + 1) % 3] - self.at[k]);
            let long = way.dot(way);
            let share = if long > 0.0 {
                (way.dot(p - from) / long).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let e = (p - from).along(way, -share);
            (e.dot(e), (from, way, share))
        };
        let nearer = |a: (f64, _), b: (f64, _)| if b.0 < a.0 { b } else { a };
        nearer(nearer(side(0), side(1)), side(2)).1
    }

    /// The squared distance of a place
    #[inline]
    pub(crate) fn distance2(&self, p: Point) -> f64 {
        let e = self.way_to(p);
        e.dot(e)
    }

    /// The way to a place from the closest one of the triangle
    ///
    /// The steps are those of `nearest`, but every difference is taken from the place, which keeps a small distance far
    /// from the origin accurate
    pub(crate) fn way_to(&self, p: Point) -> Point {
        let (ab, ac) = self.sides();
        let ap = p - self.at[0];
        let (d1, d2) = (ab.dot(ap), ac.dot(ap));
        if d1 <= 0.0 && d2 <= 0.0 {
            return ap;
        }
        let bp = p - self.at[1];
        let (d3, d4) = (ab.dot(bp), ac.dot(bp));
        if d3 >= 0.0 && d4 <= d3 {
            return bp;
        }
        let vc = d1 * d4 - d3 * d2;
        if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 && d1 > d3 {
            let e = ap.along(ab, -d1 / (d1 - d3));
            return e;
        }
        let cp = p - self.at[2];
        let (d5, d6) = (ab.dot(cp), ac.dot(cp));
        if d6 >= 0.0 && d5 <= d6 {
            return cp;
        }
        let vb = d5 * d2 - d1 * d6;
        if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 && d2 > d6 {
            let e = ap.along(ac, -d2 / (d2 - d6));
            return e;
        }
        let va = d3 * d6 - d5 * d4;
        if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
            let e = bp.along(ac - ab, -(d4 - d3) / (d4 - d3 + d5 - d6));
            return e;
        }
        if !is_inside(va, vb, vc) {
            let (from, side, share) = self.nearest_side(p);
            let e = (p - from).along(side, -share);
            return e;
        }
        let s = 1.0 / (va + vb + vc);
        let e = ap.along(ab, -vb * s).along(ac, -vc * s);
        e
    }

    /// Where an edge of one triangle goes through the inside of the other, by more than `deep`
    ///
    /// Rounding may have moved corners of both towards each other by `moved` together, and a crossing that this can explain
    /// does not count. With zero the triangles are taken as they stand
    pub(crate) fn crossing_with(&self, other: &Self, deep: f64, moved: f64) -> Option<Point> {
        self.pierced_at(other, deep, moved)
            .or_else(|| other.pierced_at(self, deep, moved))
    }

    /// Where an edge of `other` goes through the inside of this one
    fn pierced_at(&self, other: &Self, deep: f64, moved: f64) -> Option<Point> {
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
            (is_inside && self.is_surely_pierced([p, q], moved)).then_some(x)
        })
    }

    /// Whether an edge that goes through the triangle still does so with each corner back where it was before rounding
    ///
    /// `deep` alone does not tell. A triangle 0.003 mm high tilts so much when a corner moves by 0.00002 mm that its plane
    /// is off by 0.02 mm two millimeters away, and then an edge that lies flat on it has its ends on both sides.
    /// While corners move, an edge can only come out of a triangle over its border, or with one of its own ends. No place of
    /// either moves farther than the corners do. So the crossing is sure when both ways out are farther than that, whatever
    /// the shape of the triangle is and however flat the edge runs
    fn is_surely_pierced(&self, edge: [Point; 2], moved: f64) -> bool {
        // written so that a side without length does not make it unsure, as nothing can be told from it
        let is_far = |square: f64| square >= moved * moved || square.is_nan();
        edge.iter().all(|&p| is_far(self.distance2(p)))
            && (0..3).all(|k| {
                let (on, off) = edges_apart(edge, [self.at[k], self.at[(k + 1) % 3]]);
                is_far((on - off).dot(on - off))
            })
    }

    /// Whether all of `other` lies on one side of the plane of this one, by `deep` times the length of `up`
    pub(crate) fn is_beside(&self, other: &Self, up: Point, deep: f64) -> bool {
        let far = other.at.map(|p| (p - self.at[0]).dot(up));
        far.iter().all(|&x| x > deep) || far.iter().all(|&x| x < -deep)
    }
}

/// The closest places of two edges
pub(crate) fn edges_apart([a, b]: [Point; 2], [c, d]: [Point; 2]) -> (Point, Point) {
    let (u, v, r) = (b - a, d - c, a - c);
    let (uu, vv, uv, ur, vr) = (u.dot(u), v.dot(v), u.dot(v), u.dot(r), v.dot(r));
    let spread = uu * vv - uv * uv;
    let p = if spread > 1e-12 * uu * vv {
        ((uv * vr - ur * vv) / spread).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let q = (uv * p + vr) / vv;
    let (p, q) = if q < 0.0 {
        ((-ur / uu).clamp(0.0, 1.0), 0.0)
    } else if q > 1.0 {
        (((uv - ur) / uu).clamp(0.0, 1.0), 1.0)
    } else {
        (p, q)
    };
    (a.along(u, p), c.along(v, q))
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
#[expect(clippy::disallowed_methods, reason = "a test needs no last bit")]
mod tests {
    use super::*;
    use crate::test_support::{Dice, in_file};

    #[test]
    fn rounding_makes_no_crossing_and_hides_none_that_is_deeper() {
        let mut dice = Dice(7);
        let (mut made_up, mut crossing, mut thin_crossing) = (0, 0, 0);
        for _ in 0..40_000 {
            // a triangle far from the origin, most of them very thin, and one that lies almost flat on it
            let turn = [0, 1, 2].map(|_| dice.between(-1.0, 1.0));
            let u = Point::new(turn[0], turn[1], turn[2]).unit();
            let v = u.cross(Point::new(turn[1], turn[2], -turn[0])).unit();
            let up = u.cross(v);
            let at = Point::new(
                dice.between(-500.0, 500.0),
                dice.between(-500.0, 500.0),
                dice.between(0.0, 50.0),
            );
            let height = 10.0_f64.powf(dice.between(-3.0, 1.0));
            let place = |x: f64, y: f64, z: f64| at.along(u, x).along(v, y).along(up, z);
            let own = [
                place(0.0, 0.0, 0.0),
                place(dice.between(2.0, 9.0), 0.0, 0.0),
                place(dice.between(0.0, 9.0), height, 0.0),
            ];
            let steep = 10.0_f64.powf(dice.between(-6.0, 0.0));
            let other = [0, 1, 2].map(|_| {
                let (x, y) = (dice.between(-3.0, 12.0), dice.between(-4.0, 4.0));
                place(x, y, steep * dice.between(-1.0, 1.0))
            });
            let pair = |to: &dyn Fn(Point) -> Point| {
                [own, other].map(|t| Triangle::new(t.map(to), [0; 3]))
            };
            let ([a, b], [c, d]) = (pair(&|p| p), pair(&in_file));
            let moved = 2.0 * c.bounds.join(d.bounds).rounding();
            let (before, after) = (
                a.crossing_with(&b, 0.0, 0.0),
                c.crossing_with(&d, 0.0, moved),
            );
            if before.is_none() {
                assert_eq!(after, None, "{own:?} {other:?}");
                made_up += u32::from(c.crossing_with(&d, 0.0, 0.0).is_some());
            } else if a.crossing_with(&b, 0.0, 2.0 * moved).is_some() {
                assert!(after.is_some(), "{own:?} {other:?}");
                crossing += 1;
                thin_crossing += u32::from(height < 0.01);
            }
        }
        // rounding did make some, and enough of the true ones were there to be missed
        assert!(
            made_up > 100 && crossing > 1000 && thin_crossing > 100,
            "{made_up}, {crossing} and {thin_crossing}"
        );
    }

    /// Two corners at one place, all three, or three in a line, in each order
    #[test]
    fn a_triangle_without_area_is_as_near_as_its_sides() {
        let p = Point::new;
        let (a, b) = (p(1.0, 2.0, 3.0), p(4.0, 6.0, 3.0));
        let on = |share: f64| a.along(b - a, share);
        let flat = [[a, a, b], [a, b, a], [b, a, a], [a, a, a]];
        let in_line = [[0.0, 0.3, 1.0], [0.3, 1.0, 0.0], [1.0, 0.0, 0.3]].map(|all| all.map(on));
        for (corners, end) in flat
            .into_iter()
            .chain(in_line)
            .zip([1.0, 1.0, 1.0, 0.0, 1.0, 1.0, 1.0])
        {
            let t = Triangle::new(corners, [0, 1, 2]);
            for share in [-0.4, 0.0, 0.1, 0.3, 0.7, 1.0, 1.6] {
                // 0.5 mm beside the line, square to it
                let q = on(share) + p(0.4, -0.3, 0.0);
                let want = on(share.clamp(0.0, end));
                let far = (q - want).len();
                let (got, told) = (t.nearest(q), t.distance2(q).sqrt());
                assert!((got - want).len() < 1e-9, "{corners:?} {share}: {got:?}");
                assert!((told - far).abs() < 1e-9, "{corners:?} {share}: {told}");
            }
        }
    }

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
