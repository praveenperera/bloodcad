//! Why a part cannot be stretched

use std::fmt;

use crate::budget::Limit;
use crate::error::{Place, ShapeError, ShapeErrorKind};
use crate::inspect_error::{InspectError, InspectErrorKind};
use crate::topology::short::Short;
use crate::vector::V3;

/// Why a part cannot be stretched, and where, if that is known
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StretchError {
    /// What is wrong
    pub kind: StretchErrorKind,
    /// The place that shows it
    pub place: Option<V3>,
}

/// What is wrong with a stretch
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StretchErrorKind {
    /// A distance that is not a number, beyond [`REACH`](crate::REACH) or not above 0.00002 mm
    BadSize,
    /// The plane has no material on one of its sides, or passes between two bodies
    Missed,
    /// A wall leans, bends or ends where the part has to run straight
    NotStraight,
    /// The chosen face is not flat, or there are several
    NotFlat,
    /// The straight piece behind the face is shorter than what has to go away
    TooLarge {
        /// The longest distance that can go away, in mm. More than 0.00002, so that much works
        most: f64,
    },
    /// Nobody knows the faces of the part, as those of one from a file
    Faces(InspectErrorKind),
    /// The engine refused a shape on the way, or the face is one of another solid
    Shape(ShapeErrorKind),
}

impl StretchErrorKind {
    pub(super) fn at(self, place: V3) -> StretchError {
        StretchError {
            kind: self,
            place: Some(place),
        }
    }
}

impl From<StretchErrorKind> for StretchError {
    fn from(kind: StretchErrorKind) -> Self {
        Self { kind, place: None }
    }
}

impl From<Limit> for StretchError {
    fn from(limit: Limit) -> Self {
        ShapeError::from(limit).into()
    }
}

impl From<ShapeError> for StretchError {
    fn from(e: ShapeError) -> Self {
        let place = match e.place {
            Some(Place::Space(p)) => Some(p),
            Some(Place::Sketch(_)) | None => None,
        };
        Self {
            kind: StretchErrorKind::Shape(e.kind),
            place,
        }
    }
}

impl From<InspectError> for StretchError {
    fn from(e: InspectError) -> Self {
        Self {
            kind: match e.kind {
                InspectErrorKind::Shape(kind) => StretchErrorKind::Shape(kind),
                kind => StretchErrorKind::Faces(kind),
            },
            place: e.place,
        }
    }
}

impl fmt::Display for StretchErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::BadSize => {
                "the distance has to be a number above 0.00002 mm or below its negative"
            }
            Self::Missed => "the plane has no material on one side, or passes between two bodies",
            Self::NotStraight => "a wall leans, bends or ends where the part has to run straight",
            Self::NotFlat => "the chosen face is not flat, or there are several",
            Self::TooLarge { most } => {
                return write!(
                    f,
                    "only {} mm can go away where the part runs straight",
                    Short(*most)
                );
            }
            Self::Faces(kind) => return kind.fmt(f),
            Self::Shape(kind) => return kind.fmt(f),
        })
    }
}

impl fmt::Display for StretchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.kind.fmt(f)?;
        match self.place {
            Some(V3 { x, y, z }) => write!(f, ", near ({x}, {y}, {z})"),
            None => Ok(()),
        }
    }
}

impl std::error::Error for StretchError {}
