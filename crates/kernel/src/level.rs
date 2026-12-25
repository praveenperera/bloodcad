//! Planes given by their direction and their height over the origin

use crate::ids::Triangle;
use crate::plane::Direction;
use crate::solid::Solid;
use crate::vector::V3;

/// A plane by its way out of the material and its height along it
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Level {
    pub(crate) normal: V3,
    pub(crate) height: f64,
}

impl Level {
    /// The plane through a point
    pub(crate) fn through(p: V3, outward: Direction) -> Self {
        let normal = outward.vector();
        Self {
            normal,
            height: normal.dot(p),
        }
    }

    /// The plane of a triangle
    pub(crate) fn of(s: &Solid, t: Triangle) -> Self {
        let normal = s.normal(t).unit();
        Self {
            normal,
            height: normal.dot(s.corner(t.side(0))),
        }
    }

    /// How far a point lies above the plane
    pub(crate) fn over(self, p: V3) -> f64 {
        self.normal.dot(p) - self.height
    }

    /// Whether two planes look the same way and lie in each other
    pub(crate) fn is_same(self, b: Self, slack: f64) -> bool {
        self.normal.dot(b.normal) > 1.0 - 1e-6 && (self.height - b.height).abs() <= slack
    }

    /// The point where three planes meet
    pub(crate) fn meeting(self, b: Self, c: Self) -> Option<V3> {
        let whole = self.normal.dot(b.normal.cross(c.normal));
        if whole.abs() < 1e-3 {
            return None;
        }
        let sum = b.normal.cross(c.normal) * self.height
            + c.normal.cross(self.normal) * b.height
            + self.normal.cross(b.normal) * c.height;
        Some(sum * (1.0 / whole))
    }
}
