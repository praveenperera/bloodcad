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
mod around;
mod boolean;
mod bounds;
mod budget;
mod bulge;
mod chosen;
mod clip;
mod curve;
mod drawing;
mod error;
mod exact;
mod faces;
mod facet;
mod features;
mod field;
mod file_mesh;
mod fold;
mod freeform;
mod gap;
mod hull;
mod ids;
mod implicit;
mod in_file;
mod inspect_error;
mod mass;
mod mesh;
mod moments;
mod nearest;
mod path;
mod plane;
mod primitive;
mod profile;
mod region;
mod sheet;
mod side;
mod skin;
mod solid;
mod surface;
mod sweep;
mod tangle;
#[cfg(test)]
mod test_support;
mod threads;
mod tolerance;
mod topology;
mod tree;
pub mod trig;
mod trimmed;
mod vector;
mod winding;
mod wire;

pub use affine::{Affine, Affine2};
pub use boolean::{Look, Operation};
pub use bounds::{Bounds, Bounds2};
pub use budget::{Budget, Limit, check_budget};
pub use bulge::LOFT_BULGE;
pub use chosen::{ChosenEdges, ChosenFaces};
pub use curve::{Curve, CurveKind, OnCurve};
pub use drawing::{CornerJoin, Drawing, FillRule};
pub use error::{Excess, Place, ShapeError, ShapeErrorKind};
pub use faces::{END_FACE, FaceName, FaceNameError, FaceNameErrorKind, FaceNumber, START_FACE};
pub use features::{
    Feature, FeatureFinder, FeatureKind, FeatureRule, FeatureShape, Features, HoleEnd,
    OutlineShape, RoundRow, RoundStep, RowEnd, RowLong, ShaftFlat,
};
pub use field::error::{CellLimit, FieldError, FieldErrorKind, ThinSpot};
pub use field::grid::{Grid, MOST_SAMPLES, Sampling};
pub use field::{Blend, Field, ThinParts, voxel_cut, voxel_intersect, voxel_union};
pub use file_mesh::{FileError, FileMesh};
pub use freeform::error::{FreeformError, FreeformErrorKind};
pub use freeform::{
    ControlOptions, FreePatch, FreeSurface, GuidedLoftOptions, LineEnds, LoftEnd, PatchOptions,
    SurfaceOptions, SurfaceSpot, WallSide,
};
pub use ids::{Id, PointId, Side, Table, Triangle};
pub use implicit::graded::{Graded, Ramp};
pub use implicit::lattice::{LatticeSurface, LatticeWall};
pub use implicit::{Implicit, PathEnds};
pub use inspect_error::{InspectError, InspectErrorKind};
pub use mass::{Inertia, LinearProps, MainBox, SurfaceProps, VolumeProps};
pub use mesh::Mesh;
pub use path::{
    Arrival, Corner, CornerCut, EllipseOptions, Loop, Path, RectanglePosition, SmoothOptions,
    polyside_inner_radius, toward,
};
pub use plane::{Axis, Direction, Plane, PlaneName};
pub use primitive::{
    BoxPosition, RingOptions, RoundOptions, block, cone, cylinder, ellipsoid, sphere, torus,
};
pub use profile::Profile;
pub use sheet::Sheet;
pub use side::PointSide;
pub use skin::{FaceOutline, Skin, SkinError, SkinErrorKind};
pub use solid::Solid;
pub use surface::Surface;
pub use sweep::{Section, extrude, loft, revolve};
pub use tolerance::{REACH, Tolerance};
pub use topology::{
    Curvature, Edge, EdgeFinder, EdgeId, EdgeKind, EdgeRule, EdgeShape, Face, FaceFinder, FaceId,
    FaceLoop, FaceRule, FaceShape, FaceSpot, Finder, FinderOrder, Found, LoopFinder, LoopRule,
    Miss, NearMiss, Outlines, Rule, SIZE_SLACK, Size, SizeGap, SolidSummary, Test, Topology,
    Vertex, VertexFinder, VertexId, VertexRule,
};
pub use trimmed::error::{TrimmedError, TrimmedErrorKind};
pub use trimmed::{
    CornerNumber, EdgeCurve, EdgeNumber, EdgeSpline, EdgeUse, SurfaceSpline, SweptSpline,
    TrimmedBody, TrimmedEdge, TrimmedFace, TrimmedSurface,
};
pub use vector::{ORIGIN, V2, V3, v2, v3};
pub use wire::{Hand, SpaceCurve, TurnOptions, Wire};
