//! What a Boolean says

use bloodcad_kernel::{ShapeError, ShapeErrorKind, Solid};

/// The outcome of a Boolean
#[derive(Clone, Debug)]
pub enum Answer {
    /// What came out
    Solid(Solid),
    /// Nothing is left, which is right for shapes that share nothing
    Nothing,
    /// The kernel gave up on a damaged surface
    Refused(ShapeErrorKind),
}

impl From<Result<Solid, ShapeError>> for Answer {
    fn from(made: Result<Solid, ShapeError>) -> Self {
        match made {
            Ok(s) => Self::Solid(s),
            Err(e) if e.kind == ShapeErrorKind::Nothing => Self::Nothing,
            Err(e) => Self::Refused(e.kind),
        }
    }
}

impl Answer {
    /// The volume, unless there is none to compare
    pub fn volume(&self) -> Option<f64> {
        match self {
            Self::Solid(s) => Some(s.volume()),
            Self::Nothing => Some(0.0),
            Self::Refused(_) => None,
        }
    }

    /// The solid, if there is one
    pub fn solid(&self) -> Option<&Solid> {
        match self {
            Self::Solid(s) => Some(s),
            Self::Nothing | Self::Refused(_) => None,
        }
    }
}
