//! Why a step of building a part was refused

use crate::math::V2;
use crate::solid::ShapeError;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fault {
    Shape(ShapeError),
    /// Nothing is left of a drawing or a text
    Nothing,
    Touching(V2),
    Unclear(V2),
    BadSize,
    TooLarge,
    BadEdge,
    /// No edge or face lies at the point
    Missed,
    /// More than one edge lies at the point
    Several,
    Font(FontError),
    Text(TextError),
    File(FileError),
    /// A branch of the Blood code that the part of this trial never takes
    NotPorted(&'static str),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FontError {
    NotAFont,
    Packed,
    MissingTable,
    Truncated,
    Broken,
    NoCharacterMap,
    StrayGlyph,
    TooDeep,
    TooComplex,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TextError {
    BadSize,
    TooLarge,
    Missing(char),
    Control(char),
    NeedsShaping(char),
    TooLong,
    TooComplex,
}

/// Why a solid cannot go into a file
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FileError {
    Empty,
    TooLarge,
    FlatTriangle,
    FoldedTriangles,
    TouchingSurfaces,
    BadMesh,
    BadName,
    BadPose,
    BadBed,
    Overlap,
}

impl From<ShapeError> for Fault {
    fn from(e: ShapeError) -> Fault {
        Fault::Shape(e)
    }
}
impl From<FontError> for Fault {
    fn from(e: FontError) -> Fault {
        Fault::Font(e)
    }
}
impl From<TextError> for Fault {
    fn from(e: TextError) -> Fault {
        Fault::Text(e)
    }
}
impl From<FileError> for Fault {
    fn from(e: FileError) -> Fault {
        Fault::File(e)
    }
}
