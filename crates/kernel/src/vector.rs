//! Points and directions as plain numbers. The operation that takes one into a shape checks it

use std::ops::{Add, Mul, Neg, Sub};

use crate::tolerance::REACH;
use crate::trig::hypot;

/// A point or direction in a sketch plane, in millimeters
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V2 {
    /// Along the first axis
    pub x: f64,
    /// Along the second axis
    pub y: f64,
}

/// A point or direction in space, in millimeters
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V3 {
    /// Along the first axis
    pub x: f64,
    /// Along the second axis
    pub y: f64,
    /// Along the third axis, which is up
    pub z: f64,
}

/// The point where the axes meet
pub const ORIGIN: V3 = v3(0.0, 0.0, 0.0);

/// Short for `V2 { x, y }`
#[inline]
pub const fn v2(x: f64, y: f64) -> V2 {
    V2 { x, y }
}

/// Short for `V3 { x, y, z }`
#[inline]
pub const fn v3(x: f64, y: f64, z: f64) -> V3 {
    V3 { x, y, z }
}

impl Add for V2 {
    type Output = Self;
    #[inline]
    fn add(self, b: Self) -> Self {
        v2(self.x + b.x, self.y + b.y)
    }
}

impl Sub for V2 {
    type Output = Self;
    #[inline]
    fn sub(self, b: Self) -> Self {
        v2(self.x - b.x, self.y - b.y)
    }
}

impl Mul<f64> for V2 {
    type Output = Self;
    #[inline]
    fn mul(self, k: f64) -> Self {
        v2(self.x * k, self.y * k)
    }
}

impl V2 {
    /// The product of both lengths and the cosine between them
    #[inline]
    pub fn dot(self, b: Self) -> f64 {
        self.x * b.x + self.y * b.y
    }

    /// The product of both lengths and the sine of the turn from `self` to `b`
    #[inline]
    pub fn cross(self, b: Self) -> f64 {
        self.x * b.y - self.y * b.x
    }

    /// The distance from the origin
    #[inline]
    pub fn len(self) -> f64 {
        hypot(self.x, self.y)
    }

    /// How far apart two points are
    #[inline]
    pub fn distance_to(self, b: Self) -> f64 {
        (self - b).len()
    }

    /// The vector turned a quarter turn counterclockwise
    #[inline]
    pub fn left(self) -> Self {
        v2(-self.y, self.x)
    }

    /// Whether both parts are numbers within [`REACH`]
    pub fn is_in_reach(self) -> bool {
        self.x.abs() <= REACH && self.y.abs() <= REACH
    }

    /// Whether both parts are finite, regardless of modeling limits
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }

    /// The point at height `z` above the sketch plane
    #[inline]
    pub(crate) fn at_height(self, z: f64) -> V3 {
        v3(self.x, self.y, z)
    }
}

impl Add for V3 {
    type Output = Self;
    #[inline]
    fn add(self, b: Self) -> Self {
        v3(self.x + b.x, self.y + b.y, self.z + b.z)
    }
}

impl Sub for V3 {
    type Output = Self;
    #[inline]
    fn sub(self, b: Self) -> Self {
        v3(self.x - b.x, self.y - b.y, self.z - b.z)
    }
}

impl Mul<f64> for V3 {
    type Output = Self;
    #[inline]
    fn mul(self, k: f64) -> Self {
        v3(self.x * k, self.y * k, self.z * k)
    }
}

impl Neg for V3 {
    type Output = Self;
    #[inline]
    fn neg(self) -> Self {
        v3(-self.x, -self.y, -self.z)
    }
}

impl V3 {
    /// The product of both lengths and the cosine between them
    #[inline]
    pub fn dot(self, b: Self) -> f64 {
        self.x * b.x + self.y * b.y + self.z * b.z
    }

    /// A vector at a right angle to both, by the right-hand rule
    #[inline]
    pub fn cross(self, b: Self) -> Self {
        v3(
            self.y * b.z - self.z * b.y,
            self.z * b.x - self.x * b.z,
            self.x * b.y - self.y * b.x,
        )
    }

    /// The distance from the origin
    #[inline]
    pub fn len(self) -> f64 {
        self.dot(self).sqrt()
    }

    /// How far apart two points are
    #[inline]
    pub fn distance_to(self, b: Self) -> f64 {
        (self - b).len()
    }

    /// Whether all parts are numbers within [`REACH`]
    pub fn is_in_reach(self) -> bool {
        self.x.abs() <= REACH && self.y.abs() <= REACH && self.z.abs() <= REACH
    }

    /// Whether all parts are finite, regardless of modeling limits
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }

    /// The vector with length one, or zero for a zero vector. [`Direction`](crate::Direction)
    /// refuses zero instead
    #[inline]
    pub fn unit(self) -> Self {
        let n = self.len();
        if n > 0.0 { self * (1.0 / n) } else { ORIGIN }
    }

    /// The smaller of each part
    #[inline]
    pub fn low(self, b: Self) -> Self {
        v3(self.x.min(b.x), self.y.min(b.y), self.z.min(b.z))
    }

    /// The larger of each part
    #[inline]
    pub fn high(self, b: Self) -> Self {
        v3(self.x.max(b.x), self.y.max(b.y), self.z.max(b.z))
    }

    /// The point in a plane with this normal, without the axis closest to the normal
    ///
    /// Outlines keep the direction in which they turn as seen from the tip of the normal
    #[inline]
    pub(crate) fn without_axis_of(self, normal: Self) -> V2 {
        let (x, y, z) = (normal.x.abs(), normal.y.abs(), normal.z.abs());
        let (is_forward, a, b) = if z >= x && z >= y {
            (normal.z >= 0.0, self.x, self.y)
        } else if x >= y {
            (normal.x >= 0.0, self.y, self.z)
        } else {
            (normal.y >= 0.0, self.z, self.x)
        };
        if is_forward { v2(a, b) } else { v2(b, a) }
    }

    /// The bits of all parts, for places that count as one only when they are exactly equal
    ///
    /// Adding zero turns -0 into 0, so equal places get equal bits
    #[inline]
    pub(crate) fn key(self) -> [u64; 3] {
        [
            (self.x + 0.0).to_bits(),
            (self.y + 0.0).to_bits(),
            (self.z + 0.0).to_bits(),
        ]
    }
}
