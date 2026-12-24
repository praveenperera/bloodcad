//! Walls, blocks and closed solids from a free surface

use super::FreeSurface;
use super::error::{FreeformError, FreeformErrorKind::BadSize};
use crate::plane::Plane;
use crate::solid::Solid;
use crate::tolerance::{REACH, SPECK, Tolerance};

/// On which side of a free surface its wall lies
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WallSide {
    /// In front of the surface, which becomes the back of the wall
    Front,
    /// Behind the surface, which stays the front
    Back,
    /// Half on each side
    #[default]
    Middle,
}

impl WallSide {
    /// How far the back and the front of a wall lie in front of the surface
    pub(super) fn layers(self, thickness: f64) -> Result<[f64; 2], FreeformError> {
        let is_length = thickness > 2.0 * SPECK && thickness <= REACH;
        if !is_length {
            return Err(BadSize.into());
        }
        Ok(match self {
            Self::Front => [0.0, thickness],
            Self::Back => [-thickness, 0.0],
            Self::Middle => [-0.5 * thickness, 0.5 * thickness],
        })
    }
}

impl FreeSurface {
    /// A plate or a wall of the same thickness everywhere, measured square to the surface
    ///
    /// Fails with [`TooThick`](super::error::FreeformErrorKind::TooThick) where the surface bends
    /// more tightly than the wall allows, and names the place. The back is
    /// [`START_FACE`](crate::START_FACE) and the front [`END_FACE`](crate::END_FACE). The edges of
    /// an open one are walls 0 to 3: along the first row, the last column, the last row and the
    /// first column
    pub fn with_thickness(
        &self,
        thickness: f64,
        side: WallSide,
        tolerance: Tolerance,
    ) -> Result<Solid, FreeformError> {
        let layers = side.layers(thickness)?;
        self.sheet(&layers, tolerance)?.wall(layers, tolerance)
    }

    /// A block between the surface and a plane that lies below it
    ///
    /// The bottom is [`START_FACE`](crate::START_FACE), the surface [`END_FACE`](crate::END_FACE),
    /// and the upright sides are walls 0 to 3 as in [`with_thickness`](Self::with_thickness). Seen
    /// from the plane, no part of the surface may lie over another. A ring around a hole gives a
    /// block with a hole
    pub fn down_to(&self, floor: Plane, tolerance: Tolerance) -> Result<Solid, FreeformError> {
        self.sheet(&[], tolerance)?.block(floor)
    }

    /// The solid between a surface and flat lids on its borders
    ///
    /// Every border has to be flat or one point: both ends of rings, or the four sides together of
    /// an open sheet. The lids are [`START_FACE`](crate::START_FACE) and
    /// [`END_FACE`](crate::END_FACE), and the surface is wall 0
    pub fn filled(&self, tolerance: Tolerance) -> Result<Solid, FreeformError> {
        self.sheet(&[], tolerance)?.filled()
    }
}
