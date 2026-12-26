//! Reads the files of other programs, and writes some of them
//!
//! Nobody trusts what comes in here. A reader checks the size of a file before it takes memory for
//! it, says the line or the entry of a fault, and never guesses what is missing. All lengths are in
//! millimeters after reading

mod colored;
mod dxf;
mod error;
mod glb;
mod mesh;
mod obj;
mod outline;
mod part_name;
mod picture;
mod skipped;
mod step;
mod stl;
mod svg;
mod text;
mod threemf;
mod unit;
mod xml;

pub use colored::ColoredMesh;
pub use dxf::{Dxf, DxfOptions, DxfOutline, read_dxf};
pub use error::{FilePlace, GlbList, ImportError, ImportErrorKind};
pub use glb::{Glb, GlbPart, read_glb};
pub use mesh::{MOST_TRIANGLES, MeshPart, mesh_of};
pub use obj::{read_obj, write_obj};
pub use outline::{MOST_CURVES, drawing_of};
pub use part_name::{NameError, PartName};
pub use picture::{MOST_PIXELS, PictureChannel, PictureError, PictureHeights, read_height_picture};
pub use step::{
    BodyNumber, CurvedFaces, FacetReason, MOST_EDGE_GAP, NoSuchBody, PatchExport, RoundFaces,
    StepBody, StepChild, StepFault, StepFile, StepForm, StepGroup, StepMissing, StepModel,
    StepPart, StepShape, StepWriteError, read_step, write_step,
};
pub use stl::{read_stl, read_stl_facets, write_stl_text};
pub use svg::{Svg, SvgScale, SvgShape, read_svg, read_svg_path};
pub use text::MOST_BYTES;
pub use threemf::{
    SlicerObject, SlicerPart, ThreeMf, ThreeMfPart, read_slicer_objects, read_threemf,
};
pub use unit::{FileUnit, Scale, ScaleSource};
