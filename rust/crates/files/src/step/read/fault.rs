//! Why a body of a file cannot be read

use bloodcad_kernel::TrimmedError;
use thiserror::Error;

use crate::error::ImportError;

/// Why a body of a STEP file cannot be read
#[derive(Clone, Debug, PartialEq, Error)]
pub enum StepFault {
    /// Faces on a kind of surface that the reader does not know
    #[error("the reader does not know the surface of {faces} faces: {kind}")]
    Surface {
        /// What the file calls it, such as `offset surface`, or several of these
        kind: Box<str>,
        /// How many faces there are
        faces: usize,
    },
    /// An edge along a kind of curve that the reader does not know
    #[error("the reader does not know the curve of an edge: {kind}")]
    Curve {
        /// What the file calls it
        kind: Box<str>,
    },
    /// Surfaces that enclose nothing, or only lines
    #[error("it has only {kind}, which enclose nothing")]
    Loose {
        /// What there is instead, such as `geometric curve set`
        kind: Box<str>,
    },
    /// An edge misses the surface beside it by too much to close the gap
    #[error("an edge lies {gap} mm beside its face")]
    Apart {
        /// How far, in mm
        gap: f64,
    },
    /// A place in the assembly that stretches or mirrors the body
    #[error("the assembly stretches or mirrors it")]
    BadPlace,
    /// Closed surfaces inside each other, where the file does not say which of them is a hollow
    #[error("closed surfaces lie inside each other, and nothing says which of them is a hollow")]
    Nested,
    /// The faces do not make a solid
    #[error("its faces do not make a solid: {0}")]
    Broken(TrimmedError),
    /// Records that are missing or malformed
    #[error("a record of it is damaged: {0}")]
    Damaged(ImportError),
}
