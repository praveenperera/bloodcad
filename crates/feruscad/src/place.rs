//! Directions, axes, planes and moves

use std::fmt;
use std::ops::{Mul, Neg};

use feruscad_kernel::{self as kernel, Affine, Affine2, V3, v2};
use feruscad_units::{Angle, Length};

use crate::digest::{Digested, Digester};
use crate::fault::{InStep, Result};
use crate::point::Point3;
use crate::text::tidy;

/// A direction in space
///
/// Times a length it is the step that far along it, to add to a point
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

    /// How much of it goes to the right, from -1 to 1. The squares of the three shares add up to 1
    pub fn x(self) -> f64 {
        self.0.vector().x
    }

    /// How much of it goes to the back
    pub fn y(self) -> f64 {
        self.0.vector().y
    }

    /// How much of it goes up
    pub fn z(self) -> f64 {
        self.0.vector().z
    }

    /// The angle to another direction, from 0 to 180 degrees
    pub fn angle_to(self, other: Self) -> Angle {
        Angle::degrees(self.0.angle_to(other.0))
    }
}

impl fmt::Display for Direction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [x, y, z] = [self.x(), self.y(), self.z()].map(tidy);
        write!(f, "({x}, {y}, {z})")
    }
}

impl Neg for Direction {
    type Output = Self;
    fn neg(self) -> Self {
        Self(self.0.reversed())
    }
}

impl Mul<Length> for Direction {
    type Output = Point3;
    fn mul(self, length: Length) -> Point3 {
        (self.0.vector() * length.in_mm()).into()
    }
}

impl Mul<Direction> for Length {
    type Output = Point3;
    fn mul(self, way: Direction) -> Point3 {
        way * self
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

impl Axis {
    /// The point that far from [`through`](Self::through) along the direction, or against it for a
    /// length below zero
    ///
    /// ```
    /// use feruscad::{Axis, Direction, Point3, mm};
    ///
    /// let through = Point3::new(mm(1.0), mm(2.0), mm(3.0));
    /// let drill = Axis { through, direction: Direction::Y };
    /// assert_eq!(drill.at(mm(38.0)), Point3::new(mm(1.0), mm(40.0), mm(3.0)));
    /// assert_eq!(drill.at(mm(-2.0)), through - Direction::Y * mm(2.0));
    /// ```
    pub fn at(self, length: Length) -> Point3 {
        self.through + self.direction * length
    }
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

/// The sine of the most that a plane may lean and still be level, about 0.006 degrees. Rounding in a
/// file leans a level face by less, and must not turn the drawings on it
const LEVEL: f64 = 1e-4;

/// A plane in space with a side that it faces, and a drawing's x and y on it
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane(pub(crate) kernel::Plane);

impl Plane {
    /// The plane of a drawing: x to the right, y to the back, and it faces up
    pub fn ground() -> Self {
        let name = kernel::PlaneName::Xy;
        Self(kernel::Plane::named(name, 0.0).expect("the ground is a plane"))
    }

    /// The same at a height, as for the drawings of a [`loft`](crate::Solid::loft) that rises
    pub fn level(height: Length) -> Result<Self> {
        let name = kernel::PlaneName::Xy;
        kernel::Plane::named(name, height.in_mm())
            .step("plane")
            .map(Self)
    }

    /// A plane through a point that faces a direction
    ///
    /// The y of a drawing on it goes up, as on a wall, or as near to it as the plane allows. A level
    /// plane has no such way, so there the x goes to the right as on the [`ground`](Self::ground),
    /// also when it faces down. [`with_x`](Self::with_x) turns the drawing
    pub fn facing(at: impl Into<Point3>, normal: Direction) -> Result<Self> {
        let right = kernel::Direction::Z.vector().cross(normal.0.vector());
        let is_level = right.len() < LEVEL;
        let x = if is_level {
            Direction::X
        } else {
            Direction(kernel::Direction::new(right).step("plane")?)
        };
        Self(kernel::Plane::facing(at.into().into(), normal.0).step("plane")?).with_x(x)
    }

    /// The same for a cut, where no drawing of the user goes. The joints of a seam sit where those of
    /// the Blood engine do
    pub(crate) fn across(at: V3, normal: Direction) -> Result<Self> {
        kernel::Plane::facing(at, normal.0).step("plane").map(Self)
    }

    /// The turn that leads from a drawing on another plane with the same origin and side to this one
    pub(crate) fn seen_from(self, other: kernel::Plane) -> Affine2 {
        let of = |way: kernel::Direction| {
            let way = way.vector();
            v2(way.dot(self.0.x().vector()), way.dot(self.0.y().vector()))
        };
        Affine2 {
            x: of(other.x()),
            y: of(other.y()),
            origin: v2(0.0, 0.0),
        }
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
    ///
    /// Scale the part to millimeters before you cut it. A cut made at a thousandth of the size can move
    /// surfaces by a few tenths of a millimeter where the points lie closer than 0.02 mm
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

impl Digested for Direction {
    fn digest_into(&self, d: &mut Digester) {
        let Self(way) = self;
        way.vector().digest_into(d);
    }
}

impl Digested for Axis {
    fn digest_into(&self, d: &mut Digester) {
        let Self { through, direction } = self;
        d.all(&[through, direction]);
    }
}

impl Digested for Plane {
    fn digest_into(&self, d: &mut Digester) {
        let Self(plane) = self;
        // these three are all that a plane is
        d.all(&[
            &plane.origin(),
            &plane.x().vector(),
            &plane.normal().vector(),
        ]);
    }
}

impl Digested for Move {
    fn digest_into(&self, d: &mut Digester) {
        let Self(map) = self;
        map.digest_into(d);
    }
}
