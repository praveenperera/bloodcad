//! Places on faces that unroll into a plane like paper, and what is drawn there
//!
//! A flat face, a cylinder and a cone keep all lengths and angles when they unroll. No plane fits
//! other faces

pub(crate) mod ball;
mod base;
mod outline;
mod span;
pub(crate) mod turned;
mod unrolled;

use std::f64::consts::TAU;
use std::fmt;

use crate::affine::Affine2;
use crate::error::{Place, ShapeError, ShapeErrorKind};
use crate::faces::FaceNumber;
use crate::gap::point_triangle_gap2;
use crate::ids::Triangle;
use crate::plane::{Axis, Direction, Plane};
use crate::solid::Solid;
use crate::surface::Surface;
use crate::tolerance::LEVEL;
use crate::trig::{atan2, hypot, sin_cos, sin_cos_degrees};
use crate::vector::{V2, V3, v2};

use ball::Ball;
pub(crate) use base::Base;
pub use outline::FaceOutline;
pub(crate) use span::Span;
use turned::Turned;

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
pub(crate) const PICK: f64 = 0.1;

/// The least distance of a place from the axis that its face turns around, in mm
pub(crate) const LEAST_RADIUS: f64 = 0.01;

/// A place on a flat or a turned face where a flat drawing is laid
///
/// The origin of the drawing lies at the place and its y direction points up. The drawing bends with
/// a cylinder or a cone like a sheet of paper, so lengths and angles on the surface are those of
/// the drawing. No sheet fits other faces. On a ball each point keeps its distance and its
/// direction from the place, and lines across get shorter. On a barrel, a ring or a vase lengths
/// along the axis and on the circle through the place are true, and other circles are longer or
/// shorter
#[derive(Clone, Debug, PartialEq)]
pub struct Skin {
    pub(crate) base: Base,
    /// How far the facets of the face can lie from its surface
    pub(crate) sag: f64,
    pub(crate) wide: Option<Wide>,
}

/// The surface of a skin together with the faces that go on smoothly beyond its ends
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Wide {
    pub(crate) shape: Box<Turned>,
    /// How far the facets of all these faces can lie from it
    pub(crate) sag: f64,
}

/// The surface of a face that unrolls
///
/// `side` is 1 for a boss and -1 for a hole. `out` points from the axis to the place, and `around`
/// is the way that a turn by a positive angle moves the place. `turn` leads from the drawing to the
/// surface with its straight lines upright
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Unrolled {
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
pub(crate) struct Spot {
    pub(crate) sweep: f64,
    pub(crate) along: f64,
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
pub(crate) fn cone_line(sweep: f64, sin: f64) -> V2 {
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
    pub(crate) fn place(&self, s: Spot, height: f64) -> V3 {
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

/// The point of a side that lies nearest to the origin
pub(crate) fn segment_near(p: V2, q: V2) -> V2 {
    let along = q - p;
    let has_length = along.dot(along) > 0.0;
    // a curve that ends where it starts has no side between its ends
    if !has_length {
        return p;
    }
    p + along * (-p.dot(along) / along.dot(along)).clamp(0.0, 1.0)
}

impl Skin {
    /// The place in space where a point of the drawing lies, at a height over the surface
    pub fn place(&self, p: V2, height: f64) -> V3 {
        self.base.over(p, height)
    }

    /// The point of the drawing for a place in space, straight under it on the surface
    ///
    /// Around an axis it is less than half a turn from the origin of the drawing
    pub fn point(&self, p: V3) -> V2 {
        match &self.base {
            Base::Unrolls(k) => k.drawn(k.spot_of(p)),
            Base::Ball(ball) => ball.drawn(p),
            Base::Turned(k) => {
                let arm = p - k.through;
                let sweep = atan2(arm.dot(k.around), arm.dot(k.out));
                turned_back(v2(sweep * k.radius, k.nearest(k.seen(p)).s), k.turn)
            }
        }
    }

    /// The length of one turn around the part at the origin of the drawing. `None` on a flat face
    /// and on a ball
    ///
    /// A drawing that runs around the part has to be shorter
    pub fn turn_length(&self) -> Option<f64> {
        match &self.base {
            Base::Unrolls(Unrolled::Flat(_)) | Base::Ball(_) => None,
            Base::Unrolls(Unrolled::Cylinder { radius, .. }) => Some(TAU * radius),
            Base::Unrolls(Unrolled::Cone { start, sin, .. }) => Some(TAU * start * sin),
            Base::Turned(k) => Some(TAU * k.radius),
        }
    }

    /// The radius of the base line that keeps a line of text level around a cone
    ///
    /// A straight line on an unrolled cone climbs away from the edge of the part, and a bent one
    /// follows it. `None` on other faces, and where the text does not stand upright on the cone
    pub fn bend(&self) -> Option<f64> {
        let Base::Unrolls(Unrolled::Cone { start, turn, .. }) = &self.base else {
            return None;
        };
        let is_upright = turn.y.x.abs() <= 1e-9;
        is_upright.then_some(if turn.y.y > 0.0 { *start } else { -start })
    }

    /// The skin for what goes from one place along the curve of a turned face to another. Beyond
    /// the ends of the face it is that of its smooth neighbors too
    pub(crate) fn reaching(&self, reach: Span) -> Self {
        match &self.wide {
            Some(w)
                if reach.low < w.shape.own.low - LEVEL || reach.high > w.shape.own.high + LEVEL =>
            {
                Self {
                    base: Base::Turned(w.shape.clone()),
                    sag: w.sag,
                    wide: None,
                }
            }
            _ => self.clone(),
        }
    }

    /// The smooth neighbors that a drawing can go on to. A cone unrolls and a ball shrinks a
    /// drawing in their own ways, which do not go on beyond them
    pub(crate) fn neighbors(&self) -> Option<&Wide> {
        let ends_here = matches!(
            self.base,
            Base::Ball(_) | Base::Unrolls(Unrolled::Cone { .. })
        );
        self.wide.as_ref().filter(|_| !ends_here)
    }
}

impl Solid {
    /// Finds the face at a place and lays the plane of a drawing onto it
    ///
    /// `at` may lie up to 0.1 mm from the surface. `up` is the direction on the surface where the y
    /// axis of the drawing points, or as near to it as the surface allows. Works on flat,
    /// cylindrical, conical and spherical faces and on all others that [`revolve`](crate::revolve)
    /// makes, outside of a part and in a hole. On a part from a file it looks for the surface first, as
    /// [`with_surfaces_found`](Self::with_surfaces_found) does. The skin fits the part and all parts
    /// made from it
    pub fn skin_at(&self, at: V3, up: Direction) -> Result<Skin, SkinError> {
        if let Some(known) = self.known_at(at)? {
            return known.skin_at(at, up);
        }
        let face = self.skin_face(at)?;
        let base = self.skin_base(face, at, up)?;
        // a triangle between points of the surface sags by the turn between them
        let sag = self.sag_of(|f| f == face, |t| base.sag(t));
        Ok(Skin {
            sag,
            wide: self.wide_skin(face, at, up),
            base,
        })
    }

    fn skin_base(&self, face: FaceNumber, at: V3, up: Direction) -> Result<Base, SkinError> {
        match self.faces().surfaces[face] {
            Surface::Sphere {
                center,
                radius,
                hollow,
            } => Ball::new(center, radius, hollow, at, up).map(Base::Ball),
            Surface::Torus { axis, .. } | Surface::Turned { axis, .. } => {
                let (shape, _) = self.turned_at(face, axis, at, up)?;
                Ok(Base::Turned(Box::new(shape)))
            }
            surface => Unrolled::new(surface, at, up).map(Base::Unrolls),
        }
    }

    /// The most that the facets of some faces lie off their surface
    pub(crate) fn sag_of(
        &self,
        takes: impl Fn(FaceNumber) -> bool,
        sag: impl Fn([V3; 3]) -> f64,
    ) -> f64 {
        self.triangles()
            .filter(|&t| takes(self.faces().of[t]))
            .fold(0.0, |most, t| most.max(sag(self.triangle(t))))
    }

    /// The axis that a face runs around. A ball takes the one that the upright direction runs along
    pub(crate) fn skin_axis(&self, face: FaceNumber, up: Direction) -> Option<Axis> {
        match self.faces().surfaces[face] {
            Surface::Cylinder { axis, .. }
            | Surface::Cone { axis, .. }
            | Surface::Torus { axis, .. }
            | Surface::Turned { axis, .. } => Some(axis),
            Surface::Sphere { center, .. } => Some(Axis {
                through: center,
                direction: up,
            }),
            Surface::Flat { .. } | Surface::Free | Surface::Unknown { .. } => None,
        }
    }

    /// The surface with its smooth neighbors, if it has any
    fn wide_skin(&self, face: FaceNumber, at: V3, up: Direction) -> Option<Wide> {
        let axis = self.skin_axis(face, up)?;
        let (shape, faces) = self.turned_at(face, axis, at, up).ok()?;
        let has_neighbors = faces.iter().filter(|&&f| f).count() > 1;
        has_neighbors.then(|| Wide {
            sag: self.sag_of(|f| faces[f], |t| shape.sag(t)),
            shape: Box::new(shape),
        })
    }

    /// The solid with the surfaces of its file found, if nobody recorded what lies at a place and that
    /// tells it
    pub(crate) fn known_at(&self, at: V3) -> Result<Option<Self>, SkinError> {
        let near = self.skin_triangles(at)?;
        if !near.iter().any(|&t| self.is_unknown(t)) {
            return Ok(None);
        }
        let known = self
            .with_surfaces_known(self.rounding())
            .map_err(|limit| SkinError::of(limit.into(), at))?;
        Ok((!near.iter().any(|&t| known.is_unknown(t))).then_some(known))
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

    /// The face at a place, which may lie up to 0.1 mm from it
    pub(crate) fn skin_face(&self, at: V3) -> Result<FaceNumber, SkinError> {
        let near = self.skin_triangles(at)?;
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
