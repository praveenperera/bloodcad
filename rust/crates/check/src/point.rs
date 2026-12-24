//! Places and boxes, in mm

use std::ops::{Add, Mul, Neg, Sub};

use serde::Serialize;

/// A place, or a way from one place to another, in mm
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Point {
    /// Along the first axis
    pub x: f64,
    /// Along the second axis
    pub y: f64,
    /// Along the third axis, which is up
    pub z: f64,
}

impl Point {
    /// Where the axes meet
    pub const ORIGIN: Self = Self::new(0.0, 0.0, 0.0);
    /// The same step along all three axes
    pub(crate) const ALL_WAYS: Self = Self::new(1.0, 1.0, 1.0);

    /// A place from its three numbers
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    pub(crate) fn along(self, way: Self, share: f64) -> Self {
        Self::new(
            self.x + way.x * share,
            self.y + way.y * share,
            self.z + way.z * share,
        )
    }

    pub(crate) fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    pub(crate) fn cross(self, other: Self) -> Self {
        Self::new(
            self.y * other.z - self.z * other.y,
            self.z * other.x - self.x * other.z,
            self.x * other.y - self.y * other.x,
        )
    }

    pub(crate) fn len(self) -> f64 {
        self.dot(self).sqrt()
    }

    /// The same way with a length of 1. The caller knows that it has a length
    pub(crate) fn unit(self) -> Self {
        self * (1.0 / self.len())
    }

    pub(crate) fn part(self, axis: usize) -> f64 {
        [self.x, self.y, self.z][axis]
    }

    pub(crate) fn lowest(self, other: Self) -> Self {
        Self::new(
            self.x.min(other.x),
            self.y.min(other.y),
            self.z.min(other.z),
        )
    }

    pub(crate) fn highest(self, other: Self) -> Self {
        Self::new(
            self.x.max(other.x),
            self.y.max(other.y),
            self.z.max(other.z),
        )
    }

    /// The largest of the three numbers without their signs
    pub(crate) fn reach(self) -> f64 {
        self.x.abs().max(self.y.abs()).max(self.z.abs())
    }

    /// Whether all three are numbers that a file of 32-bit numbers can hold
    pub(crate) fn is_near(self) -> bool {
        [self.x, self.y, self.z]
            .iter()
            .all(|c| c.abs() <= crate::mesh::FARTHEST)
    }

    /// Equal places have equal keys. Adding zero turns -0 into 0, as both are the same place
    pub(crate) fn key(self) -> [u64; 3] {
        [
            (self.x + 0.0).to_bits(),
            (self.y + 0.0).to_bits(),
            (self.z + 0.0).to_bits(),
        ]
    }
}

/// The direction of an axis by its number
pub(crate) fn axis(number: usize) -> Point {
    Point::new(
        if number == 0 { 1.0 } else { 0.0 },
        if number == 1 { 1.0 } else { 0.0 },
        if number == 2 { 1.0 } else { 0.0 },
    )
}

impl Sub for Point {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y, self.z - other.z)
    }
}

impl Add for Point {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y, self.z + other.z)
    }
}

impl Mul<f64> for Point {
    type Output = Self;
    fn mul(self, by: f64) -> Self {
        Self::new(self.x * by, self.y * by, self.z * by)
    }
}

impl Neg for Point {
    type Output = Self;
    fn neg(self) -> Self {
        self * -1.0
    }
}

/// A box between its lowest and its highest corner
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Bounds {
    /// The lowest corner
    pub low: Point,
    /// The highest corner
    pub high: Point,
}

impl Bounds {
    /// The box that holds nothing, which any other one can be joined with
    pub(crate) const NOTHING: Self = Self {
        low: Point::new(f64::INFINITY, f64::INFINITY, f64::INFINITY),
        high: Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY),
    };

    pub(crate) fn around(points: &[Point]) -> Self {
        points.iter().fold(Self::NOTHING, |all, &p| all.with(p))
    }

    pub(crate) fn with(self, p: Point) -> Self {
        Self {
            low: self.low.lowest(p),
            high: self.high.highest(p),
        }
    }

    pub(crate) fn join(self, other: Self) -> Self {
        Self {
            low: self.low.lowest(other.low),
            high: self.high.highest(other.high),
        }
    }

    /// The width along each axis
    pub fn size(self) -> Point {
        self.high - self.low
    }

    pub(crate) fn middle(self) -> Point {
        self.low.along(self.high - self.low, 0.5)
    }

    pub(crate) fn meets(self, other: Self) -> bool {
        self.low.x <= other.high.x
            && other.low.x <= self.high.x
            && self.low.y <= other.high.y
            && other.low.y <= self.high.y
            && self.low.z <= other.high.z
            && other.low.z <= self.high.z
    }

    pub(crate) fn holds(self, p: Point) -> bool {
        self.meets(Self { low: p, high: p })
    }

    pub(crate) fn grown(self, by: f64) -> Self {
        Self {
            low: self.low.along(Point::ALL_WAYS, -by),
            high: self.high.along(Point::ALL_WAYS, by),
        }
    }

    /// The squared distance of a place from the box
    pub(crate) fn distance2(self, p: Point) -> f64 {
        let x = beyond(p.x, self.low.x, self.high.x);
        let y = beyond(p.y, self.low.y, self.high.y);
        let z = beyond(p.z, self.low.z, self.high.z);
        x * x + y * y + z * z
    }

    /// How far rounding to 32 bits can move two places of the box against each other, or `DEEP` if that is more
    pub(crate) fn grain(self) -> f64 {
        crate::mesh::DEEP.max(self.low.reach().max(self.high.reach()) / crate::mesh::STEPS)
    }
}

fn beyond(x: f64, low: f64, high: f64) -> f64 {
    (low - x).max(x - high).max(0.0)
}
