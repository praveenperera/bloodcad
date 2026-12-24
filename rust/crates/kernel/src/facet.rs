//! A triangle on its own, and what two of them have to do with each other

use crate::mesh::height_and_normal;
use crate::tolerance::SPECK;
use crate::vector::V3;

/// Crossings up to this depth stay unseen, in mm
///
/// Just above what cleaning may move, so a sound result that was cleaned is never refused
pub(crate) const DEEP: f64 = 1.1 * SPECK;

/// A triangle with its unit normal and smallest height, and how deep a crossing with it has to be
/// to count. The normal is zero when it has no area
#[derive(Clone, Copy, Debug)]
pub(crate) struct Facet {
    pub(crate) at: [V3; 3],
    pub(crate) normal: V3,
    pub(crate) height: f64,
    pub(crate) deep: f64,
}

impl Facet {
    pub(crate) fn new(at: [V3; 3], deep: f64) -> Self {
        let (height, normal) = height_and_normal(at[0], at[1], at[2]);
        Self {
            at,
            normal,
            height,
            deep,
        }
    }

    /// Height of a point over the plane of the triangle
    #[inline]
    pub(crate) fn over(&self, p: V3) -> f64 {
        (p - self.at[0]).dot(self.normal)
    }

    /// The largest height of any of the points over the plane of the triangle or under it
    pub(crate) fn most_over(&self, points: &[V3]) -> f64 {
        points
            .iter()
            .fold(0.0, |most, &p| most.max(self.over(p).abs()))
    }

    /// Whether an edge of `b` goes through the inside of this one
    pub(crate) fn is_pierced_by(&self, b: &Self) -> bool {
        self.pierced_at(b).is_some()
    }

    /// Where an edge of `b` goes through the inside of this one
    pub(crate) fn pierced_at(&self, b: &Self) -> Option<V3> {
        let deep = self.deep.max(b.deep);
        let height = b.at.map(|p| self.over(p));
        (0..3).find_map(|k| {
            let (p, q) = (height[k], height[(k + 1) % 3]);
            if !(p > deep && q < -deep || p < -deep && q > deep) {
                return None;
            }
            let from = b.at[k];
            let x = from + (b.at[(k + 1) % 3] - from) * (p / (p - q));
            self.holds(x, deep).then_some(x)
        })
    }

    /// Whether a point of the plane lies deeper than `deep` inside all three edges
    fn holds(&self, x: V3, deep: f64) -> bool {
        (0..3).all(|e| {
            let side = self.at[(e + 1) % 3] - self.at[e];
            side.cross(x - self.at[e]).dot(self.normal) > deep * side.len()
        })
    }

    /// The part of this one that lies straight over or under `b`
    pub(crate) fn part_over(&self, b: &Self) -> Vec<V3> {
        (0..3).fold(self.at.to_vec(), |p, k| {
            let from = b.at[k];
            let inward = b.normal.cross(b.at[(k + 1) % 3] - from);
            part_above(&p, |x| inward.dot(x - from))
        })
    }
}

/// The part of a flat, convex outline where a linear measure is not below zero
pub(crate) fn part_above(outline: &[V3], measure: impl Fn(V3) -> f64) -> Vec<V3> {
    let mut out = Vec::with_capacity(outline.len() + 1);
    for (i, &a) in outline.iter().enumerate() {
        let b = outline[(i + 1) % outline.len()];
        let (x, y) = (measure(a), measure(b));
        if x >= 0.0 {
            out.push(a);
        }
        if x > 0.0 && y < 0.0 || x < 0.0 && y > 0.0 {
            out.push(a + (b - a) * (x / (x - y)));
        }
    }
    out
}

/// Whether two triangles that share an edge face opposite ways and lie within `limit` of each other
pub(crate) fn are_folded(a: [V3; 3], b: [V3; 3], limit: f64) -> bool {
    let n = (a[1] - a[0]).cross(a[2] - a[0]);
    let m = (b[1] - b[0]).cross(b[2] - b[0]);
    if n.dot(m) >= 0.0 {
        return false;
    }
    // the larger triangle gives the more reliable plane
    let (up, on, other) = if n.len() >= m.len() {
        (n, a, b)
    } else {
        (m, b, a)
    };
    other
        .iter()
        .all(|&p| (p - on[0]).dot(up).abs() <= limit * up.len())
}
