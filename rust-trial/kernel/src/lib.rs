//! The mesh Boolean of BloodCAD and the path of one printable part in Rust, step for step
//!
//! Every module has the name of the Blood file that it comes from, and every function its name there. The comments
//! that explain the method stay in the Blood files. Here they only say where the two differ

mod boolean;
mod bounds;
mod clean;
mod clip;
mod clip_ears;
mod clip_holes;
mod cross;
mod curve;
mod edges;
mod exact;
mod faces;
mod fault;
mod flatten;
mod fold;
mod font;
mod math;
mod meeting;
mod mix;
mod near;
mod pick;
mod pieces;
mod plane;
mod proof;
#[cfg(kani)]
mod proofs;
mod region;
mod sketch;
mod solid;
mod stl;
mod surface;
mod sweep;
mod tangle;
mod text;
mod tolerance;
mod tree;
mod trig;

pub use boolean::{
    Look, Operation, Settled, combine, combine_marked, cut, cut_all, cut_all_unproven, intersect, join_all, union,
};
pub use bounds::Bounds;
pub use edges::fillet;
pub use exact::{Nudged, is_before, side_of_line, side_of_plane, two_product, two_sum};
pub use faces::{FaceNumber, FacePart, Faces, NamePlace, NameRow};
pub use fault::{Fault, FileError, FontError, TextError};
pub use fold::fold_in_file;
pub use font::Font;
pub use math::{V2, V3, v2, v3};
pub use pick::ChosenEdges;
pub use plane::{Affine, Affine2, Plane};
pub use sketch::{Drawing, Loop, Profile, Sheet};
pub use solid::{ShapeError, Solid, after, before};
pub use surface::{Axis, Curve, Surface};
