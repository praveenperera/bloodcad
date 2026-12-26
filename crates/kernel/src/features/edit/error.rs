//! Why an edit of a finished part fails

use std::fmt;

use crate::edge::EdgeError;
use crate::error::{Place, ShapeError, ShapeErrorKind};
use crate::heal::RemoveError;
use crate::inspect_error::{InspectError, InspectErrorKind};
use crate::offset::OffsetError;
use crate::vector::V3;

/// Why faces cannot move, or a feature cannot get another size, place or edge
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EditError {
    /// The engine refused a shape on the way, or the faces are those of another solid
    Shape(ShapeError),
    /// The faces of the solid are not known, the feature is one of another solid, or a place lies
    /// between two faces
    Inspect(InspectError),
    /// A distance or size that is zero or not a usable number
    BadSize,
    /// This kind of feature does not have what should change: a round has no diameter and no place
    /// of its own, and a hole has only the edge that a countersink made
    OtherKind,
    /// The face at this place is neither flat nor the wall of a cylinder
    NotFlat(V3),
    /// The faces around this corner go different ways, so they do not meet there anymore
    Parted(V3),
    /// Every face would only slide in itself
    Unchanged,
    /// A face near this place would vanish, turn over, or fall to a mean width (`2 * area / border`)
    /// of 0.01 mm or less
    TooLarge(V3),
    /// What moves would run into another face at this place, or come out of the part there, as a
    /// blind hole does that gets deeper than its plate
    RunsInto(V3),
    /// The hole meets something else at this place than it did before: another face at one of its
    /// ends, another hole, or open air beside its wall
    MeetsOther(V3),
    /// The edge at this place goes on as one of another face, which would change too
    SharedEdge(V3),
    /// The faces beside the old edge do not close without it
    Remove(RemoveError),
    /// The new round or chamfer does not fit on the edge
    Edge(EdgeError),
}

impl From<ShapeError> for EditError {
    fn from(e: ShapeError) -> Self {
        Self::Shape(e)
    }
}

impl From<InspectError> for EditError {
    fn from(e: InspectError) -> Self {
        match e.kind {
            InspectErrorKind::Shape(kind) => Self::Shape(ShapeError {
                kind,
                place: e.place.map(Place::Space),
            }),
            _ => Self::Inspect(e),
        }
    }
}

impl From<RemoveError> for EditError {
    fn from(e: RemoveError) -> Self {
        match e {
            RemoveError::Shape(e) => Self::Shape(e),
            RemoveError::Inspect(e) => e.into(),
            RemoveError::Everything | RemoveError::NoEdge(_) => Self::Remove(e),
        }
    }
}

impl From<EdgeError> for EditError {
    fn from(e: EdgeError) -> Self {
        Self::Edge(e)
    }
}

impl EditError {
    /// Why faces cannot move with the strips beside them
    pub(super) fn of_strips(e: RemoveError) -> Self {
        match e {
            RemoveError::NoEdge(p) => Self::Parted(p),
            _ => e.into(),
        }
    }

    /// What stopped the new planes of the faces from meeting, near a place that moved
    pub(super) fn of_planes(e: OffsetError, near: V3) -> Self {
        match e {
            // faces that did not cross before do so only where one of them went through another
            OffsetError::Shape(ShapeError {
                kind: ShapeErrorKind::Tangled,
                place,
            }) => Self::RunsInto(match place {
                Some(Place::Space(p)) => p,
                _ => near,
            }),
            OffsetError::Shape(e) => Self::Shape(e),
            OffsetError::PartedCorner(p) => Self::Parted(p),
            OffsetError::BadSize
            | OffsetError::NoFaces
            | OffsetError::TooLarge
            | OffsetError::BadEdge
            | OffsetError::NoExactWall(_) => Self::TooLarge(near),
        }
    }
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (text, V3 { x, y, z }) = match self {
            Self::Shape(e) => return e.fmt(f),
            Self::Inspect(e) => return e.fmt(f),
            Self::Remove(e) => return e.fmt(f),
            Self::Edge(e) => return e.fmt(f),
            Self::BadSize => {
                return f.write_str("a distance or size is zero or not a usable number");
            }
            Self::OtherKind => {
                return f.write_str("this kind of feature does not have what should change");
            }
            Self::Unchanged => return f.write_str("every face would only slide in itself"),
            Self::NotFlat(p) => ("the face is neither flat nor the wall of a cylinder", p),
            Self::Parted(p) => (
                "the faces around a corner go different ways and do not meet anymore",
                p,
            ),
            Self::RunsInto(p) => (
                "what moves would run into another face or come out of the part",
                p,
            ),
            Self::TooLarge(p) => ("a face would vanish or run into another one", p),
            Self::MeetsOther(p) => (
                "the hole would start, end or run in something else than before",
                p,
            ),
            Self::SharedEdge(p) => (
                "the edge goes on as one of another face, which would change too",
                p,
            ),
        };
        write!(f, "{text}, near ({x}, {y}, {z})")
    }
}

impl std::error::Error for EditError {}
