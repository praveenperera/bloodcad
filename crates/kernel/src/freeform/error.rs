//! Why a free surface cannot be built, or cannot become a solid

use std::fmt;

use crate::budget::Limit;
use crate::error::{Place, ShapeError, ShapeErrorKind};
use crate::vector::V3;
use crate::works::{AtLeast, AtMost};

/// The part of a bend that a wall can take up and still stay apart from itself
pub const MOST_OF_BEND: f64 = 0.998;

/// Why the engine refuses a free surface or a solid from one, and where, if that is known
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FreeformError {
    /// What is wrong
    pub kind: FreeformErrorKind,
    /// The place that shows it
    pub place: Option<V3>,
}

/// What is wrong with a free surface, a loft, a patch or a wall along one
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FreeformErrorKind {
    /// The core refused a coordinate, a tolerance or an outline
    Shape(ShapeErrorKind),
    /// Rows of different lengths, fewer than 2 rows or columns, or fewer than 3 points in a ring
    Uneven,
    /// A row or a column whose points all lie on those of the next one
    Doubled,
    /// More points or triangles than one surface may have
    TooFine,
    /// A degree outside 1 to 9, or fewer control points than one more than the degree
    BadDegree,
    /// Knots that fall, that repeat more often than the degree, or a wrong number of them
    BadKnots,
    /// A weight that is not above zero
    BadWeight,
    /// A thickness or distance that is not a length
    BadSize,
    /// The surface has no clear side here, because the points around it lie on one line or fold back
    Pinched,
    /// The surface has a sharp edge here, where a wall has no direction of its own
    Creased,
    /// The surface bends more tightly here than the wall allows
    TooThick {
        /// The radius of the bend in mm. On that side of the surface the wall may take up
        /// [`MOST_OF_BEND`] of it
        radius: f64,
    },
    /// The surface or its wall runs into itself here
    Crosses,
    /// The surface stands upright or hangs over here, seen from the plane that the block goes down
    /// to
    Overhang,
    /// The surface reaches the plane or the far side of it here
    BelowFloor,
    /// Seen from the plane, the surface lies over itself, like a ramp that winds up
    Overlaps,
    /// This point of a patch lies outside of its loop, seen square to its mean plane
    Outside,
    /// This point of a patch lies above another one or above the loop, seen square to its mean plane
    Crowded,
    /// The direction that a neighbor of a patch gives here is not square to the loop, or a guide of
    /// a loft does not end level at the top of a dome
    Askew,
    /// A guide of a loft does not touch an outline or a tip here, or two guides that touch every
    /// outline in the same places part here
    Astray,
    /// A smooth loft swells, dips or swings past its outlines here. Add an outline there, give a
    /// direction at the end, or allow it with `bulge`
    Bulges {
        /// How far past, in mm
        by: f64,
    },
    /// The surface is no closed one, and an open end of it is not flat, or an outline is open where
    /// the others are closed
    NotClosed,
}

impl FreeformErrorKind {
    /// The error at a place
    pub(crate) fn at(self, place: V3) -> FreeformError {
        FreeformError {
            kind: self,
            place: Some(place),
        }
    }
}

impl From<FreeformErrorKind> for FreeformError {
    fn from(kind: FreeformErrorKind) -> Self {
        Self { kind, place: None }
    }
}

impl From<Limit> for FreeformError {
    fn from(limit: Limit) -> Self {
        ShapeError::from(limit).into()
    }
}

impl From<ShapeError> for FreeformError {
    fn from(e: ShapeError) -> Self {
        let place = match e.place {
            Some(Place::Space(p)) => Some(p),
            // the sketch is one that the caller never sees
            Some(Place::Sketch(_)) | None => None,
        };
        let kind = match e.kind {
            ShapeErrorKind::TooFine => FreeformErrorKind::TooFine,
            kind => FreeformErrorKind::Shape(kind),
        };
        Self { kind, place }
    }
}

impl From<ShapeErrorKind> for FreeformError {
    fn from(kind: ShapeErrorKind) -> Self {
        ShapeError::from(kind).into()
    }
}

impl fmt::Display for FreeformErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::Shape(e) => return e.fmt(f),
            Self::Uneven => "the rows have different lengths, or there are too few of them",
            Self::Doubled => "a row or a column lies on the next one",
            Self::TooFine => "the surface needs more points or triangles than one may have",
            Self::BadDegree => {
                "a degree goes from 1 to 9 and needs one more control point than its number"
            }
            Self::BadKnots => {
                "knots never fall, repeat no more often than the degree and have a fixed number"
            }
            Self::BadWeight => "a weight is not above zero",
            Self::BadSize => "a thickness or distance is not a length",
            Self::Pinched => "the surface has no clear side, because it folds back or is a line",
            Self::Creased => "the surface has a sharp edge, where a wall has no direction",
            Self::TooThick { radius } => {
                return write!(
                    f,
                    "the surface bends too tightly for the wall, which may be {} mm thick on that side",
                    AtMost(MOST_OF_BEND * radius)
                );
            }
            Self::Crosses => "the surface or its wall runs into itself",
            Self::Overhang => "the surface stands upright or hangs over",
            Self::BelowFloor => "the surface reaches the plane that the block goes down to",
            Self::Overlaps => "the surface lies over itself, seen from the plane",
            Self::Outside => "a point of the patch lies outside of its loop",
            Self::Crowded => "a point of the patch lies above another one or above the loop",
            Self::Askew => "the direction does not fit to the loop or to the level top",
            Self::Astray => "a guide does not touch an outline, or parts from another one",
            Self::Bulges { by } => {
                return write!(f, "the loft goes {} mm past its outlines", AtLeast(*by));
            }
            Self::NotClosed => "the surface is open, and its end is not flat",
        };
        f.write_str(text)
    }
}

impl fmt::Display for FreeformError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.kind.fmt(f)?;
        match self.place {
            Some(p) => write!(f, ", near ({}, {}, {})", p.x, p.y, p.z),
            None => Ok(()),
        }
    }
}

impl std::error::Error for FreeformError {}
