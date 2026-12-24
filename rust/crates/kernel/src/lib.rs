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
mod bounds;
mod budget;
mod clip;
mod curve;
mod drawing;
mod error;
mod exact;
mod faces;
mod facet;
mod fold;
mod ids;
mod mesh;
mod path;
mod plane;
mod primitive;
mod profile;
mod region;
mod sheet;
mod side;
mod solid;
mod surface;
mod sweep;
mod tangle;
mod tolerance;
mod tree;
mod vector;
mod winding;

pub use affine::{Affine, Affine2};
pub use bounds::{Bounds, Bounds2};
pub use budget::{Budget, Limit, check_budget};
pub use curve::{Curve, CurveKind, OnCurve};
pub use drawing::Drawing;
pub use error::{Excess, Place, ShapeError, ShapeErrorKind};
pub use faces::{END_FACE, FaceNumber, START_FACE};
pub use ids::{Id, PointId, Side, Table, Triangle};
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
pub use solid::Solid;
pub use surface::Surface;
pub use sweep::{Section, extrude, loft, revolve};
pub use tolerance::{REACH, Tolerance};
pub use vector::{ORIGIN, V2, V3, sin_cos_degrees, v2, v3};
