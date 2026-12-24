//! What is wrong with a joint that was made

use std::fmt;

use crate::error::ShapeError;
use crate::motion::MotionError;

/// Why the check of a joint failed
#[derive(Clone, Debug, PartialEq)]
pub enum JointFault {
    /// A part slips out along the hold with this number
    Slips {
        /// Counts from 0
        hold: usize,
    },
    /// The parts meet or come too close as they move, or that could not be checked
    Motion(MotionError),
}

impl From<MotionError> for JointFault {
    fn from(e: MotionError) -> Self {
        Self::Motion(e)
    }
}

impl From<ShapeError> for JointFault {
    fn from(e: ShapeError) -> Self {
        Self::Motion(e.into())
    }
}

impl fmt::Display for JointFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Slips { hold } => write!(f, "nothing stops the part along hold {hold}"),
            Self::Motion(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for JointFault {}
