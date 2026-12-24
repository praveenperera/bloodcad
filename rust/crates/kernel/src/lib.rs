//! The geometry engine: closed solids, drawings and Booleans in plain numbers
//!
//! Lengths are in millimeters and angles in degrees. A [`Solid`] is a closed mesh of triangles that
//! face outward, and nothing but a proof of that makes one. Curves stay exact in a [`Path`], a
//! [`Loop`] or a [`Profile`], and become facets when a solid is made of them. No operation returns
//! a damaged shape: it refuses, with a [`ShapeError`] that has a kind and, where one is known, a
//! place

#![expect(
    dead_code,
    reason = "the Booleans come next, and what they need is here already"
)]

mod affine;
mod ball;
mod boolean;
mod bounds;
mod budget;
mod clip;
mod curve;
mod drawing;
mod error;
mod exact;
mod faces;
mod facet;
mod file_mesh;
mod fold;
mod font;
mod gap;
mod ids;
mod in_file;
mod mesh;
mod nearest;
mod path;
mod plane;
mod primitive;
mod printing;
mod profile;
#[cfg(kani)]
mod proofs;
mod region;
mod section;
mod sheet;
mod side;
mod slide;
mod solid;
mod sound;
mod surface;
mod sweep;
mod tangle;
#[cfg(test)]
mod test_support;
mod text;
mod threads;
mod tolerance;
mod tree;
pub mod trig;
mod vector;
mod winding;

pub use affine::{Affine, Affine2};
pub use ball::InnerBall;
pub use boolean::{Look, Operation};
pub use bounds::{Bounds, Bounds2};
pub use budget::{Budget, Limit, check_budget};
pub use curve::{Curve, CurveKind, OnCurve, Shared};
pub use drawing::{CornerJoin, Drawing, DrawingWidths, FillRule, WidthAt};
pub use error::{Excess, Place, ShapeError, ShapeErrorKind};
pub use faces::{END_FACE, FaceNumber, START_FACE};
pub use file_mesh::{FileError, FileMesh};
pub use fold::find_fold;
pub use font::{Font, FontError};
pub use gap::{Closest, Meeting, triangle_gap2};
pub use ids::{Id, PointId, Side, Table, Triangle};
pub use mesh::Mesh;
pub use nearest::closest_on_triangle;
pub use path::{
    Arrival, Corner, CornerCut, EllipseOptions, Loop, Path, RectanglePosition, SmoothOptions,
    polyside_inner_radius, toward,
};
pub use plane::{Axis, Direction, Plane, PlaneName};
pub use primitive::{
    BoxPosition, RingOptions, RoundOptions, block, cone, cylinder, ellipsoid, sphere, torus,
};
pub use printing::{
    AirStart, BedFit, Growth, HeldPoint, LayerHeight, ON_BED, OverhangAngle, OverhangHold,
    OverhangPlace, PrintRoom, SMALL_OVERHANG,
};
pub use profile::Profile;
pub use sheet::Sheet;
pub use side::PointSide;
pub use slide::{Slide, SlideError};
pub use solid::{ClosedSurface, Solid};
pub use surface::Surface;
pub use sweep::{Section, extrude, loft, revolve};
pub use text::{
    FontMetrics, RoundLetters, TextAlign, TextError, TextMetrics, TextOptions, TextSpacing,
};
pub use threads::in_parallel;
pub use tolerance::{REACH, Tolerance};
pub use vector::{ORIGIN, V2, V3, v2, v3};
