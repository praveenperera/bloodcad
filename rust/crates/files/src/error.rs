//! Why a file cannot be read, and where

use std::fmt;

use feruscad_kernel::ShapeError;
use thiserror::Error;

/// Where in a file something went wrong
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilePlace {
    /// A line, counted from 1
    Line(usize),
    /// A triangle of a binary file, counted from 0
    Triangle(usize),
    /// An entry of a GLB file, by its list and its place in it, counted from 0
    Entry(GlbList, usize),
}

/// The lists of a GLB file
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(missing_docs, reason = "the names are those of the format")]
pub enum GlbList {
    Buffer,
    View,
    Accessor,
    Material,
    Mesh,
    Node,
    Scene,
}

impl fmt::Display for GlbList {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Buffer => "buffers",
            Self::View => "bufferViews",
            Self::Accessor => "accessors",
            Self::Material => "materials",
            Self::Mesh => "meshes",
            Self::Node => "nodes",
            Self::Scene => "scenes",
        })
    }
}

impl fmt::Display for FilePlace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Line(n) => write!(f, "line {n}"),
            Self::Triangle(n) => write!(f, "triangle {n}"),
            Self::Entry(list, n) => write!(f, "{list}[{n}]"),
        }
    }
}

/// Why a file cannot be read
#[derive(Clone, Debug, PartialEq, Error)]
pub struct ImportError {
    /// What is wrong
    #[source]
    pub kind: ImportErrorKind,
    /// Where it is, if one place is to blame
    pub place: Option<FilePlace>,
    /// The file inside an archive that `place` is in
    pub file: Option<Box<str>>,
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(file) = &self.file {
            write!(f, "{file}: ")?;
        }
        match self.place {
            Some(place) => write!(f, "{place}: {}", self.kind),
            None => self.kind.fmt(f),
        }
    }
}

/// What is wrong with a file
#[derive(Clone, Copy, Debug, PartialEq, Error)]
pub enum ImportErrorKind {
    /// More bytes than a reader accepts
    #[error("the file has {bytes} bytes, and at most {most} are read")]
    TooLong {
        /// How long it is
        bytes: usize,
        /// The most that is read
        most: usize,
    },
    /// More triangles, points, curves or placed objects than a reader accepts
    #[error("the file has more than {most} triangles, points, curves or objects")]
    TooMany {
        /// The most that is read
        most: usize,
    },
    /// Elements or components inside each other beyond a limit
    #[error("the file has more than {most} elements inside each other")]
    TooDeep {
        /// The most that is read
        most: usize,
    },
    /// A file whose size does not match what it says about it, such as a binary STL or GLB file
    /// that was cut short
    #[error("the file has {found} bytes instead of {wanted}")]
    WrongLength {
        /// What the file says
        wanted: u64,
        /// What there is
        found: u64,
    },
    /// The file ends in the middle of something
    #[error("the file ends in the middle of something")]
    Truncated,
    /// A number that is missing, malformed or not finite
    #[error("a number is missing or malformed")]
    BadNumber,
    /// Something that the format does not allow at this place
    #[error("the format does not allow this here")]
    BadSyntax,
    /// A name or number of something that the file does not have
    #[error("this names something that the file does not have")]
    Missing,
    /// A unit that the format does not have
    #[error("the format does not have this unit")]
    BadUnit,
    /// A scale or a transform that takes every shape out of reach
    #[error("the scale is too large, so the shapes would be longer than 1 km")]
    ScaleTooLarge,
    /// Nothing in the file is a shape that the reader knows
    #[error("the file has no shape that the reader knows")]
    Empty,
    /// Geometry that would be lost, as the reader does not know it
    #[error("the reader does not know this geometry, and it would be lost")]
    Unsupported,
    /// Data that is in another file
    #[error("the data is in another file")]
    OtherFile,
    /// Objects that contain themselves
    #[error("an object contains itself")]
    Cycle,
    /// No zip archive, a damaged one, or one with unsafe or doubled names
    #[error("the archive is damaged, or a name in it is doubled or leaves its folder")]
    BadArchive,
    /// An entry of a GLB file whose numbers do not fit each other or the rest of the file
    #[error("the numbers of this entry do not fit each other or the rest of the file")]
    BadEntry,
    /// Triangles that are only there in a packed form, such as Draco or meshopt
    #[error("the triangles are packed, and the reader cannot unpack them")]
    Compressed,
    /// A shape that a skeleton or a blend changes, so its triangles are not what the file shows
    #[error("a skeleton or a blend changes this shape, and only its rest pose is stored")]
    Posed,
    /// Outlines that cross or touch each other
    #[error("two outlines cross or touch each other")]
    OutlinesMeet,
    /// An outline whose ends are apart, where a closed one is needed
    #[error("the ends of an outline are apart")]
    OpenOutline,
    /// Records that name each other so often that reading them would take very long
    #[error("the file names the same records too often to read them all")]
    Repeated,
    /// Triangles or curves that the engine refuses
    #[error("{0}")]
    Shape(ShapeError),
}

impl ImportErrorKind {
    /// The error with the line that it is in
    pub(crate) fn on_line(self, n: usize) -> ImportError {
        self.at(FilePlace::Line(n))
    }

    pub(crate) fn at(self, place: FilePlace) -> ImportError {
        ImportError {
            kind: self,
            place: Some(place),
            file: None,
        }
    }
}

impl ImportError {
    /// The error with the file inside an archive that it is in
    pub(crate) fn in_file(self, file: &str) -> Self {
        Self {
            file: Some(file.into()),
            ..self
        }
    }
}

impl From<ImportErrorKind> for ImportError {
    fn from(kind: ImportErrorKind) -> Self {
        Self {
            kind,
            place: None,
            file: None,
        }
    }
}

impl From<ShapeError> for ImportErrorKind {
    fn from(e: ShapeError) -> Self {
        Self::Shape(e)
    }
}

impl From<ShapeError> for ImportError {
    fn from(e: ShapeError) -> Self {
        ImportErrorKind::Shape(e).into()
    }
}
