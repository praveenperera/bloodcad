//! The sizes that a joint can have, and why one is refused

use std::fmt;

use crate::error::{ShapeError, ShapeErrorKind};
use crate::path::Loop;
use crate::profile::Profile;
use crate::solid::Solid;
use crate::sweep::{SweepError, revolve};
use crate::tolerance::Tolerance;
use crate::vector::V2;
use crate::works::{AtLeast, AtMost};

/// Why a joint cannot be made
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum JointError {
    /// A size that is not a number, or too large to handle
    BadSize {
        /// Which size
        name: &'static str,
    },
    /// A wall, gap or step that a nozzle of 0.4 mm cannot print, or that breaks at once, in mm
    TooSmall {
        /// Which size
        name: &'static str,
        /// What was asked for
        size: f64,
        /// What works
        least: f64,
    },
    /// The size leaves no room for something else, in mm
    TooLarge {
        /// Which size
        name: &'static str,
        /// What was asked for
        size: f64,
        /// What works
        most: f64,
    },
    /// An angle that nothing works at, in degrees
    BadAngle {
        /// Which angle
        name: &'static str,
        /// What was asked for
        angle: f64,
        /// The least that works
        least: f64,
        /// The most that works
        most: f64,
    },
    /// A number of knuckles, fingers or lugs that a joint cannot have
    BadCount {
        /// Of what
        name: &'static str,
        /// What was asked for
        count: usize,
        /// The least that works
        least: usize,
        /// The most that works
        most: usize,
        /// Whether only odd numbers work
        is_odd: bool,
    },
    /// The halves would slip apart, because they overlap by less than they need to, in mm
    NoHold {
        /// How much they overlap
        overlap: f64,
        /// How much they need to
        least: f64,
    },
    /// The material has to stretch by more than the caller allows. Both are shares, so 0.02 is 2
    /// percent
    TooMuchStrain {
        /// How much it stretches
        strain: f64,
        /// How much it may
        allowed: f64,
    },
    /// A latch takes less or more force in N to open than the caller allows
    WrongForce {
        /// What it takes
        force: f64,
        /// The least that is allowed
        least: f64,
        /// The most that is allowed
        most: f64,
    },
    /// A solid of the joint cannot be made
    Shape(ShapeError),
    /// A thread of the joint cannot be made
    Thread(SweepError),
}

impl From<ShapeError> for JointError {
    fn from(e: ShapeError) -> Self {
        Self::Shape(e)
    }
}

impl From<SweepError> for JointError {
    fn from(e: SweepError) -> Self {
        match e {
            SweepError::Shape(e) => Self::Shape(e),
            _ => Self::Thread(e),
        }
    }
}

impl From<ShapeErrorKind> for JointError {
    fn from(e: ShapeErrorKind) -> Self {
        Self::Shape(e.into())
    }
}

impl fmt::Display for JointError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadSize { name } => write!(f, "the {name} is no size that works"),
            Self::TooSmall { name, size, least } => {
                write!(
                    f,
                    "the {name} is {size} mm and has to be at least {least} mm",
                    least = AtLeast(*least)
                )
            }
            Self::TooLarge { name, size, most } => {
                write!(
                    f,
                    "the {name} is {size} mm and there is only room for {most} mm",
                    most = AtMost(*most)
                )
            }
            Self::BadAngle {
                name,
                angle,
                least,
                most,
            } => write!(
                f,
                "the {name} is {angle} degrees and has to be from {least} to {most} degrees"
            ),
            Self::BadCount {
                name,
                count,
                least,
                most,
                is_odd,
            } => {
                let kind = if *is_odd { "an odd number " } else { "" };
                write!(
                    f,
                    "the number of {name} is {count} and has to be {kind}from {least} to {most}"
                )
            }
            Self::NoHold { overlap, least } => write!(
                f,
                "the halves overlap by {overlap} mm and need {least} mm to hold each other",
                least = AtLeast(*least)
            ),
            Self::TooMuchStrain { strain, allowed } => write!(
                f,
                "the material stretches by {strain} of its length and may by {allowed}"
            ),
            Self::WrongForce { force, least, most } => write!(
                f,
                "the latch opens at {force} N, which has to be from {least} to {most} N"
            ),
            Self::Shape(e) => e.fmt(f),
            Self::Thread(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for JointError {}

/// Thinnest wall of a joint, which is two lines of a 0.4 mm nozzle
pub(crate) const JOINT_WALL: f64 = 0.8;
/// Smallest gap between parts that go together after printing
pub(crate) const JOINT_GAP: f64 = 0.05;
/// Smallest gap that does not fuse if both sides print at once
pub(crate) const JOINT_OPEN: f64 = 0.2;
/// Least overlap of two parts that hold each other
pub(crate) const JOINT_HOLD: f64 = 0.3;
/// How much of the thread or the press fit of a third part has to be left, as a share
pub(super) const JOINT_BITTEN: f64 = 0.8;
/// Largest size of a joint
const JOINT_REACH: f64 = 1000.0;
/// Facets of a hole reach into it by this much, so holes are that much larger
pub(crate) const JOINT_FACET: f64 = 0.01;
/// Half the angle between the bed and a slope that prints without support, as its tangent
pub(crate) const JOINT_EIGHTH: f64 = 0.414_213_562_373_095_05;
/// The square root of 2, by which a gap across a slope of 45 degrees is longer along the axes
pub(crate) const JOINT_SLANT: f64 = std::f64::consts::SQRT_2;

/// Refuses a size that is no number, below `least` or above `most`
pub(crate) fn size_between(
    name: &'static str,
    size: f64,
    least: f64,
    most: f64,
) -> Result<(), JointError> {
    if !size.is_finite() || size > JOINT_REACH {
        Err(JointError::BadSize { name })
    } else if size < least {
        Err(JointError::TooSmall { name, size, least })
    } else if size > most {
        Err(JointError::TooLarge { name, size, most })
    } else {
        Ok(())
    }
}

/// Refuses an angle in degrees outside of a range
pub(super) fn angle_between(
    name: &'static str,
    angle: f64,
    least: f64,
    most: f64,
) -> Result<(), JointError> {
    if (least..=most).contains(&angle) {
        Ok(())
    } else {
        Err(JointError::BadAngle {
            name,
            angle,
            least,
            most,
        })
    }
}

/// Refuses a size that is no number or below `least`
pub(crate) fn size_from(name: &'static str, size: f64, least: f64) -> Result<(), JointError> {
    size_between(name, size, least, JOINT_REACH)
}

/// Refuses halves that reach behind each other by less than `least`
pub(crate) fn overlap(overlap: f64, least: f64) -> Result<(), JointError> {
    if overlap >= least {
        Ok(())
    } else {
        Err(JointError::NoHold { overlap, least })
    }
}

/// Refuses halves that reach behind each other by too little to hold
pub(super) fn joined(by: f64) -> Result<(), JointError> {
    overlap(by, JOINT_HOLD)
}

/// A solid of revolution around the z axis, from corners as radius and height
pub(crate) fn lathe(section: &[V2]) -> Result<Solid, ShapeError> {
    let profile = Profile::new(Loop::polygon(section)?)?;
    revolve(&profile, 360.0, Tolerance::STANDARD)
}
