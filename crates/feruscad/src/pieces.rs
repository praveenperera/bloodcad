//! Solids cut into pieces or stretched to a size, and roofs over drawings

use feruscad_kernel::{self as kernel, Tolerance};
use feruscad_units::{Angle, Length};

use crate::drawing::Drawing;
use crate::fault::{InStep, Result};
use crate::place::Plane;
use crate::solid::{Solid, inner};

/// What lies on both sides of a plane
#[derive(Clone, Debug)]
pub struct Halves {
    /// The side that the plane faces
    pub front: Option<Solid>,
    /// The other side
    pub back: Option<Solid>,
}

/// New sizes for one axis or more, which [`Solid::resized`] takes
///
/// The other axes keep their sizes, unless they follow [in proportion](Self::in_proportion)
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct Resize(kernel::Resize);

impl Resize {
    /// A new size along x
    pub fn x(size: Length) -> Self {
        Self(kernel::Resize::x(size.in_mm()))
    }

    /// A new size along y
    pub fn y(size: Length) -> Self {
        Self(kernel::Resize::y(size.in_mm()))
    }

    /// A new size along z
    pub fn z(size: Length) -> Self {
        Self(kernel::Resize::z(size.in_mm()))
    }

    /// Another one along x
    pub fn and_x(self, size: Length) -> Self {
        Self(self.0.and_x(size.in_mm()))
    }

    /// Another one along y
    pub fn and_y(self, size: Length) -> Self {
        Self(self.0.and_y(size.in_mm()))
    }

    /// Another one along z
    pub fn and_z(self, size: Length) -> Self {
        Self(self.0.and_z(size.in_mm()))
    }

    /// The axes without a size grow or shrink as much as the one that was named first
    pub fn in_proportion(self) -> Self {
        Self(self.0.in_proportion())
    }
}

impl Solid {
    /// Cuts it along a plane. A side without material is `None`
    pub fn halved(&self, at: Plane) -> Result<Halves> {
        let kernel::Halves { front, back } = self.0.halved(at.0).step("halve")?;
        Ok(Halves {
            front: front.map(Self::from_kernel),
            back: back.map(Self::from_kernel),
        })
    }

    /// Cuts it into the pieces inside and outside of every tool, each a solid of its own
    ///
    /// Where tools overlap, their shared part is a piece of its own. Nothing gets lost: the pieces
    /// have the volume of the whole
    pub fn split_by(&self, tools: &[Self]) -> Result<Vec<Self>> {
        let pieces = self.0.split_by(&inner(tools)).step("split")?;
        Ok(pieces.into_iter().map(Self::from_kernel).collect())
    }

    /// Stretches it so that its bounds have a size along one axis or more
    ///
    /// Holes and rounds stretch with it, so this is for a part from a file in a wrong size
    ///
    /// [`stretched`](Self::stretched) makes a part longer and keeps its holes. The origin stays
    /// where it is
    pub fn resized(&self, to: Resize) -> Result<Self> {
        Self::made(self.0.resized(to.0), "resize")
    }
}

impl Drawing {
    /// A roof over the drawing, with a slope over each edge that rises by an angle from level
    ///
    /// Slopes over a hole rise away from it. The eaves lie on the ground, and the angle is from 1
    /// to 89 degrees
    pub fn roof(&self, slope: Angle) -> Result<Solid> {
        Solid::made(self.0.roof(slope.in_degrees(), Tolerance::STANDARD), "roof")
    }
}
