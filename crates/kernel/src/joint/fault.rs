//! What is wrong with a joint that was made

use std::fmt;

use super::{JointError, JointHalf, JointLean, LatchChange};
use crate::budget::Limit;
use crate::error::ShapeError;
use crate::motion::MotionError;
use crate::vector::V3;

/// Why the check of a joint failed
#[derive(Clone, Debug, PartialEq)]
pub enum JointFault {
    /// The halves or the third part cannot be put together, as they meet or come too close on the
    /// way
    Blocked {
        /// The movement in the order of [`Joint::way_in`](super::Joint::way_in), counted from 0. The
        /// third part goes in after all of them
        step: usize,
        /// The gap there in mm, and 0 if they meet
        gap: f64,
        /// The middle between them, in the first half
        place: V3,
    },
    /// The joint does not move freely through its range. With a latch, its arm may be what the
    /// second half meets
    Jams {
        /// Where the drive is then
        value: f64,
        /// The gap there in mm, and 0 if parts meet
        gap: f64,
        /// The middle between them, in the first half
        place: V3,
    },
    /// The second half does not swing and turn freely, as on a ball
    SwingJams {
        /// How the second half stands then
        at: JointLean,
        /// The gap there in mm, and 0 if parts meet
        gap: f64,
        /// The middle between them, in the first half
        place: V3,
    },
    /// The swing of a half is too close to its clearance to tell whether it keeps that
    SwingUnclear {
        /// How the second half stands there
        at: JointLean,
    },
    /// The halves are too close or share space once they are together
    Tight {
        /// In mm, and 0 if they touch or overlap
        gap: f64,
        /// Where that is, in the first half
        place: V3,
    },
    /// A part slips out along the hold with this number
    Slips {
        /// Counts from 0
        hold: usize,
    },
    /// A latch lets go: it does not stop the second half before the drive is back at `value`, once
    /// that half has slid away from the nose as far as the joint lets it
    Unlatched {
        /// Up to where the second half opens
        value: f64,
        /// The end of the nose that lets go, in the first half
        place: V3,
        /// Which size to change, and to what
        change: LatchChange,
    },
    /// The foot of a latch is beside the wall and not on it, or the arm is no longer one body with
    /// the half that stays
    ArmLoose,
    /// What has to spring aside cannot, because your own part or another latch is too near: the hook
    /// of a beam, the rim of a socket or the arm of a latch
    SpringBlocked {
        /// How far that is from the spring at rest or on its way out, in mm. It is 0 if they are one
        gap: f64,
        /// Where that is, in the first half
        place: V3,
    },
    /// The third part, such as the pin of a hinge, slides out again. What holds it is gone, or
    /// never was there
    FallsOut,
    /// Your own cut or part left a half in more than one piece, and what is loose holds nothing
    InPieces {
        /// Which one
        half: JointHalf,
    },
    /// The parts meet or come too close as they move, or that could not be checked
    Motion(MotionError),
}

impl From<MotionError> for JointFault {
    fn from(e: MotionError) -> Self {
        Self::Motion(e)
    }
}

impl From<Limit> for JointFault {
    fn from(limit: Limit) -> Self {
        Self::Motion(limit.into())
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
            Self::Blocked { step, .. } => {
                write!(f, "a part is blocked on the way in, in movement {step}")
            }
            Self::Jams { value, .. } => write!(f, "the joint jams when the drive is at {value}"),
            Self::SwingJams { at, gap, .. } => write!(
                f,
                "the halves are {gap} mm apart when the second one leans by {} degrees towards {} and has turned by {}",
                at.lean, at.toward, at.turned
            ),
            Self::SwingUnclear { at } => write!(
                f,
                "the halves may or may not keep their clearance when the second one leans by {} degrees towards {}",
                at.lean, at.toward
            ),
            Self::Tight { gap, .. } => {
                write!(f, "the halves are {gap} mm apart once they are in place")
            }
            Self::Slips { hold } => write!(f, "nothing stops the part along hold {hold}"),
            Self::Unlatched { value, change, .. } => write!(
                f,
                "the latch lets go, and the joint opens up to {value}. Change {change}"
            ),
            Self::ArmLoose => write!(f, "the arm of the latch does not hang on the wall"),
            Self::SpringBlocked { gap, .. } => {
                write!(
                    f,
                    "something is {gap} mm from the part that has to spring aside"
                )
            }
            Self::FallsOut => write!(f, "nothing holds the pin, so it falls out"),
            Self::InPieces { half } => {
                let half = match half {
                    JointHalf::First => "first",
                    JointHalf::Second => "second",
                };
                write!(f, "the {half} half is in more than one piece")
            }
            Self::Motion(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for JointFault {}

/// Why a joint cannot be made with a latch of some sizes, as a fault of the engine
impl From<JointError> for Refusal {
    fn from(e: JointError) -> Self {
        match e {
            JointError::Shape(e) => Self::Broken(e.into()),
            _ => Self::Unfit,
        }
    }
}

impl From<JointFault> for Refusal {
    fn from(e: JointFault) -> Self {
        match e {
            JointFault::Motion(e) => Self::Broken(e.into()),
            _ => Self::Unfit,
        }
    }
}

/// Why a joint that is tried out does not pass
pub(super) enum Refusal {
    /// It does not work
    Unfit,
    /// The engine cannot tell
    Broken(JointFault),
}
