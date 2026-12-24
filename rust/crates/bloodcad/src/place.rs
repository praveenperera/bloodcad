//! Directions, axes, planes and moves

use std::ops::Neg;

use bloodcad_kernel::{self as kernel, Affine, V3};
use bloodcad_units::Angle;

use crate::fault::{InStep, Result};
use crate::point::Point3;

/// A direction in space
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Direction(pub(crate) kernel::Direction);

impl Direction {
    /// To the right
    pub const X: Self = Self(kernel::Direction::X);
    /// To the back
    pub const Y: Self = Self(kernel::Direction::Y);
    /// Up
    pub const Z: Self = Self(kernel::Direction::Z);

    /// The way from the origin to a point, however far it is
    pub fn toward(point: impl Into<Point3>) -> Result<Self> {
        kernel::Direction::new(point.into().into())
            .step("direction")
            .map(Self)
    }
}

impl Neg for Direction {
    type Output = Self;
    fn neg(self) -> Self {
        Self(self.0.reversed())
    }
}

/// A line in space with a direction, to turn around
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Axis {
    /// Any point on the line
    pub through: Point3,
    /// The way that it runs
    pub direction: Direction,
}

impl From<Direction> for Axis {
    /// The axis through the origin
    fn from(direction: Direction) -> Self {
        Self {
            through: Point3::ORIGIN,
            direction,
        }
    }
}

impl From<Axis> for kernel::Axis {
    fn from(axis: Axis) -> Self {
        Self {
            through: axis.through.into(),
            direction: axis.direction.0,
        }
    }
}

/// A plane in space with a side that it faces, and a drawing's x and y on it
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane(pub(crate) kernel::Plane);

impl Plane {
    /// The plane of a drawing: x to the right, y to the back, and it faces up
    pub fn ground() -> Self {
        let name = kernel::PlaneName::Xy;
        Self(kernel::Plane::named(name, 0.0).expect("the ground is a plane"))
    }

    /// A plane through a point that faces a direction
    pub fn facing(at: impl Into<Point3>, normal: Direction) -> Result<Self> {
        kernel::Plane::facing(at.into().into(), normal.0)
            .step("plane")
            .map(Self)
    }

    /// The same with the x of a drawing along a direction, or as near to it as the plane allows
    pub fn with_x(self, x: Direction) -> Result<Self> {
        kernel::Plane::new(self.0.origin(), x.0, self.0.normal())
            .step("plane")
            .map(Self)
    }

    /// Moves, turns or mirrors the plane like a solid, so that it stays on the same face
    pub fn moved(self, by: impl Into<Move>) -> Result<Self> {
        self.0.moved(by.into().0).step("plane").map(Self)
    }

    /// The point where the origin of a drawing goes
    pub fn origin(self) -> Point3 {
        self.0.origin().into()
    }

    /// The side that it faces
    pub fn normal(self) -> Direction {
        Direction(self.0.normal())
    }
}

/// A way to move, turn, mirror or stretch a shape
///
/// A point is a move without a turn, so `solid.moved((x, y, z))` works with three lengths
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Move(pub(crate) Affine);

impl Move {
    /// Leaves everything in place
    pub const NONE: Self = Self(Affine::IDENTITY);

    /// Moves without a turn
    pub fn shift(by: impl Into<Point3>) -> Self {
        Self(Affine::shift(by.into().into()))
    }

    /// Turns counterclockwise around an axis, seen from its tip. A direction stands for the axis
    /// through the origin
    pub fn turn(angle: Angle, around: impl Into<Axis>) -> Self {
        let axis = around.into();
        let degrees = angle.in_degrees();
        // the world axes keep their own coordinates exact
        let upright = [
            (Direction::X, Affine::turn_x as fn(f64) -> Affine),
            (Direction::Y, Affine::turn_y),
            (Direction::Z, Affine::turn_z),
        ];
        let known = upright
            .iter()
            .find(|(d, _)| *d == axis.direction && axis.through == Point3::ORIGIN);
        Self(match known {
            Some((_, turn)) => turn(degrees),
            None => Affine::turn(degrees, axis.into()),
        })
    }

    /// Mirrors through a plane
    pub fn mirror(through: Plane) -> Self {
        Self(Affine::mirror(through.0))
    }

    /// Stretches along x, y and z, and keeps one point in place
    pub fn stretch(x: f64, y: f64, z: f64, center: impl Into<Point3>) -> Self {
        Self(Affine::scale(x, y, z, center.into().into()))
    }

    /// This move first, and then another one
    #[must_use]
    pub fn then(self, next: impl Into<Self>) -> Self {
        Self(self.0.then(next.into().0))
    }

    /// Whether it only moves and turns, so that no size changes
    pub fn is_rigid(self) -> bool {
        let Affine { x, y, z, origin } = self.0;
        let is_unit = |v: V3| (v.dot(v) - 1.0).abs() <= 1e-9;
        let is_square = |a: V3, b: V3| a.dot(b).abs() <= 1e-9;
        let keeps_sizes = is_unit(x)
            && is_unit(y)
            && is_unit(z)
            && is_square(x, y)
            && is_square(y, z)
            && is_square(z, x);
        keeps_sizes && !self.0.mirrors() && origin.is_in_reach()
    }
}

impl<P: Into<Point3>> From<P> for Move {
    fn from(by: P) -> Self {
        Self::shift(by)
    }
}
