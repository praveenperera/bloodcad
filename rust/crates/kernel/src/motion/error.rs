//! Why a motion does not work

use std::fmt;

use super::Approach;
use crate::budget::Limit;
use crate::error::ShapeError;
use crate::vector::V3;

/// Why a motion cannot be checked, or does not work
#[derive(Clone, Debug, PartialEq)]
pub enum MotionError {
    /// A range without length, or with an end beyond [`REACH`](crate::REACH)
    BadRange,
    /// A ratio that is not finite or beyond [`REACH`](crate::REACH), or one of 0 where a part has
    /// to move
    BadRatio,
    /// Another part has this name already
    SameName {
        /// The name that is taken
        name: String,
    },
    /// No part has this name
    NoSuchPart {
        /// The name that was looked for
        name: String,
    },
    /// A length that is out of range, such as a clearance below 0 or an accuracy outside of 0.0001
    /// to 10 mm
    BadSize,
    /// The path of a part stretches it, leaves [`REACH`](crate::REACH) or jumps
    BadPath {
        /// Where the drive is then
        value: f64,
    },
    /// The parts are joined, and yet move against each other
    Torn {
        /// One of them
        first: String,
        /// The other one
        second: String,
    },
    /// Nothing holds this part up
    Falls {
        /// Its name
        name: String,
        /// Where the drive is then
        value: f64,
    },
    /// The check would take too long
    Unproven {
        /// One of the two parts
        first: String,
        /// The other one
        second: String,
        /// Nothing is proven about them from this place of the drive on
        value: f64,
    },
    /// A loose part climbs by so nearly as much as it may that nothing is proven
    CloseClimb {
        /// Its name
        name: String,
        /// Where the drive is when it is highest
        value: f64,
    },
    /// Two parts meet
    Collision(Approach),
    /// Two parts come closer than they may
    TooClose(Approach),
    /// A solid could not be moved, or what two solids share could not be found
    Shape(ShapeError),
}

/// With up to three decimals, as a contact is found up to 0.0001 before it happens
pub(super) struct Short(pub(super) f64);

impl fmt::Display for Short {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = format!("{:.3}", self.0);
        let text = text.trim_end_matches('0').trim_end_matches('.');
        f.write_str(if text == "-0" { "0" } else { text })
    }
}

pub(super) struct Spot(pub(super) V3);

impl fmt::Display for Spot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let V3 { x, y, z } = self.0;
        write!(f, "({}, {}, {})", Short(x), Short(y), Short(z))
    }
}

impl fmt::Display for MotionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadRange => f.write_str("the drive needs a range with a length, within reach"),
            Self::BadRatio => f.write_str("a part cannot follow the drive with this ratio"),
            Self::SameName { name } => write!(f, "two parts are called {name}"),
            Self::NoSuchPart { name } => write!(f, "no part is called {name}"),
            Self::BadSize => f.write_str("a length is out of range"),
            Self::BadPath { value } => write!(
                f,
                "the path of a part jumps, stretches it or leaves the reach when the drive is at {}",
                Short(*value)
            ),
            Self::Torn { first, second } => write!(
                f,
                "{first} and {second} are joined, and yet they move against each other"
            ),
            Self::Falls { name, value } => write!(
                f,
                "nothing holds {name} up when the drive is at {}",
                Short(*value)
            ),
            Self::Unproven {
                first,
                second,
                value,
            } => write!(
                f,
                "nothing is known about {first} and {second} from {} of the drive on, as they stay too close for too long",
                Short(*value)
            ),
            Self::CloseClimb { name, value } => write!(
                f,
                "{name} climbs by about as much as it may when the drive is at {}, which is too near to tell",
                Short(*value)
            ),
            Self::Collision(a) => write!(
                f,
                "{} and {} meet at {} when the drive is at {}",
                a.first,
                a.second,
                Spot(a.place),
                Short(a.value)
            ),
            Self::TooClose(a) => write!(
                f,
                "{} and {} are only {} mm apart at {} when the drive is at {}",
                a.first,
                a.second,
                Short(a.gap),
                Spot(a.place),
                Short(a.value)
            ),
            Self::Shape(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for MotionError {}

impl From<Limit> for MotionError {
    fn from(limit: Limit) -> Self {
        Self::Shape(limit.into())
    }
}

impl From<ShapeError> for MotionError {
    fn from(e: ShapeError) -> Self {
        Self::Shape(e)
    }
}
