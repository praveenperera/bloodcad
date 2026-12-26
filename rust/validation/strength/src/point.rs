//! Places, ways and turns

use std::f64::consts::PI;
use std::ops::{Add, Mul, Neg, Sub};

/// A place or a way, in mm
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    /// Along x
    pub x: f64,
    /// Along y
    pub y: f64,
    /// Along z
    pub z: f64,
}

/// A place or a way from its three numbers
pub const fn point(x: f64, y: f64, z: f64) -> Point {
    Point { x, y, z }
}

impl Add for Point {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        point(self.x + other.x, self.y + other.y, self.z + other.z)
    }
}
impl Sub for Point {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        point(self.x - other.x, self.y - other.y, self.z - other.z)
    }
}
impl Mul<f64> for Point {
    type Output = Self;
    fn mul(self, k: f64) -> Self {
        point(self.x * k, self.y * k, self.z * k)
    }
}
impl Neg for Point {
    type Output = Self;
    fn neg(self) -> Self {
        self * -1.0
    }
}

impl Point {
    /// The three axes, by number
    pub const AXES: [Self; 3] = [
        point(1.0, 0.0, 0.0),
        point(0.0, 1.0, 0.0),
        point(0.0, 0.0, 1.0),
    ];

    /// The sum of the products
    pub fn dot(self, b: Self) -> f64 {
        self.x * b.x + self.y * b.y + self.z * b.z
    }
    /// The way square to both, as long as the area between them
    pub fn cross(self, b: Self) -> Self {
        point(
            self.y * b.z - self.z * b.y,
            self.z * b.x - self.x * b.z,
            self.x * b.y - self.y * b.x,
        )
    }
    /// The length
    pub fn len(self) -> f64 {
        self.dot(self).sqrt()
    }
    /// The same way with length one. Who asks has made sure that it has a length
    pub fn unit(self) -> Self {
        self * (1.0 / self.len())
    }
    /// Some way square to this one, with length one
    pub fn square_to(self) -> Self {
        let other = if self.x.abs() < 0.6 * self.len() {
            Self::AXES[0]
        } else {
            Self::AXES[1]
        };
        self.cross(other).unit()
    }
    /// The numbers as a list
    pub fn array(self) -> [f64; 3] {
        [self.x, self.y, self.z]
    }
    /// The smaller of each number
    pub fn least(self, b: Self) -> Self {
        point(self.x.min(b.x), self.y.min(b.y), self.z.min(b.z))
    }
    /// The larger of each number
    pub fn most(self, b: Self) -> Self {
        point(self.x.max(b.x), self.y.max(b.y), self.z.max(b.z))
    }
    /// The distance to the nearest place between two others
    pub fn to_segment(self, from: Self, to: Self) -> f64 {
        let way = to - from;
        let share = ((self - from).dot(way) / way.dot(way)).clamp(0.0, 1.0);
        (self - (from + way * share)).len()
    }
    /// The distance to a triangle
    pub fn to_triangle(self, [a, b, c]: [Self; 3]) -> f64 {
        let (u, v, w) = (b - a, c - a, self - a);
        let n = u.cross(v);
        let size = n.dot(n);
        if size > 0.0 {
            let (x, y) = (w.cross(v).dot(n) / size, u.cross(w).dot(n) / size);
            if x >= 0.0 && y >= 0.0 && x + y <= 1.0 {
                return w.dot(n).abs() / size.sqrt();
            }
        }
        self.to_segment(a, b)
            .min(self.to_segment(b, c))
            .min(self.to_segment(c, a))
    }
}

/// The lowest and the highest corner of a box around places. Of no places it is an empty box
pub fn bounds(places: impl IntoIterator<Item = Point>) -> (Point, Point) {
    let none = point(f64::INFINITY, f64::INFINITY, f64::INFINITY);
    places
        .into_iter()
        .fold((none, -none), |(low, high), a| (low.least(a), high.most(a)))
}

/// A turn around an axis through the origin, in degrees
#[derive(Clone, Copy, Debug)]
pub struct Turn {
    /// The axis, of any length
    pub axis: Point,
    /// How far
    pub degrees: f64,
}

impl Turn {
    /// Where a place or a way goes
    pub fn of(self, v: Point) -> Point {
        let (s, c) = (self.degrees * PI / 180.0).sin_cos();
        let k = self.axis.unit();
        v * c + k.cross(v) * s + k * (k.dot(v) * (1.0 - c))
    }
}
