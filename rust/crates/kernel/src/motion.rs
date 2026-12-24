//! How the parts of a mechanism follow its drive

use crate::affine::Affine;
use crate::placement::{Placement, PlacementError};
use crate::plane::{Axis, Direction};

/// How a part follows the drive of a mechanism, such as the angle of a hinge or the travel of a
/// slider
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PartMove {
    /// Turns by `ratio` degrees for each unit of the drive, counterclockwise as seen from the tip
    /// of the axis
    Turn {
        /// The axis, which stays where it is
        around: Axis,
        /// In degrees for each unit
        ratio: f64,
    },
    /// Slides by `ratio` mm for each unit of the drive
    Slide {
        /// The way that it goes
        along: Direction,
        /// In mm for each unit
        ratio: f64,
    },
}

impl PartMove {
    /// How far it goes for each unit of the drive, in degrees or mm
    pub fn ratio(self) -> f64 {
        match self {
            Self::Turn { ratio, .. } | Self::Slide { ratio, .. } => ratio,
        }
    }

    /// Where the move takes a part when the drive is at `value`
    pub(crate) fn at(self, value: f64) -> Affine {
        match self {
            Self::Turn { around, ratio } => Affine::turn(value * ratio, around),
            Self::Slide { along, ratio } => Affine::shift(along.vector() * (value * ratio)),
        }
    }
}

/// Where the moves take a part, one after the other, when the drive is at `value`. Fails for a
/// place beyond [`REACH`](crate::REACH)
pub fn placement_at(moves: &[PartMove], value: f64) -> Result<Placement, PlacementError> {
    Placement::new(
        moves
            .iter()
            .fold(Affine::IDENTITY, |map, m| map.then(m.at(value))),
    )
}
