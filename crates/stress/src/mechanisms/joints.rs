//! Joints of all kinds and sizes, some of which cannot exist

mod digest;
mod judge;
mod leans;
mod make;

pub(super) use digest::{digest_checked, digest_joint};
pub(super) use judge::{judge_checked, judge_joint};
pub(super) use leans::LeanCase;

use feruscad_kernel::{HingePin, Joint, Solid};

/// A kind of joint with random sizes
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JointKind {
    /// Hinges for two flat parts, with a pin or in one piece
    Hinges,
    /// Hinges between two flat bars
    Flaps,
    /// Hinges between a box and its lid
    Lids,
    /// Hooks, tongues and rings that snap
    Hooks,
    /// Dovetails and bolts
    Slides,
    /// Balls in sockets
    Balls,
    /// Plugs with lugs
    Lugs,
    /// Lids that screw onto a neck
    Jars,
    /// Seats of inserts, nuts and bearings
    Pockets,
    /// Spring arms that keep a lid shut
    Latches,
}

impl JointKind {
    /// The name on the command line
    pub fn name(self) -> &'static str {
        match self {
            Self::Hinges => "hinges",
            Self::Flaps => "flaps",
            Self::Lids => "lids",
            Self::Hooks => "hooks",
            Self::Slides => "slides",
            Self::Balls => "balls",
            Self::Lugs => "lugs",
            Self::Jars => "jars",
            Self::Pockets => "pockets",
            Self::Latches => "latches",
        }
    }

    /// The name of the proofs on the command line
    pub fn checked_name(self) -> &'static str {
        match self {
            Self::Hinges => "checked-hinges",
            Self::Flaps => "checked-flaps",
            Self::Lids => "checked-lids",
            Self::Hooks => "checked-hooks",
            Self::Slides => "checked-slides",
            Self::Balls => "checked-balls",
            Self::Lugs => "checked-lugs",
            Self::Jars => "checked-jars",
            Self::Pockets => "checked-pockets",
            Self::Latches => "checked-latches",
        }
    }
}

/// A joint and all else that comes with it
#[derive(Debug)]
struct Made {
    joint: Joint,
    more: Vec<Solid>,
    numbers: Vec<f64>,
    /// The most area of level roofs over small holes and under hooks, in mm²
    roofs: f64,
    /// Whether the third part is a wire, a screw or the like, which no printer makes
    is_extra_bought: bool,
}

impl From<Joint> for Made {
    fn from(joint: Joint) -> Self {
        Self {
            joint,
            more: Vec::new(),
            numbers: Vec::new(),
            roofs: 0.0,
            is_extra_bought: false,
        }
    }
}

impl Made {
    /// A hinge around a pin
    fn around(joint: Joint, pin: Option<HingePin>, roofs: f64) -> Self {
        Self {
            roofs,
            is_extra_bought: !matches!(pin, Some(HingePin::Snaps { .. })),
            ..joint.into()
        }
    }
}
