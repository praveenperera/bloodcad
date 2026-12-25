//! Pictures of heights on the faces of a part, such as waves, scales or leather

use std::sync::Arc;

use feruscad_kernel::{
    self as kernel, HeightMapError, TextureEnd, TextureScale, TextureShape, Tolerance,
};
use feruscad_units::{Angle, Length, Quantity};

use super::Skin;
use super::fault::{Made, Step};
use crate::fault::{Fault, FaultCode, Result};
use crate::point::Point2;
use crate::solid::Solid;

/// A picture of heights in rows from top to bottom. 0 is low and 1 is high
///
/// A number stands for the height in the middle of its pixel, and the heights between run straight
/// from one to the next
#[derive(Clone, Debug, PartialEq)]
pub struct HeightMap(pub(super) Arc<kernel::HeightMap>);

impl HeightMap {
    /// Takes rows of numbers from 0 to 1, all of the same length, and at least two of each
    pub fn new(rows: &[impl AsRef<[f64]>]) -> Result<Self> {
        Self::made(kernel::HeightMap::new(rows))
    }

    /// The same for any numbers, such as the grays of a photo. The least becomes 0 and the largest 1
    pub fn stretched(rows: &[impl AsRef<[f64]>]) -> Result<Self> {
        Self::made(kernel::HeightMap::stretched(rows))
    }

    /// Asks a formula for the height at the middle of each pixel. It gets how far that is from the
    /// left and from the top, both from 0 to 1
    pub fn from_formula(
        columns: usize,
        rows: usize,
        height: impl Fn(f64, f64) -> f64,
    ) -> Result<Self> {
        let middle = |i: usize, n: usize| (i as f64 + 0.5) / n as f64;
        let row = |r: usize| -> Vec<f64> {
            (0..columns)
                .map(|c| height(middle(c, columns), middle(r, rows)))
                .collect()
        };
        Self::new(&(0..rows).map(row).collect::<Vec<_>>())
    }

    fn made(map: std::result::Result<kernel::HeightMap, HeightMapError>) -> Result<Self> {
        let e = match map {
            Ok(map) => return Ok(Self(Arc::new(map))),
            Err(e) => e,
        };
        let (code, hint) = match e {
            HeightMapError::TooSmall => (
                FaultCode::BadCount,
                "give at least two rows of at least two numbers",
            ),
            HeightMapError::Uneven { .. } => (
                FaultCode::BadCount,
                "give all rows the same number of heights",
            ),
            HeightMapError::OutOfRange { .. } => (
                FaultCode::OutOfRange,
                "give numbers from 0 to 1, or let the map stretch any numbers to that",
            ),
            HeightMapError::Even => (FaultCode::OutOfRange, "give at least two different heights"),
        };
        Err(Fault::new(code, "height map", e.to_string()).hint(hint))
    }

    /// Numbers in each row
    pub fn columns(&self) -> usize {
        self.0.columns()
    }

    /// How many rows there are
    pub fn rows(&self) -> usize {
        self.0.rows()
    }
}

/// How far a texture reaches around its place
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TextureSpan {
    /// This wide, with the place in the middle
    Width(Length),
    /// All the way around, with this many copies of the map side by side. The left edge of the map
    /// has to fit its right edge, or a step shows between them
    Around(usize),
}

/// Which ends of an engraved texture pass the end of the part, so that no rim is left there
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OpenEnds {
    /// Both ends lie on the face
    #[default]
    None,
    /// The end that the up direction of the skin points away from
    Low,
    /// The end that it points to
    High,
    /// Both
    Both,
}

/// The sizes of a texture
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Texture {
    /// Across the map
    pub span: TextureSpan,
    /// Along the surface, with the place in the middle. As long as [`WholeSkin::length`], it covers a
    /// whole face
    pub height: Length,
    /// How far the highest point of the map stands over the surface, or the lowest lies below it,
    /// square to the surface
    pub relief: Length,
    /// The resolution. No cell is wider or taller than this at the place, and finer parts of the map
    /// are averaged
    pub cell: Length,
    /// Over this length from its edges the texture runs out to the surface, without a step. 0 for a
    /// texture that ends in a small wall
    pub fade: Length,
    /// The most triangles that the textured face may have
    pub most_triangles: usize,
}

impl Texture {
    /// A texture of 0.6 mm in cells of 0.4 mm, with a small wall around it
    pub fn new(span: TextureSpan, height: Length) -> Self {
        Self {
            span,
            height,
            relief: Length::mm(0.6),
            cell: Length::mm(0.4),
            fade: Length::mm(0.0),
            most_triangles: 200_000,
        }
    }

    pub(super) fn options(&self, relief: f64, ends: OpenEnds) -> kernel::TextureOptions {
        let end = |is_open: bool| {
            if is_open {
                TextureEnd::Open
            } else {
                TextureEnd::Inside
            }
        };
        kernel::TextureOptions {
            span: match self.span {
                TextureSpan::Width(width) => kernel::TextureSpan::Width(width.in_mm()),
                TextureSpan::Around(copies) => kernel::TextureSpan::Around(copies),
            },
            height: self.height.in_mm(),
            relief,
            cell: self.cell.in_mm(),
            fade: self.fade.in_mm(),
            low: end(matches!(ends, OpenEnds::Low | OpenEnds::Both)),
            high: end(matches!(ends, OpenEnds::High | OpenEnds::Both)),
            most_triangles: self.most_triangles,
        }
    }
}

/// A part with a texture, and how it came out
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Textured {
    /// The part with the texture on it
    pub solid: Solid,
    /// Width and height of the cells at the place. The heights of the map are exact at their corners
    pub cell: Point2,
    /// The same of the smallest cells, as on a face that gets narrower. Next to the top of a dome
    /// their width gets close to 0
    pub least_cell: Point2,
    /// The same of the largest cells
    pub largest_cell: Point2,
    /// The most by which the corner of a cell misses a right angle. 0 except on a free surface, whose
    /// rows and columns may cross at a slant
    pub skew: Angle,
    /// Triangles of the textured face
    pub triangles: usize,
    /// How far the map stays off the surface where it comes closest, so that no scraps of the old
    /// surface show. It runs from here to the full relief
    pub margin: Length,
    /// How far the steepest cell leans out over the ones below it when the part stands upright, with
    /// the up direction of the skin upwards
    pub overhang: Angle,
    pub(super) shape: Arc<TextureShape>,
}

impl Textured {
    fn of_kernel(t: kernel::Texture) -> Self {
        Self {
            cell: t.cell.into(),
            least_cell: t.least_cell().into(),
            largest_cell: t.largest_cell().into(),
            skew: Angle::degrees(match t.scale {
                TextureScale::Free { skew, .. } => skew,
                _ => 0.0,
            }),
            triangles: t.triangles,
            margin: Length::mm(t.margin),
            overhang: Angle::degrees(t.overhang),
            shape: Arc::new(t.shape),
            solid: Solid(Arc::new(t.solid)),
        }
    }
}

/// A skin over all of a turned face
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct WholeSkin {
    /// Its place lies in the middle between both ends, right above or below the one that was asked
    /// for. On a face that closes, such as a whole ring, it is that one
    pub skin: Skin,
    /// From end to end along the surface, or once around where the face closes
    pub length: Length,
}

/// Textures
impl Solid {
    /// Lays a skin over all of a turned face, and over the faces that go on smoothly beyond its ends
    ///
    /// A texture as high as its length covers a vase, a ball or a ring from end to end. `at` and `up`
    /// pick the face, as in [`Solid::skin_at`]
    pub fn whole_skin_at(
        &self,
        at: impl Into<crate::Point3>,
        up: crate::Direction,
    ) -> Result<WholeSkin> {
        const STEP: &str = "skin over a whole face";
        let found = self.0.whole_skin_at(at.into().into(), up.0);
        let e = match found {
            Ok(whole) => {
                return Ok(WholeSkin {
                    length: Length::mm(whole.length),
                    skin: Skin(Arc::new(whole.skin)),
                });
            }
            Err(e) => e,
        };
        Err(match (e.kind, e.spot()) {
            (kernel::DetailErrorKind::Skin(kind), Some(place)) => {
                let other = "choose a face that turns around an axis";
                self.skin_fault(STEP, kernel::SkinError { kind, place }, other)
            }
            _ => Step::RaiseTexture.fault(e).about(STEP),
        })
    }

    /// Raises a texture from a face
    ///
    /// The map stands upright on the skin. Works on every face that has one, and goes on over smooth
    /// neighbors
    pub fn raised_texture(&self, map: &HeightMap, on: &Skin, texture: Texture) -> Result<Textured> {
        self.textured(Step::RaiseTexture, texture, |mm| {
            let options = texture.options(mm, OpenEnds::None);
            self.0
                .raised_texture(&map.0, &on.0, options, Tolerance::STANDARD)
        })
    }

    /// Engraves a texture into a face. A 0 of the map lies deepest, and a 1 just below the surface
    ///
    /// A texture with an open end has to pass the end of the part there
    pub fn engraved_texture(
        &self,
        map: &HeightMap,
        on: &Skin,
        texture: Texture,
        open: OpenEnds,
    ) -> Result<Textured> {
        self.textured(Step::EngraveTexture, texture, |mm| {
            let options = texture.options(mm, open);
            self.0
                .engraved_texture(&map.0, &on.0, options, Tolerance::STANDARD)
        })
    }

    pub(super) fn textured(
        &self,
        step: Step,
        texture: Texture,
        make: impl Fn(f64) -> Made<kernel::Texture>,
    ) -> Result<Textured> {
        if texture.most_triangles == 0 {
            let reason = "a texture has at least one triangle";
            return Err(Fault::new(FaultCode::BadCount, "texture", reason)
                .measured(Quantity::number(0.0), Quantity::number(1.0)));
        }
        step.at_depth(texture.relief, make).map(Textured::of_kernel)
    }
}
