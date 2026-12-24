//! Why a selection or a measurement has no answer

use std::fmt;

use crate::budget::Limit;
use crate::error::{Place, ShapeError, ShapeErrorKind};
use crate::vector::V3;

/// Why a question about a solid has no answer, and where, if that is known
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InspectError {
    /// What is wrong
    pub kind: InspectErrorKind,
    /// The place that shows it
    pub place: Option<V3>,
}

/// What is wrong with a question about a solid
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InspectErrorKind {
    /// No face, edge, corner or place fits the request
    NotFound,
    /// More than one fits, or several are equally near, where exactly one was asked for
    Several,
    /// A face, edge or corner of another solid, or of the same solid grouped in another way
    Foreign,
    /// A length, area, angle or place that is not a number, negative or out of range
    BadNumber,
    /// A question that only a flat face can answer
    NotFlat,
    /// A list without anything in it
    Empty,
    /// A face whose curvature is not known, such as a free one or the tip of a cone
    UnknownCurve,
    /// A name that the solid does not have, or a part that the feature does not have
    NoSuchName,
    /// Triangles that nobody recorded a surface for, as from a file
    Unrecorded,
    /// A step on the way to the answer went wrong, or the budget of the run is used up
    Shape(ShapeErrorKind),
}

impl InspectErrorKind {
    /// The error at a place
    pub(crate) fn at(self, place: V3) -> InspectError {
        InspectError {
            kind: self,
            place: Some(place),
        }
    }
}

impl From<InspectErrorKind> for InspectError {
    fn from(kind: InspectErrorKind) -> Self {
        Self { kind, place: None }
    }
}

impl From<Limit> for InspectError {
    fn from(limit: Limit) -> Self {
        ShapeError::from(limit).into()
    }
}

impl From<ShapeError> for InspectError {
    fn from(e: ShapeError) -> Self {
        let place = match e.place {
            Some(Place::Space(p)) => Some(p),
            Some(Place::Sketch(_)) | None => None,
        };
        Self {
            kind: InspectErrorKind::Shape(e.kind),
            place,
        }
    }
}

impl fmt::Display for InspectErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotFound => "nothing fits",
            Self::Several => "more than one fits, or several are equally near",
            Self::Foreign => "a face, edge or corner belongs to another solid",
            Self::BadNumber => "a size, angle or place is negative, too large or not a number",
            Self::NotFlat => "only a flat face can answer this",
            Self::Empty => "the list has nothing in it",
            Self::UnknownCurve => "nobody knows how the face bends there",
            Self::NoSuchName => "the solid has no such name",
            Self::Unrecorded => "nobody recorded the surfaces of some triangles",
            Self::Shape(kind) => return kind.fmt(f),
        })
    }
}

impl fmt::Display for InspectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.kind.fmt(f)?;
        self.place
            .map_or(Ok(()), |p| write!(f, ", near ({}, {}, {})", p.x, p.y, p.z))
    }
}

impl std::error::Error for InspectError {}
