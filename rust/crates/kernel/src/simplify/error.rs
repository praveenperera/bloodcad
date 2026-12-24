//! Why a solid could not get fewer triangles

use std::error::Error;
use std::fmt::{self, Display, Formatter};

use crate::error::{Place, ShapeError, ShapeErrorKind};
use crate::vector::V3;

/// Why [`Solid::with_fewer_triangles`](crate::Solid::with_fewer_triangles) failed, and where
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SimplifyError {
    /// The reason
    pub kind: SimplifyErrorKind,
    /// Where the solid shows it, if it does at one place
    pub place: Option<V3>,
}

/// The reasons why a solid cannot get fewer triangles
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SimplifyErrorKind {
    /// A distance outside 0.0001 to 10 mm
    BadDistance,
    /// An angle outside 1 to 90 degrees
    BadAngle,
    /// A solid whose surface passes through itself already
    Tangled,
    /// A distance or a clean surface that could not be shown even with the hard places left alone
    Unproven,
    /// The budget of the run is used up
    Shape(ShapeErrorKind),
}

impl SimplifyErrorKind {
    /// The error at a place
    pub(super) fn at(self, place: V3) -> SimplifyError {
        SimplifyError {
            kind: self,
            place: Some(place),
        }
    }
}

impl From<SimplifyErrorKind> for SimplifyError {
    fn from(kind: SimplifyErrorKind) -> Self {
        Self { kind, place: None }
    }
}

impl From<ShapeError> for SimplifyError {
    fn from(e: ShapeError) -> Self {
        let place = match e.place {
            Some(Place::Space(p)) => Some(p),
            Some(Place::Sketch(_)) | None => None,
        };
        Self {
            kind: SimplifyErrorKind::Shape(e.kind),
            place,
        }
    }
}

impl Display for SimplifyErrorKind {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::BadDistance => "the distance has to be from 0.0001 to 10 mm",
            Self::BadAngle => "the angle of a sharp edge has to be from 1 to 90 degrees",
            Self::Tangled => "the surface passes through itself",
            Self::Unproven => {
                "the distance or a clean surface could not be shown, even with the hard places left \
                 alone"
            }
            Self::Shape(kind) => return kind.fmt(f),
        })
    }
}

impl Display for SimplifyError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        self.kind.fmt(f)?;
        self.place
            .map_or(Ok(()), |p| write!(f, ", near ({}, {}, {})", p.x, p.y, p.z))
    }
}

impl Error for SimplifyError {}
