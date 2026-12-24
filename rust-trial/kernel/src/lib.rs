//! The mesh Boolean of BloodCAD in Rust, step for step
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
mod exact;
mod faces;
mod flatten;
mod fold;
mod math;
mod near;
mod pieces;
mod proof;
mod region;
mod solid;
mod surface;
mod tangle;
mod tolerance;
mod tree;

pub use boolean::{
    Look, Operation, Settled, combine, combine_marked, cut, cut_all, cut_all_unproven, intersect, join_all, union,
};
pub use bounds::Bounds;
pub use exact::{Nudged, is_before, side_of_line, side_of_plane, two_product, two_sum};
pub use faces::{FaceNumber, FacePart, Faces, NamePlace, NameRow};
pub use math::{V2, V3, v2, v3};
pub use solid::{ShapeError, Solid, after, before};
pub use surface::{Axis, Curve, Surface};
