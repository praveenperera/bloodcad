//! Textures on free-form surfaces, which no sheet fits

use std::sync::Arc;

use bloodcad_kernel::{self as kernel, Tolerance};
use bloodcad_units::Length;

use super::fault::Step;
use super::texture::{HeightMap, OpenEnds, Texture, Textured};
use crate::fault::Result;
use crate::free::{FreeSurface, InFreeStep};
use crate::point::{Point2, Point3};
use crate::solid::Solid;

/// A place on a free surface where a texture lies, on either side of a solid made of it
///
/// The map stands upright on it, seen from outside of the part: its x runs along the rows of the
/// surface and its y up from row to row. On the row and the column through the place all lengths
/// are true. Elsewhere the map stretches with the surface, and [`Textured::least_cell`] and
/// [`Textured::largest_cell`] tell how much
#[derive(Clone, Debug, PartialEq)]
pub struct FreeSkin(Arc<kernel::FreeSkin>);

impl FreeSkin {
    /// The lengths along the row and the column through the place, from end to end or once around
    pub fn size(&self) -> Point2 {
        self.0.size().into()
    }

    /// The place on the face
    pub fn spot(&self) -> Point3 {
        self.0.spot().into()
    }
}

/// Places for a texture
impl FreeSurface {
    /// A place this far along the rows and up the columns, both from 0 to 1
    ///
    /// `height` is how far the face of the solid lies in front of the surface. It is 0 for
    /// [`filled`](Self::filled) and [`down_to`](Self::down_to). A wall with
    /// [`WallSide::Back`](crate::WallSide::Back) has its front at 0 and its back at the wall below 0
    pub fn skin_at(&self, along: f64, up: f64, height: Length) -> Result<FreeSkin> {
        self.0
            .skin_at(along, up, height.in_mm())
            .free("place on a surface")
            .map(|s| FreeSkin(Arc::new(s)))
    }

    /// The place in the middle between all edges, for a texture over the whole surface.
    /// [`FreeSkin::size`] tells how large that is, and `height` is as in [`skin_at`](Self::skin_at)
    ///
    /// Stay 0.03 mm smaller where the surface ends in a curved edge, as the facets of the part cut
    /// it a little short
    pub fn whole_skin(&self, height: Length) -> Result<FreeSkin> {
        self.0
            .whole_skin(height.in_mm())
            .free("skin over a whole surface")
            .map(|s| FreeSkin(Arc::new(s)))
    }
}

/// Textures on free-form surfaces
impl Solid {
    /// Raises a texture from the face that a free surface gave the solid
    ///
    /// The solid has to follow the surface within 0.1 mm, as one does that the surface made and that
    /// stayed in its place
    pub fn raised_free_texture(
        &self,
        map: &HeightMap,
        on: &FreeSkin,
        texture: Texture,
    ) -> Result<Textured> {
        self.textured(Step::RaiseFreeTexture, texture, |mm| {
            let options = texture.options(mm, OpenEnds::None);
            self.0
                .raised_free_texture(&map.0, &on.0, options, Tolerance::STANDARD)
        })
    }

    /// Engraves a texture into the face that a free surface gave the solid. A 0 of the map lies
    /// deepest, and a 1 just below the surface
    pub fn engraved_free_texture(
        &self,
        map: &HeightMap,
        on: &FreeSkin,
        texture: Texture,
        open: OpenEnds,
    ) -> Result<Textured> {
        self.textured(Step::EngraveFreeTexture, texture, |mm| {
            let options = texture.options(mm, open);
            self.0
                .engraved_free_texture(&map.0, &on.0, options, Tolerance::STANDARD)
        })
    }
}
