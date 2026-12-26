//! Why faces cannot go away

use std::fmt;

use crate::budget::Limit;
use crate::error::ShapeError;
use crate::inspect_error::InspectError;
use crate::vector::V3;

/// Why faces cannot go away
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RemoveError {
    /// The engine refused a shape on the way, or the faces are those of another solid
    Shape(ShapeError),
    /// The faces of the solid are not known
    Inspect(InspectError),
    /// All faces were chosen, so nothing would be left
    Everything,
    /// The faces around the opening do not meet near this place on its rim, so nothing closes it
    NoEdge(V3),
}

impl From<Limit> for RemoveError {
    fn from(limit: Limit) -> Self {
        ShapeError::from(limit).into()
    }
}

impl From<ShapeError> for RemoveError {
    fn from(e: ShapeError) -> Self {
        Self::Shape(e)
    }
}

impl From<InspectError> for RemoveError {
    fn from(e: InspectError) -> Self {
        Self::Inspect(e)
    }
}

impl fmt::Display for RemoveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Shape(e) => e.fmt(f),
            Self::Inspect(e) => e.fmt(f),
            Self::Everything => f.write_str("all faces were chosen, so nothing would be left"),
            Self::NoEdge(V3 { x, y, z }) => write!(
                f,
                "the faces around the opening do not meet near ({x}, {y}, {z})"
            ),
        }
    }
}

impl std::error::Error for RemoveError {}
