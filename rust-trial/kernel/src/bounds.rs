//! `cad/bounds.blood`

use crate::math::{V3, v3};

/// A box along the axes
#[derive(Clone, Copy, Debug)]
pub struct Bounds {
    /// The corner with the lowest coordinates
    pub low: V3,
    /// The corner with the highest coordinates
    pub high: V3,
}

impl Bounds {
    /// The box around some points, of which there is at least one
    #[inline]
    pub fn of(points: &[V3]) -> Bounds {
        let mut b = Bounds { low: points[0], high: points[0] };
        for &p in points {
            b = b.with(p);
        }
        b
    }
    /// A box around nothing, to join others to
    pub fn none() -> Bounds {
        let far = f64::INFINITY;
        Bounds { low: v3(far, far, far), high: v3(-far, -far, -far) }
    }
    #[inline]
    pub(crate) fn with(self, p: V3) -> Bounds {
        Bounds { low: self.low.low(p), high: self.high.high(p) }
    }
    /// The box around both
    #[inline]
    pub fn join(self, b: Bounds) -> Bounds {
        Bounds { low: self.low.low(b.low), high: self.high.high(b.high) }
    }
    /// The length of each side
    #[inline]
    pub fn size(self) -> V3 {
        self.high.minus(self.low)
    }
    #[inline]
    pub(crate) fn grown(self, by: f64) -> Bounds {
        let d = v3(by, by, by);
        Bounds { low: self.low.minus(d), high: self.high.plus(d) }
    }
    #[inline]
    pub(crate) fn touches(&self, b: &Bounds) -> bool {
        self.low.x <= b.high.x
            && b.low.x <= self.high.x
            && self.low.y <= b.high.y
            && b.low.y <= self.high.y
            && self.low.z <= b.high.z
            && b.low.z <= self.high.z
    }
    pub(crate) fn only_touches(&self, b: &Bounds) -> bool {
        self.low.x >= b.high.x
            || b.low.x >= self.high.x
            || self.low.y >= b.high.y
            || b.low.y >= self.high.y
            || self.low.z >= b.high.z
            || b.low.z >= self.high.z
    }
    pub(crate) fn holds(&self, b: &Bounds) -> bool {
        self.low.x <= b.low.x
            && self.low.y <= b.low.y
            && self.low.z <= b.low.z
            && self.high.x >= b.high.x
            && self.high.y >= b.high.y
            && self.high.z >= b.high.z
    }
    /// The square of the distance between two boxes
    #[inline]
    pub(crate) fn gap2(&self, b: &Bounds) -> f64 {
        let x = more_of(more_of(self.low.x - b.high.x, b.low.x - self.high.x), 0.0);
        let y = more_of(more_of(self.low.y - b.high.y, b.low.y - self.high.y), 0.0);
        let z = more_of(more_of(self.low.z - b.high.z, b.low.z - self.high.z), 0.0);
        x * x + y * y + z * z
    }
    pub(crate) fn is_passed_by(&self, from: V3, to: V3) -> bool {
        let d = to.minus(from);
        let c = self.center().minus(from);
        let half = self.high.minus(self.low).times(0.5);
        let (x, y, z) = (d.x.abs(), d.y.abs(), d.z.abs());
        (c.x * d.y - c.y * d.x).abs() > half.x * y + half.y * x
            || (c.y * d.z - c.z * d.y).abs() > half.y * z + half.z * y
            || (c.z * d.x - c.x * d.z).abs() > half.z * x + half.x * z
    }
    pub(crate) fn beyond(&self, p: V3) -> u8 {
        u8::from(p.x < self.low.x)
            | u8::from(p.x > self.high.x) << 1
            | u8::from(p.y < self.low.y) << 2
            | u8::from(p.y > self.high.y) << 3
            | u8::from(p.z < self.low.z) << 4
            | u8::from(p.z > self.high.z) << 5
    }
    /// The middle of the box
    #[inline]
    pub fn center(&self) -> V3 {
        self.low.plus(self.high).times(0.5)
    }
}

#[inline]
fn more_of(a: f64, b: f64) -> f64 {
    if a > b { a } else { b }
}
