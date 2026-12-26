//! Directions, axes and planes, which have length one and right angles by the way they are made

use crate::affine::Affine;
use crate::error::{ShapeError, ShapeErrorKind};
use crate::topology::angle_between;
use crate::vector::{ORIGIN, V2, V3, v2, v3};

/// A direction of length one
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Direction(V3);

impl Direction {
    /// The world x direction
    pub const X: Self = Self(v3(1.0, 0.0, 0.0));
    /// The world y direction
    pub const Y: Self = Self(v3(0.0, 1.0, 0.0));
    /// The world z direction, which is up
    pub const Z: Self = Self(v3(0.0, 0.0, 1.0));

    /// Points along `v`, which may have any length but zero
    pub fn new(v: V3) -> Result<Self, ShapeError> {
        if !v.is_finite() {
            return Err(ShapeErrorKind::OutOfReach.into());
        }
        // dividing by the largest part first keeps very long and very short vectors in range
        let most = v.x.abs().max(v.y.abs()).max(v.z.abs());
        if most == 0.0 {
            return Err(ShapeErrorKind::Degenerate.into());
        }
        Ok(Self(v3(v.x / most, v.y / most, v.z / most).unit()))
    }

    /// A vector that is known to have length one
    pub(crate) fn of_unit(v: V3) -> Self {
        Self(v)
    }

    /// The direction as a vector of length one
    #[inline]
    pub fn vector(self) -> V3 {
        self.0
    }

    /// The opposite direction
    #[must_use]
    pub fn reversed(self) -> Self {
        Self(ORIGIN - self.0)
    }

    /// The angle to another direction in degrees, from 0 to 180. It is exact to rounding, also for
    /// two that are almost the same
    pub fn angle_to(self, other: Self) -> f64 {
        angle_between(self.0, other.0).to_degrees()
    }

    /// The world axis that leans away from it the most
    fn far_axis(self) -> V3 {
        let n = self.0;
        if n.x.abs() <= n.y.abs() && n.x.abs() <= n.z.abs() {
            Self::X.0
        } else if n.y.abs() <= n.z.abs() {
            Self::Y.0
        } else {
            Self::Z.0
        }
    }

    /// Two vectors of length one at right angles to it and each other. It is their cross product
    pub(crate) fn sides(self) -> (V3, V3) {
        let x = self.far_axis().cross(self.0).unit();
        (x, self.0.cross(x))
    }
}

/// A line in space with a direction
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Axis {
    /// Any point on the line
    pub through: V3,
    /// The way that it runs
    pub direction: Direction,
}

impl Default for Axis {
    /// The world z axis
    fn default() -> Self {
        Self {
            through: ORIGIN,
            direction: Direction::Z,
        }
    }
}

/// A flat surface with an origin, an x direction and a normal at a right angle to it
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane {
    origin: V3,
    x: Direction,
    normal: Direction,
}

/// The planes through two world axes, with sketch x and y along them in that order
///
/// A drawing on one extrudes along the normal: `Xy` goes to +z, `Yz` to +x, `Zx` to +y, `Yx` to -z,
/// `Zy` to -x and `Xz` to -y
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(missing_docs, reason = "the names are the two axes")]
pub enum PlaneName {
    Xy,
    Yz,
    Zx,
    Xz,
    Yx,
    Zy,
}

impl Plane {
    /// Points the x direction at `x`, or as near to it as the normal allows
    pub fn new(origin: V3, x: Direction, normal: Direction) -> Result<Self, ShapeError> {
        in_reach(origin)?;
        let along = x.0 - normal.0 * x.0.dot(normal.0);
        if along.len() < 1e-9 {
            return Err(ShapeErrorKind::ParallelAxes.into());
        }
        Ok(Self {
            origin,
            x: Direction(along.unit()),
            normal,
        })
    }

    /// Picks an x direction for a normal: at a right angle to the world axis that leans away from
    /// it the most
    pub fn facing(origin: V3, normal: Direction) -> Result<Self, ShapeError> {
        in_reach(origin)?;
        Ok(Self {
            origin,
            x: Direction(normal.far_axis().cross(normal.0).unit()),
            normal,
        })
    }

    /// A standard plane, moved along its normal
    pub fn named(name: PlaneName, offset: f64) -> Result<Self, ShapeError> {
        let (x, normal) = match name {
            PlaneName::Xy => (Direction::X, Direction::Z),
            PlaneName::Yz => (Direction::Y, Direction::X),
            PlaneName::Zx => (Direction::Z, Direction::Y),
            PlaneName::Xz => (Direction::X, Direction::Y.reversed()),
            PlaneName::Yx => (Direction::Y, Direction::Z.reversed()),
            PlaneName::Zy => (Direction::Z, Direction::X.reversed()),
        };
        Self::new(normal.0 * offset, x, normal)
    }

    /// A plane whose x direction is known to be square to its normal
    pub(crate) fn of_square(origin: V3, x: Direction, normal: Direction) -> Self {
        Self { origin, x, normal }
    }

    /// The same directions with the sketch origin at another place
    pub fn at(self, origin: V3) -> Result<Self, ShapeError> {
        in_reach(origin)?;
        Ok(Self { origin, ..self })
    }

    /// Moves, turns or mirrors a plane like a solid, so that it stays on the same face of it
    ///
    /// It faces out of that face after a mirror too. Sketch y then runs the other way, as a drawing
    /// on a plane is never mirrored
    pub fn moved(self, by: Affine) -> Result<Self, ShapeError> {
        // a map that scales or shears does not keep the right angle of the normal, but this one
        // stays square to the plane
        let normal = by.vector(self.x.0).cross(by.vector(self.y().0));
        let out = if by.mirrors() { normal * -1.0 } else { normal };
        Self::new(
            by.point(self.origin),
            Direction::new(by.vector(self.x.0))?,
            Direction::new(out)?,
        )
    }

    /// The place of the sketch origin
    pub fn origin(self) -> V3 {
        self.origin
    }

    /// The direction of sketch x
    pub fn x(self) -> Direction {
        self.x
    }

    /// The direction of sketch y
    pub fn y(self) -> Direction {
        Direction(self.normal.0.cross(self.x.0))
    }

    /// The side that the plane faces
    pub fn normal(self) -> Direction {
        self.normal
    }

    /// The place in space of a point in the sketch
    pub fn to_world(self, at: V2) -> V3 {
        self.origin + self.x.0 * at.x + self.y().0 * at.y
    }

    /// The point in the sketch below a place in space
    pub fn to_local(self, at: V3) -> V2 {
        let from = at - self.origin;
        v2(from.dot(self.x.0), from.dot(self.y().0))
    }
}

fn in_reach(origin: V3) -> Result<(), ShapeError> {
    if origin.is_in_reach() {
        Ok(())
    } else {
        Err(ShapeErrorKind::OutOfReach.into())
    }
}
