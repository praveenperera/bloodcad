//! What can go wrong in a run

use kernel::ShapeError;
use std::fmt::{Debug, Display, Formatter};

/// A run that ended without a result
pub enum Error {
    Io(std::io::Error),
    Short,
    UnknownTag(u64),
    Usage,
    Shape(ShapeError),
}

const USAGE: &str = "usage: trial pairs|chains CASES RESULTS [all] | trial proofs RESULTS VERDICTS | trial cuts one|all|joined PART TOOLS COUNT [RESULT]";

impl Display for Error {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(e) => write!(f, "{e}"),
            Error::Short => write!(f, "the file ends too early"),
            Error::UnknownTag(tag) => write!(f, "unknown tag {tag}"),
            Error::Usage => write!(f, "{USAGE}"),
            Error::Shape(e) => write!(f, "no solid: {e:?}"),
        }
    }
}

impl Debug for Error {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        Display::fmt(self, f)
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Error {
        Error::Io(e)
    }
}

impl From<ShapeError> for Error {
    fn from(e: ShapeError) -> Error {
        Error::Shape(e)
    }
}
