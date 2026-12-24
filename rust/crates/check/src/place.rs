//! Where something lies

use crate::point::Point;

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

    /// Whether the axes stay square, keep their length and are not mirrored
    pub(crate) fn is_rigid(&self) -> bool {
        let off = (self.x.cross(self.y) - self.z).len()
            + (self.x.len() - 1.0).abs()
            + (self.y.len() - 1.0).abs()
            + self.x.dot(self.y).abs();
        off < 1e-9
    }
}
