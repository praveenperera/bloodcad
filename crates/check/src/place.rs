//! Where something lies

use crate::point::{Bounds, Point, axis};

/// The images of the three axes, and of the origin
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Place {
    pub x: Point,
    pub y: Point,
    pub z: Point,
    pub at: Point,
}

impl Place {
    pub(crate) const AS_IT_IS: Self = Self {
        x: Point::new(1.0, 0.0, 0.0),
        y: Point::new(0.0, 1.0, 0.0),
        z: Point::new(0.0, 0.0, 1.0),
        at: Point::ORIGIN,
    };

    /// From twelve numbers, three for each axis and then the origin
    pub(crate) fn from_numbers(n: [f64; 12]) -> Self {
        Self {
            x: Point::new(n[0], n[1], n[2]),
            y: Point::new(n[3], n[4], n[5]),
            z: Point::new(n[6], n[7], n[8]),
            at: Point::new(n[9], n[10], n[11]),
        }
    }

    /// A turn around a line and then a straight way
    pub(crate) fn turn(at: Point, around: Point, degrees: f64, slide: Point) -> Self {
        let turned = |p: Point| p.turned(Point::ORIGIN, around, degrees);
        Self {
            x: turned(axis(0)),
            y: turned(axis(1)),
            z: turned(axis(2)),
            at: Point::ORIGIN.turned(at, around, degrees) + slide,
        }
    }

    /// Where a direction points
    pub(crate) fn way(&self, p: Point) -> Point {
        (self.x * p.x).along(self.y, p.y).along(self.z, p.z)
    }

    pub(crate) fn point(&self, p: Point) -> Point {
        self.way(p) + self.at
    }

    /// First this place, then the other one
    pub(crate) fn then(&self, other: Self) -> Self {
        Self {
            x: other.way(self.x),
            y: other.way(self.y),
            z: other.way(self.z),
            at: other.point(self.at),
        }
    }

    /// The way back, for a place that only turns and moves
    pub(crate) fn back(&self) -> Self {
        let (x, y, z) = (self.x, self.y, self.z);
        let mut out = Self {
            x: Point::new(x.x, y.x, z.x),
            y: Point::new(x.y, y.y, z.y),
            z: Point::new(x.z, y.z, z.z),
            at: Point::ORIGIN,
        };
        out.at = -out.way(self.at);
        out
    }

    /// A box around the moved box, which may be larger than it has to be
    pub(crate) fn around(&self, b: Bounds) -> Bounds {
        let middle = self.point((b.low + b.high) * 0.5);
        let half = (b.high - b.low) * 0.5;
        let r = Point::new(
            self.x.x.abs() * half.x + self.y.x.abs() * half.y + self.z.x.abs() * half.z,
            self.x.y.abs() * half.x + self.y.y.abs() * half.y + self.z.y.abs() * half.z,
            self.x.z.abs() * half.x + self.y.z.abs() * half.y + self.z.z.abs() * half.z,
        );
        Bounds {
            low: middle - r,
            high: middle + r,
        }
    }

    /// Whether the axes stay square, keep their length and are not mirrored
    pub(crate) fn is_rigid(&self) -> bool {
        let off = (self.x.cross(self.y) - self.z).len()
            + (self.x.len() - 1.0).abs()
            + (self.y.len() - 1.0).abs()
            + self.x.dot(self.y).abs();
        off < 1e-9
    }
}
