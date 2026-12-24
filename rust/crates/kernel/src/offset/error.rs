//! Why a wall or an offset cannot be built from the old faces

use std::fmt;

use crate::budget::Limit;
use crate::error::{ShapeError, ShapeErrorKind};
use crate::vector::V3;

/// Why there is no wall, plate or offset
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OffsetError {
    /// The engine refused a shape on the way
    Shape(ShapeError),
    /// A thickness or distance that is not a usable number
    BadSize,
    /// There is no face to work on
    NoFaces,
    /// The wall, plate or move is too large for the faces around it
    TooLarge,
    /// An edge at which the pieces beside it meet badly
    BadEdge,
    /// The faces around this corner do not meet in a point once they have moved
    PartedCorner(V3),
    /// No exact wall or offset of this size could be built from the old faces, although there may
    /// be room for one
    NoExactWall(NoExactWall),
}

/// A wall or an offset that the old faces do not give, and what can still build it
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoExactWall {
    /// What is wrong with the exact one
    pub why: WallTrouble,
    /// What builds it on a grid. It says how far off the result is, and fails with
    /// [`TooThin`](crate::FieldErrorKind::TooThin) where such a wall would close the part or an
    /// opening
    pub instead: GridWall,
}

/// Why there is no exact wall or offset
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WallTrouble {
    /// The faces around a place bend too sharply for the wall or have too narrow facets
    Uneven {
        /// The place
        place: V3,
        /// How much too thick the wall would be there in mm, or too thin below zero
        by: f64,
    },
    /// The wall would come out beside an open face at this place
    Beyond {
        /// The place
        place: V3,
    },
    /// The pieces over the single faces do not join to one, or that would take minutes
    Apart,
}

/// What builds a wall or an offset on a grid, with its size in mm
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GridWall {
    /// [`Solid::any_shell`](crate::Solid::any_shell)
    Shell(f64),
    /// [`Solid::any_hollow`](crate::Solid::any_hollow)
    Hollow(f64),
    /// [`Solid::any_shell_around`](crate::Solid::any_shell_around)
    ShellAround(f64),
    /// [`Solid::any_offset`](crate::Solid::any_offset)
    Offset(f64),
    /// No grid is fine enough either, as the part is too large for so thin a wall, or the wall is
    /// thinner than two of the smallest cells, 0.02 mm
    Thicker,
}

impl OffsetError {
    /// Whether the pieces of a layer do not fit together, which another overlap can cure
    pub(super) fn is_tangled(self) -> bool {
        matches!(self, Self::Shape(e) if e.kind == ShapeErrorKind::Tangled)
    }
}

impl From<Limit> for OffsetError {
    fn from(limit: Limit) -> Self {
        ShapeError::from(limit).into()
    }
}

impl From<ShapeError> for OffsetError {
    fn from(e: ShapeError) -> Self {
        Self::Shape(e)
    }
}

impl fmt::Display for OffsetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::Shape(e) => return e.fmt(f),
            Self::BadSize => "a thickness or distance is not a number, or too small or too large",
            Self::NoFaces => "there is no face to work on",
            Self::TooLarge => "it is too large for the faces around it",
            Self::BadEdge => "the faces beside an edge meet badly for this thickness",
            Self::PartedCorner(V3 { x, y, z }) => {
                return write!(
                    f,
                    "the faces around the corner at ({x}, {y}, {z}) do not meet in a point once they have moved"
                );
            }
            Self::NoExactWall(NoExactWall { why, instead }) => {
                return write!(f, "{why}. Use {instead}");
            }
        };
        f.write_str(text)
    }
}

impl std::error::Error for OffsetError {}

impl fmt::Display for WallTrouble {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Uneven {
                place: V3 { x, y, z },
                by,
            } => {
                let (far, how) = (by.abs(), if *by > 0.0 { "thick" } else { "thin" });
                write!(
                    f,
                    "the wall would be {far:.3} mm too {how} at ({x}, {y}, {z})"
                )
            }
            Self::Beyond {
                place: V3 { x, y, z },
            } => {
                write!(
                    f,
                    "the wall would come out beside an open face at ({x}, {y}, {z})"
                )
            }
            Self::Apart => f.write_str("the pieces over the single faces do not join to one wall"),
        }
    }
}

impl fmt::Display for GridWall {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (what, size) = match self {
            Self::Shell(size) => ("a shell", size),
            Self::Hollow(size) => ("a hollow", size),
            Self::ShellAround(size) => ("a shell around the part", size),
            Self::Offset(by) => ("an offset", by),
            Self::Thicker => {
                return f.write_str(
                    "a thicker wall or a part in pieces, as no grid is fine enough either",
                );
            }
        };
        write!(f, "{what} of {size} mm from a grid")
    }
}
