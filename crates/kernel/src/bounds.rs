//! Boxes along the axes

use crate::curve::MEET;
use crate::error::{ShapeError, ShapeErrorKind};
use crate::vector::{V2, V3, v2, v3};

/// A box along the axes
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    /// The corner with the lowest coordinates
    pub low: V3,
    /// The corner with the highest coordinates
    pub high: V3,
}

impl Bounds {
    /// A box around nothing, to join others to
    pub const NONE: Self = Self {
        low: v3(f64::INFINITY, f64::INFINITY, f64::INFINITY),
        high: v3(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY),
    };

    #[inline]
    pub(crate) fn point(p: V3) -> Self {
        Self { low: p, high: p }
    }

    /// The box around points, or around nothing without any
    #[inline]
    pub(crate) fn of<'a>(points: impl IntoIterator<Item = &'a V3>) -> Self {
        points.into_iter().fold(Self::NONE, |b, &p| b.with(p))
    }

    #[inline]
    pub(crate) fn with(self, p: V3) -> Self {
        Self {
            low: self.low.low(p),
            high: self.high.high(p),
        }
    }

    /// The box around both
    #[inline]
    #[must_use]
    pub fn join(self, b: Self) -> Self {
        Self {
            low: self.low.low(b.low),
            high: self.high.high(b.high),
        }
    }

    /// Whether all of `b` is inside, where it may touch the sides
    pub fn holds(self, b: Self) -> bool {
        self.low.x <= b.low.x
            && self.low.y <= b.low.y
            && self.low.z <= b.low.z
            && self.high.x >= b.high.x
            && self.high.y >= b.high.y
            && self.high.z >= b.high.z
    }

    /// The length of each side
    #[inline]
    pub fn size(self) -> V3 {
        self.high - self.low
    }

    /// The middle of the box
    #[inline]
    pub fn center(self) -> V3 {
        (self.low + self.high) * 0.5
    }

    #[inline]
    /// Its eight corners
    pub(crate) fn corners(self) -> [V3; 8] {
        let (l, h) = (self.low, self.high);
        [
            l,
            v3(h.x, l.y, l.z),
            v3(l.x, h.y, l.z),
            v3(h.x, h.y, l.z),
            v3(l.x, l.y, h.z),
            v3(h.x, l.y, h.z),
            v3(l.x, h.y, h.z),
            h,
        ]
    }

    pub(crate) fn grown(self, by: f64) -> Self {
        let d = v3(by, by, by);
        Self {
            low: self.low - d,
            high: self.high + d,
        }
    }

    /// Whether the two have no more in common than a piece of their sides
    #[inline]
    pub(crate) fn only_touches(self, b: Self) -> bool {
        self.low.x >= b.high.x
            || b.low.x >= self.high.x
            || self.low.y >= b.high.y
            || b.low.y >= self.high.y
            || self.low.z >= b.high.z
            || b.low.z >= self.high.z
    }

    /// The sides that a point lies beyond, one bit for each
    pub(crate) fn beyond(self, p: V3) -> u8 {
        let either = |x: f64, low: f64, high: f64| u8::from(x < low) | u8::from(x > high) << 1;
        either(p.x, self.low.x, self.high.x)
            | either(p.y, self.low.y, self.high.y) << 2
            | either(p.z, self.low.z, self.high.z) << 4
    }

    /// Whether the line through two points clearly misses the box, looking along one of the axes. A
    /// no leaves the question open
    pub(crate) fn is_passed_by(self, from: V3, to: V3) -> bool {
        let d = to - from;
        let c = self.center() - from;
        let half = (self.high - self.low) * 0.5;
        let (x, y, z) = (d.x.abs(), d.y.abs(), d.z.abs());
        (c.x * d.y - c.y * d.x).abs() > half.x * y + half.y * x
            || (c.y * d.z - c.z * d.y).abs() > half.y * z + half.z * y
            || (c.z * d.x - c.x * d.z).abs() > half.z * x + half.x * z
    }

    /// The square of the distance between two boxes, zero when they meet
    #[inline]
    pub(crate) fn gap2(self, b: Self) -> f64 {
        // `max` spends most of its time on a look for NaN, and searches ask this for every box
        let more_of = |a: f64, b: f64| if a > b { a } else { b };
        let gap = |low: f64, high: f64, other_low: f64, other_high: f64| {
            more_of(more_of(low - other_high, other_low - high), 0.0)
        };
        let x = gap(self.low.x, self.high.x, b.low.x, b.high.x);
        let y = gap(self.low.y, self.high.y, b.low.y, b.high.y);
        let z = gap(self.low.z, self.high.z, b.low.z, b.high.z);
        x * x + y * y + z * z
    }

    /// Whether a ray from `o` along `d` can come within `MEET` of the box, seen from above
    ///
    /// Also true for some boxes beside the start of the ray. This runs for every box of a tree, so
    /// it has no loop
    pub(crate) fn lies_ahead(self, o: V2, d: V2) -> bool {
        let (x, y) = (
            0.5 * (self.low.x + self.high.x) - o.x,
            0.5 * (self.low.y + self.high.y) - o.y,
        );
        let (wide, high) = (
            0.5 * (self.high.x - self.low.x) + MEET,
            0.5 * (self.high.y - self.low.y) + MEET,
        );
        let (across, along) = (d.x.abs(), d.y.abs());
        (d.x * y - d.y * x).abs() <= wide * along + high * across
            && d.x * x + d.y * y + wide * across + high * along >= -MEET
    }

    #[inline]
    pub(crate) fn touches(self, b: Self) -> bool {
        self.low.x <= b.high.x
            && b.low.x <= self.high.x
            && self.low.y <= b.high.y
            && b.low.y <= self.high.y
            && self.low.z <= b.high.z
            && b.low.z <= self.high.z
    }
}

/// A box along the sketch axes. It always holds at least one point
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds2 {
    low: V2,
    high: V2,
}

impl Bounds2 {
    /// The box that holds nothing but one point
    pub fn around(p: V2) -> Self {
        Self { low: p, high: p }
    }

    /// The box around several points
    pub fn of(points: &[V2]) -> Result<Self, ShapeError> {
        let [first, ..] = points else {
            return Err(ShapeErrorKind::Nothing.into());
        };
        if points.iter().any(|p| !p.is_in_reach()) {
            return Err(ShapeErrorKind::OutOfReach.into());
        }
        Ok(points.iter().fold(Self::around(*first), |b, &p| b.with(p)))
    }

    /// The corner with the lowest coordinates
    pub fn low(self) -> V2 {
        self.low
    }

    /// The corner with the highest coordinates
    pub fn high(self) -> V2 {
        self.high
    }

    /// The box that also holds `p`
    #[must_use]
    pub fn with(self, p: V2) -> Self {
        Self {
            low: v2(self.low.x.min(p.x), self.low.y.min(p.y)),
            high: v2(self.high.x.max(p.x), self.high.y.max(p.y)),
        }
    }

    /// The box around both
    #[must_use]
    pub fn join(self, b: Self) -> Self {
        self.with(b.low).with(b.high)
    }

    /// The middle of the box
    pub fn center(self) -> V2 {
        (self.low + self.high) * 0.5
    }

    /// Size along x
    pub fn width(self) -> f64 {
        self.high.x - self.low.x
    }

    /// Size along y
    pub fn height(self) -> f64 {
        self.high.y - self.low.y
    }

    /// Whether `p` lies in the box or on its edge
    pub fn holds(self, p: V2) -> bool {
        p.x >= self.low.x && p.x <= self.high.x && p.y >= self.low.y && p.y <= self.high.y
    }

    /// Whether two boxes share at least a point
    pub fn meets(self, b: Self) -> bool {
        self.comes_within(b, 0.0)
    }

    pub(crate) fn comes_within(self, b: Self, gap: f64) -> bool {
        self.low.x <= b.high.x + gap
            && b.low.x <= self.high.x + gap
            && self.low.y <= b.high.y + gap
            && b.low.y <= self.high.y + gap
    }

    /// The box in space at height 0
    pub(crate) fn flat(self) -> Bounds {
        Bounds {
            low: self.low.at_height(0.0),
            high: self.high.at_height(0.0),
        }
    }
}
