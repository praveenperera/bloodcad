//! Places on faces that unroll into a plane like paper, and what is drawn there
//!
//! A flat face, a cylinder and a cone keep all lengths and angles when they unroll. No plane fits
//! other faces

mod outline;

use std::f64::consts::TAU;
use std::fmt;

use crate::affine::Affine2;
use crate::error::{Place, ShapeError, ShapeErrorKind};
use crate::faces::FaceNumber;
use crate::gap::point_triangle_gap2;
use crate::ids::Triangle;
use crate::plane::{Direction, Plane};
use crate::solid::Solid;
use crate::surface::Surface;
use crate::tolerance::LEVEL;
use crate::trig::{atan2, hypot, sin_cos, sin_cos_degrees};
use crate::vector::{V2, V3, v2};

pub use outline::FaceOutline;

/// Why nothing can be laid onto a face, and where
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkinError {
    /// What is wrong
    pub kind: SkinErrorKind,
    /// The place on the part that shows it
    pub place: V3,
}

/// What is wrong with a place for a drawing
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkinErrorKind {
    /// No surface within 0.1 mm of the place
    OffSurface,
    /// An edge between two faces, which belongs to neither
    OnEdge,
    /// A face that bulges, or a free one
    CannotUnroll,
    /// Triangles from a file that curve in a way that nobody can name
    Unrecorded,
    /// An upright direction that points straight out of the surface, or a place on an axis or at the
    /// tip of a cone
    NoDirection,
    /// The edge of the face winds back and forth across the line on the far side where the face is
    /// cut open. Another place moves that line
    AcrossCut,
    /// The outline cannot be drawn
    Shape(ShapeErrorKind),
}

impl SkinErrorKind {
    fn at(self, place: V3) -> SkinError {
        SkinError { kind: self, place }
    }
}

impl SkinError {
    /// A failure of a drawing for the face at a place
    fn of(e: ShapeError, at: V3) -> Self {
        let place = match e.place {
            Some(Place::Space(p)) => p,
            Some(Place::Sketch(_)) | None => at,
        };
        SkinErrorKind::Shape(e.kind).at(place)
    }
}

impl fmt::Display for SkinErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::OffSurface => "the part has no surface within 0.1 mm of the place",
            Self::OnEdge => "the place is on an edge between two faces",
            Self::CannotUnroll => "the face bulges, so no flat drawing fits on it",
            Self::Unrecorded => "the triangles of the face show no surface with a name",
            Self::NoDirection => "the upright direction points straight out of the surface",
            Self::AcrossCut => "the edge of the face winds across the line on its far side",
            Self::Shape(kind) => return kind.fmt(f),
        })
    }
}

impl fmt::Display for SkinError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let p = self.place;
        write!(f, "{}, near ({}, {}, {})", self.kind, p.x, p.y, p.z)
    }
}

impl std::error::Error for SkinError {}

/// The farthest that a place may lie from the surface, in mm
const PICK: f64 = 0.1;

/// The least distance of a place from the axis that its face turns around, in mm
const LEAST_RADIUS: f64 = 0.01;

/// A flat, cylindrical or conical face as a plane, seen from one place on it
///
/// The origin of the plane lies at the place and its y direction points up. Lengths and angles in
/// the plane are those on the face
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Skin(Unrolled);

/// The surface of a face that unrolls
///
/// `side` is 1 for a boss and -1 for a hole. `out` points from the axis to the place, and `around`
/// is the way that a turn by a positive angle moves the place. `turn` leads from the drawing to the
/// surface with its straight lines upright
#[derive(Clone, Copy, Debug, PartialEq)]
enum Unrolled {
    Flat(Plane),
    Cylinder {
        /// The point of the axis next to the place
        at: V3,
        out: V3,
        around: V3,
        up: V3,
        radius: f64,
        side: f64,
        turn: Affine2,
    },
    Cone {
        tip: V3,
        out: V3,
        around: V3,
        axis: V3,
        /// How far the place is from the tip
        start: f64,
        /// Of the angle between the axis and the side
        sin: f64,
        cos: f64,
        side: f64,
        turn: Affine2,
    },
}

/// A spot of a surface by its turn around the axis, in radians, and the way along the straight line
/// there
#[derive(Clone, Copy, Debug, PartialEq)]
struct Spot {
    sweep: f64,
    along: f64,
}

/// Nothing turns on a flat face, so there the turn stands for x. This keeps every flat face far
/// below half a turn
const FLAT_SPREAD: f64 = 1e7;

/// Turns a drawing so that its y direction becomes `(x, y)`
fn upright(x: f64, y: f64, at: V3) -> Result<Affine2, SkinError> {
    let n = hypot(x, y);
    if n > 1e-6 {
        Ok(Affine2 {
            x: v2(y / n, -x / n),
            y: v2(x / n, y / n),
            origin: v2(0.0, 0.0),
        })
    } else {
        Err(SkinErrorKind::NoDirection.at(at))
    }
}

/// Undoes such a turn
fn turned_back(p: V2, turn: Affine2) -> V2 {
    v2(p.dot(turn.x), p.dot(turn.y))
}

/// Which way the straight line at a turn runs in the unrolled surface of a cone
fn cone_line(sweep: f64, sin: f64) -> V2 {
    let (s, c) = sin_cos(sweep * sin);
    v2(s, c)
}

/// The same turn between minus and plus half a turn
fn half_turn(turn: f64) -> f64 {
    turn - TAU * (turn / TAU).round()
}

impl Unrolled {
    fn new(surface: Surface, at: V3, up: Direction) -> Result<Self, SkinError> {
        let sideways = |hollow: bool| if hollow { -1.0 } else { 1.0 };
        let far_enough = |away: V3| {
            if away.len() > LEAST_RADIUS {
                Ok(away.unit())
            } else {
                Err(SkinErrorKind::NoDirection.at(at))
            }
        };
        let up = up.vector();
        match surface {
            Surface::Flat { through, outward } => {
                let n = outward.vector();
                let onto = at - n * (at - through).dot(n);
                let along = up - n * up.dot(n);
                if along.len() <= 1e-6 {
                    return Err(SkinErrorKind::NoDirection.at(at));
                }
                Direction::new(along.cross(n))
                    .and_then(|x| Plane::new(onto, x, outward))
                    .map(Self::Flat)
                    .map_err(|e| SkinError::of(e, at))
            }
            Surface::Cylinder {
                axis,
                radius,
                hollow,
            } => {
                let way = axis.direction.vector();
                let foot = axis.through + way * (at - axis.through).dot(way);
                let out = far_enough(at - foot)?;
                let around = way.cross(out);
                let side = sideways(hollow);
                Ok(Self::Cylinder {
                    at: foot,
                    out,
                    around,
                    up: way,
                    radius,
                    side,
                    turn: upright(side * up.dot(around), up.dot(way), at)?,
                })
            }
            Surface::Cone {
                axis,
                degrees,
                hollow,
            } => {
                let way = axis.direction.vector();
                let arm = at - axis.through;
                let out = far_enough(arm - way * arm.dot(way))?;
                let around = way.cross(out);
                let side = sideways(hollow);
                let (sin, cos) = sin_cos_degrees(degrees);
                let along = out * sin + way * cos;
                Ok(Self::Cone {
                    tip: axis.through,
                    out,
                    around,
                    axis: way,
                    start: arm.dot(along),
                    sin,
                    cos,
                    side,
                    turn: upright(side * up.dot(around), up.dot(along), at)?,
                })
            }
            Surface::Unknown { .. } => Err(SkinErrorKind::Unrecorded.at(at)),
            Surface::Sphere { .. }
            | Surface::Torus { .. }
            | Surface::Turned { .. }
            | Surface::Free => Err(SkinErrorKind::CannotUnroll.at(at)),
        }
    }

    /// The spot of the surface where a point of the drawing lies
    fn spot(&self, p: V2) -> Spot {
        match *self {
            Self::Flat(_) => Spot {
                sweep: p.x / FLAT_SPREAD,
                along: p.y,
            },
            Self::Cylinder { radius, turn, .. } => {
                let q = turn.vector(p);
                Spot {
                    sweep: q.x / radius,
                    along: q.y,
                }
            }
            Self::Cone {
                sin, start, turn, ..
            } => {
                let q = turn.vector(p) + v2(0.0, start);
                Spot {
                    sweep: atan2(q.x, q.y) / sin,
                    along: q.len(),
                }
            }
        }
    }

    /// Where a spot lies in the drawing
    fn drawn(&self, s: Spot) -> V2 {
        match *self {
            Self::Flat(_) => v2(s.sweep * FLAT_SPREAD, s.along),
            Self::Cylinder { radius, turn, .. } => turned_back(v2(s.sweep * radius, s.along), turn),
            Self::Cone {
                sin, start, turn, ..
            } => turned_back(cone_line(s.sweep, sin) * s.along - v2(0.0, start), turn),
        }
    }

    /// The spot of a place in space
    fn spot_of(&self, p: V3) -> Spot {
        match *self {
            Self::Flat(plane) => {
                let q = plane.to_local(p);
                Spot {
                    sweep: q.x / FLAT_SPREAD,
                    along: q.y,
                }
            }
            Self::Cylinder {
                at,
                out,
                around,
                up,
                side,
                ..
            } => {
                let arm = p - at;
                Spot {
                    sweep: side * atan2(arm.dot(around), arm.dot(out)),
                    along: arm.dot(up),
                }
            }
            Self::Cone {
                tip,
                out,
                around,
                axis,
                sin,
                cos,
                side,
                ..
            } => {
                let arm = p - tip;
                let (x, y) = (arm.dot(out), arm.dot(around));
                Spot {
                    sweep: side * atan2(y, x),
                    along: hypot(x, y) * sin + arm.dot(axis) * cos,
                }
            }
        }
    }

    /// The place in space at a height over a spot
    fn place(&self, s: Spot, height: f64) -> V3 {
        match *self {
            Self::Flat(plane) => {
                let at = plane.to_world(v2(s.sweep * FLAT_SPREAD, s.along));
                at + plane.normal().vector() * height
            }
            Self::Cylinder {
                at,
                out,
                around,
                up,
                radius,
                side,
                ..
            } => {
                let (sin, cos) = sin_cos(side * s.sweep);
                at + (out * cos + around * sin) * (radius + side * height) + up * s.along
            }
            Self::Cone {
                tip,
                out,
                around,
                axis,
                sin,
                cos,
                side,
                ..
            } => {
                let (s1, c1) = sin_cos(side * s.sweep);
                let away = out * c1 + around * s1;
                tip + (away * sin + axis * cos) * s.along
                    + (away * cos - axis * sin) * (side * height)
            }
        }
    }
}

impl Skin {
    /// The place in space where a point of the drawing lies, at a height over the surface
    pub fn place(&self, p: V2, height: f64) -> V3 {
        self.0.place(self.0.spot(p), height)
    }

    /// The point of the drawing for a place in space, straight under it on the surface
    ///
    /// Around an axis it is less than half a turn from the origin of the drawing
    pub fn point(&self, p: V3) -> V2 {
        self.0.drawn(self.0.spot_of(p))
    }

    /// The length of one turn around the part at the origin of the drawing. `None` on a flat face
    ///
    /// A drawing that runs around the part has to be shorter
    pub fn turn_length(&self) -> Option<f64> {
        match self.0 {
            Unrolled::Flat(_) => None,
            Unrolled::Cylinder { radius, .. } => Some(TAU * radius),
            Unrolled::Cone { start, sin, .. } => Some(TAU * start * sin),
        }
    }
}

impl Solid {
    /// Finds the face at a place and lays the plane of a drawing onto it
    ///
    /// `at` may lie up to 0.1 mm from the surface. `up` is the direction on the surface where the y
    /// axis of the drawing points, or as near to it as the surface allows. Works on flat,
    /// cylindrical and conical faces, outside of a part and in a hole. On a part from a file it looks
    /// for the surface first, as [`Solid::with_surfaces_found`] does
    pub fn skin_at(&self, at: V3, up: Direction) -> Result<Skin, SkinError> {
        let near = self.skin_triangles(at)?;
        let known = self.known_at(&near);
        let s = known.as_ref().unwrap_or(self);
        let face = s.skin_face(at, &near)?;
        Unrolled::new(s.faces().surfaces[face], at, up).map(Skin)
    }

    /// The solid with the surfaces of its file found, if that tells what lies at a place
    fn known_at(&self, near: &[Triangle]) -> Option<Self> {
        if !near.iter().any(|&t| self.is_unknown(t)) {
            return None;
        }
        let known = self.with_surfaces_known(self.rounding());
        (!near.iter().any(|&t| known.is_unknown(t))).then_some(known)
    }

    /// The triangles at a place, which may lie up to 0.1 mm from them. At least one
    fn skin_triangles(&self, at: V3) -> Result<Vec<Triangle>, SkinError> {
        let gap = |t: Triangle| point_triangle_gap2(at, self.triangle(t)).sqrt();
        let gaps: Vec<(Triangle, f64)> = self.triangles().map(|t| (t, gap(t))).collect();
        let nearest = gaps.iter().fold(f64::INFINITY, |least, g| least.min(g.1));
        let is_near = nearest <= PICK;
        if !is_near {
            return Err(SkinErrorKind::OffSurface.at(at));
        }
        let near = gaps.iter().filter(|g| g.1 <= nearest + LEVEL);
        Ok(near.map(|&(t, _)| t).collect())
    }

    /// The face of the triangles at a place
    fn skin_face(&self, at: V3, near: &[Triangle]) -> Result<FaceNumber, SkinError> {
        let of = &self.faces().of;
        let face = of[near[0]];
        // flat faces that go on in one plane are as good as one
        if near
            .iter()
            .any(|&t| of[t] != face && !self.goes_on(face, t))
        {
            return Err(SkinErrorKind::OnEdge.at(at));
        }
        Ok(face)
    }

    /// Whether a triangle lies in the plane of a flat face and looks the same way
    fn goes_on(&self, face: FaceNumber, t: Triangle) -> bool {
        let Surface::Flat { through, outward } = self.faces().surfaces[face] else {
            return false;
        };
        let n = outward.vector();
        self.triangle(t)
            .iter()
            .all(|&p| (p - through).dot(n).abs() <= LEVEL)
            && self.normal(t).dot(n) > 0.0
    }
}
