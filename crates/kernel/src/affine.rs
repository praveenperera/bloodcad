//! Straight maps of space and of a sketch plane

use crate::error::{ShapeError, ShapeErrorKind};
use crate::path::{mirror_at, unit};
use crate::plane::{Axis, Plane};
use crate::trig::sin_cos_degrees;
use crate::vector::{ORIGIN, V2, V3, v2, v3};

/// A straight map of space: a move, turn, mirror, scale, stretch, shear or several of them
///
/// [`Solid::moved`](crate::Solid::moved) refuses a map that flattens the solid or moves it out of
/// reach
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine {
    /// The image of the x direction
    pub x: V3,
    /// The image of the y direction
    pub y: V3,
    /// The image of the z direction
    pub z: V3,
    /// The image of the origin
    pub origin: V3,
}

impl Affine {
    /// Leaves everything in place
    pub const IDENTITY: Self = Self::shift(ORIGIN);

    /// Moves without turning
    pub const fn shift(by: V3) -> Self {
        Self {
            x: v3(1.0, 0.0, 0.0),
            y: v3(0.0, 1.0, 0.0),
            z: v3(0.0, 0.0, 1.0),
            origin: by,
        }
    }

    /// Turns counterclockwise around the x axis, seen from its tip
    pub fn turn_x(degrees: f64) -> Self {
        let (s, c) = sin_cos_degrees(degrees);
        Self {
            x: v3(1.0, 0.0, 0.0),
            y: v3(0.0, c, s),
            z: v3(0.0, -s, c),
            origin: ORIGIN,
        }
    }

    /// Turns counterclockwise around the y axis, seen from its tip
    pub fn turn_y(degrees: f64) -> Self {
        let (s, c) = sin_cos_degrees(degrees);
        Self {
            x: v3(c, 0.0, -s),
            y: v3(0.0, 1.0, 0.0),
            z: v3(s, 0.0, c),
            origin: ORIGIN,
        }
    }

    /// Turns counterclockwise around the z axis, seen from its tip
    pub fn turn_z(degrees: f64) -> Self {
        let (s, c) = sin_cos_degrees(degrees);
        Self {
            x: v3(c, s, 0.0),
            y: v3(-s, c, 0.0),
            z: v3(0.0, 0.0, 1.0),
            origin: ORIGIN,
        }
    }

    /// Turns counterclockwise around any axis, seen from its tip
    pub fn turn(degrees: f64, around: Axis) -> Self {
        let (s, c) = sin_cos_degrees(degrees);
        let d = around.direction.vector();
        // the part along the axis stays, and the rest turns
        let image = |v: V3| v * c + d.cross(v) * s + d * (d.dot(v) * (1.0 - c));
        Self {
            x: image(v3(1.0, 0.0, 0.0)),
            y: image(v3(0.0, 1.0, 0.0)),
            z: image(v3(0.0, 0.0, 1.0)),
            origin: ORIGIN,
        }
        .about(around.through)
    }

    /// Stretches along the world axes and keeps `center` in place. Negative factors mirror
    ///
    /// Scale the part to millimeters before you cut it. A cut made at a thousandth of the size can move
    /// surfaces by a few tenths of a millimeter where the points lie closer than 0.02 mm
    pub fn scale(x: f64, y: f64, z: f64, center: V3) -> Self {
        Self {
            x: v3(x, 0.0, 0.0),
            y: v3(0.0, y, 0.0),
            z: v3(0.0, 0.0, z),
            origin: ORIGIN,
        }
        .about(center)
    }

    /// Mirrors through a plane
    pub fn mirror(through: Plane) -> Self {
        let n = through.normal().vector();
        Self {
            x: v3(1.0, 0.0, 0.0) - n * (2.0 * n.x),
            y: v3(0.0, 1.0, 0.0) - n * (2.0 * n.y),
            z: v3(0.0, 0.0, 1.0) - n * (2.0 * n.z),
            origin: ORIGIN,
        }
        .about(through.origin())
    }

    /// Takes the sketch plane, x-y at height 0, to `plane`
    pub fn onto(plane: Plane) -> Self {
        Self {
            x: plane.x().vector(),
            y: plane.y().vector(),
            z: plane.normal().vector(),
            origin: plane.origin(),
        }
    }

    /// Builds a map from finite images of the three axes and the origin, and refuses flat maps
    pub fn from_columns(x: V3, y: V3, z: V3, origin: V3) -> Result<Self, ShapeError> {
        if !(x.is_finite() && y.is_finite() && z.is_finite() && origin.is_finite()) {
            return Err(ShapeErrorKind::OutOfReach.into());
        }
        let m = Self { x, y, z, origin };
        if m.flattens() {
            Err(ShapeErrorKind::Singular.into())
        } else {
            Ok(m)
        }
    }

    /// The images of the three axes, followed by the origin
    pub fn columns(self) -> [V3; 4] {
        [self.x, self.y, self.z, self.origin]
    }

    /// The same map with `center` in the role of the origin
    fn about(self, center: V3) -> Self {
        Self {
            origin: center - self.vector(center),
            ..self
        }
    }

    /// The image of a direction or distance, which has no place
    #[inline]
    pub fn vector(self, v: V3) -> V3 {
        self.x * v.x + self.y * v.y + self.z * v.z
    }

    /// The image of a place
    #[inline]
    pub fn point(self, p: V3) -> V3 {
        self.vector(p) + self.origin
    }

    /// The map that applies `self` first and then `next`
    #[must_use]
    pub fn then(self, next: Self) -> Self {
        Self {
            x: next.vector(self.x),
            y: next.vector(self.y),
            z: next.vector(self.z),
            origin: next.point(self.origin),
        }
    }

    /// Whether the map turns a solid inside out
    pub fn mirrors(self) -> bool {
        self.x.cross(self.y).dot(self.z) < 0.0
    }

    /// Whether nearly all of space ends up in one plane. Also holds when a part is not a number
    pub(crate) fn flattens(self) -> bool {
        let is_full = self.x.cross(self.y).dot(self.z).abs()
            > 1e-9 * self.x.len() * self.y.len() * self.z.len();
        !is_full
    }
}

/// A straight map of the sketch plane, `v -> x v.x + y v.y + origin`
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine2 {
    /// The image of the x direction
    pub x: V2,
    /// The image of the y direction
    pub y: V2,
    /// The image of the origin
    pub origin: V2,
}

impl Affine2 {
    /// Moves without turning
    pub const fn shift(x: f64, y: f64) -> Self {
        Self {
            x: v2(1.0, 0.0),
            y: v2(0.0, 1.0),
            origin: v2(x, y),
        }
    }

    /// Turns counterclockwise around the origin
    pub fn turn(degrees: f64) -> Self {
        let (s, c) = sin_cos_degrees(degrees);
        Self {
            x: v2(c, s),
            y: v2(-s, c),
            origin: v2(0.0, 0.0),
        }
    }

    /// Stretches along both axes from the origin. Negative factors mirror
    pub const fn scale(x: f64, y: f64) -> Self {
        Self {
            x: v2(x, 0.0),
            y: v2(0.0, y),
            origin: v2(0.0, 0.0),
        }
    }

    /// Stretches along both axes and keeps `center` in place. Negative factors mirror
    pub fn scale_about(x: f64, y: f64, center: V2) -> Self {
        Self {
            origin: v2(center.x * (1.0 - x), center.y * (1.0 - y)),
            ..Self::scale(x, y)
        }
    }

    /// Turns counterclockwise around any point
    pub fn turn_about(degrees: f64, center: V2) -> Self {
        Self::turn(degrees).about(center)
    }

    /// Mirrors at the line through a point along a direction. Fails for a direction without length
    pub fn mirror(through: V2, along: V2) -> Result<Self, ShapeError> {
        Ok(mirror_at(through, unit(along)?))
    }

    /// Stretches along a direction only, and keeps the line across it through `center` in place.
    /// Fails for a direction without length
    pub fn stretch(factor: f64, along: V2, center: V2) -> Result<Self, ShapeError> {
        let d = unit(along)?;
        let k = factor - 1.0;
        let m = Self {
            x: v2(1.0 + k * d.x * d.x, k * d.x * d.y),
            y: v2(k * d.x * d.y, 1.0 + k * d.y * d.y),
            origin: v2(0.0, 0.0),
        };
        Ok(m.about(center))
    }

    /// The same map with `center` in the role of the origin
    fn about(self, center: V2) -> Self {
        Self {
            origin: center - self.vector(center),
            ..self
        }
    }

    /// The image of a direction or distance, which has no place
    #[inline]
    pub fn vector(self, v: V2) -> V2 {
        self.x * v.x + self.y * v.y
    }

    /// The image of a place
    #[inline]
    pub fn point(self, v: V2) -> V2 {
        self.vector(v) + self.origin
    }

    /// The map that applies `self` first and then `next`
    #[must_use]
    pub fn then(self, next: Self) -> Self {
        Self {
            x: next.vector(self.x),
            y: next.vector(self.y),
            origin: next.point(self.origin),
        }
    }
}
