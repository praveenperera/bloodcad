//! Pictures of parts, drawn in plain numbers without a graphics card, a window or a network
//!
//! A [`Sheet`] shows the same [`Part`]s from several sides, with rulers, sizes and a cut through
//! them. Its heading names everything that is wrong: parts in the same place, a surface that is not
//! closed, or a part that floats over its [`Bed`]. The same parts give the same bytes on every
//! machine and for any number of threads
//!
//! ```
//! use feruscad_kernel::{BoxPosition, block, v3};
//! use feruscad_view::{Mesh, Part, Sheet};
//!
//! let solid = block(v3(40.0, 30.0, 10.0), BoxPosition::Center(v3(0.0, 0.0, 5.0)))?;
//! let part = Part::new("block", Mesh::of_solid(&solid)?)?;
//! let drawing = Sheet::new("a block", vec![part]).draw()?;
//! assert!(drawing.problems.is_empty());
//! assert_eq!(drawing.picture.width(), 1500);
//! let file: Vec<u8> = drawing.picture.to_png();
//! # assert!(file.starts_with(b"\x89PNG"));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod camera;
mod crowd;
mod error;
mod explode;
mod font;
mod ink;
mod layer;
mod mesh;
mod overlap;
mod paint;
mod pane;
mod part;
mod picture;
mod raster;
mod scene;
mod sheet;
mod viewer;
mod words;

pub use camera::{Cut, Side, View};
pub use error::{MeshError, SheetError, TrackError};
pub use explode::apart;
pub use mesh::{MOST_TRIANGLES, Mesh};
pub use overlap::{LEAST_OVERLAP, Overlap};
pub use paint::part_color;
pub use pane::Pane;
pub use part::{Look, Part, usual_cut};
pub use picture::{MOST_PIXELS, Picture, stacked};
pub use scene::Bed;
pub use sheet::{Drawing, MOST_VIEWS, NARROWEST, Sheet, WIDEST};
pub use viewer::{
    DriveUnit, Insertion, MOST_VIEWER_TRIANGLES, Mover, PlateSpot, Track, Viewer, ViewerPart,
    ViewerRole,
};

#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;
