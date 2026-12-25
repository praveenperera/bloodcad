//! Why the work on edges fails

use std::fmt;

use crate::budget::Limit;
use crate::edge::wish::ChamferSize;
use crate::error::{ShapeError, ShapeErrorKind};
use crate::vector::V3;

/// Why a step of the work gives up
///
/// Nothing here says where or what would work instead. That is looked for once, at the end
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Flaw {
    /// The round or flat does not fit on the faces around it
    TooLarge,
    /// An edge that no round or flat can follow
    BadEdge,
    /// The surface passes through itself
    Tangled,
    Shape(ShapeError),
}

impl From<Limit> for Flaw {
    fn from(limit: Limit) -> Self {
        ShapeError::from(limit).into()
    }
}

impl From<ShapeError> for Flaw {
    fn from(e: ShapeError) -> Self {
        if e.kind == ShapeErrorKind::Tangled {
            Self::Tangled
        } else {
            Self::Shape(e)
        }
    }
}

/// Why edges cannot be rounded or cut
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EdgeError {
    /// The engine refused a shape on the way
    Shape(ShapeError),
    /// A radius or size that is not a usable number
    BadSize,
    /// An angle outside 0 to 90 degrees
    BadAngle,
    /// Stops that do not rise from 0 to 1, or a chamfer that needs a face beside every edge
    Mismatch,
    /// Edges that cannot be rounded or cut: flat ones, or outward and inward ones that meet badly
    BadEdge,
    /// The flat of a chamfer with this angle never meets the other face
    NeverMeets,
    /// The result would pass through itself
    Tangled,
    /// A round or chamfer does not fit on the edges
    NoRoom(NoEdgeRoom),
}

/// Where edges have no room for a round or chamfer, why, and what fits instead
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoEdgeRoom {
    /// A place on one of the edges
    pub place: V3,
    /// What is in the way there
    pub why: EdgeTrouble,
    /// A size that has been tried with all of the edges and works
    pub largest: LargestEdge,
}

/// What leaves an edge no room for a round or chamfer. As a text it says so in a few words
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EdgeTrouble {
    /// The edge itself bends with this radius in mm, which the work along it would have to turn
    /// inside of
    Bend(f64),
    /// The face beside the edge is only so wide there, in mm
    Narrow(f64),
    /// Two of the edges have room alone, and not together
    Together,
    /// Nothing that is in the way was found. There may be room that this way of building it cannot
    /// use
    NotSeen,
}

/// The largest round or chamfer that works in place of the one that was asked for
///
/// As a text it is what to write instead. It was built once. Where a try takes long the search stops
/// early, so a larger one may work too
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LargestEdge {
    /// This radius in mm for all edges
    Radius {
        /// The radius that works
        radius: f64,
        /// The radius that does not
        asked: f64,
    },
    /// This chamfer for all edges
    Chamfer {
        /// The size that works
        size: ChamferSize,
        /// The size that does not
        asked: ChamferSize,
    },
    /// This radius for the edges that had the `asked` one, while the others keep theirs
    InPlaceOf {
        /// The radius that does not work
        asked: f64,
        /// The radius that works
        radius: f64,
    },
    /// This part of every radius
    Every(f64),
    /// Nothing works, not even 0.01 mm or a hundredth of every radius
    NotFound,
    /// The few tries that a quick refusal has time for found none
    Unsure,
}

/// A size below this part of the one that was asked for is hardly what somebody wants
const FAR_LESS: f64 = 0.2;

impl LargestEdge {
    /// The part of the size asked for that this is
    pub(super) fn share(self) -> f64 {
        match self {
            Self::Radius { radius, asked } | Self::InPlaceOf { asked, radius } => radius / asked,
            Self::Chamfer { size, asked } => size.on() / asked.on(),
            Self::Every(share) => share,
            Self::NotFound | Self::Unsure => 1.0,
        }
    }
}

impl fmt::Display for LargestEdge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Radius { radius, .. } => write!(f, "radius {radius} mm")?,
            Self::Chamfer { size, .. } => write!(f, "{size}")?,
            Self::InPlaceOf { asked, radius } => {
                write!(f, "radius {radius} mm in place of {asked} mm")?;
            }
            Self::Every(share) => write!(f, "every radius times {share}")?,
            Self::NotFound => f.write_str("none that works was found")?,
            Self::Unsure => f.write_str("not known, as looking for it would take long here")?,
        }
        if self.share() < FAR_LESS {
            f.write_str(", which is far less than you asked for")?;
        }
        Ok(())
    }
}

impl fmt::Display for EdgeTrouble {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bend(radius) => write!(f, "the edge bends with a radius of {radius} mm there"),
            Self::Narrow(wide) => {
                write!(f, "a face beside the edge is only {wide} mm wide there")
            }
            Self::Together => f.write_str("the rounds or chamfers of two edges meet there"),
            Self::NotSeen => f.write_str("not found, as the edge seems to have room"),
        }
    }
}

impl fmt::Display for NoEdgeRoom {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            place,
            why,
            largest,
        } = self;
        let V3 { x, y, z } = place;
        write!(
            f,
            "a round or chamfer does not fit at ({x}, {y}, {z}): {why}. The largest that works: {largest}"
        )
    }
}

impl fmt::Display for EdgeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Shape(e) => return e.fmt(f),
            Self::NoRoom(room) => return room.fmt(f),
            Self::BadSize => "a radius or size has to be more than 0 and at most 1 km",
            Self::BadAngle => "the angle of a chamfer has to be more than 0 and less than 90 degrees",
            Self::Mismatch => {
                "stops have to rise from 0 to 1, and an uneven chamfer needs a face beside every edge"
            }
            Self::BadEdge => {
                "an edge is flat there, or edges that lead outward and inward meet in a way that no round can follow"
            }
            Self::NeverMeets => "the flat of a chamfer with this angle never meets the other face",
            Self::Tangled => "the result would pass through itself",
        })
    }
}

impl std::error::Error for EdgeError {}

impl From<Limit> for EdgeError {
    fn from(limit: Limit) -> Self {
        ShapeError::from(limit).into()
    }
}

impl From<ShapeError> for EdgeError {
    fn from(e: ShapeError) -> Self {
        if e.kind == ShapeErrorKind::Tangled {
            Self::Tangled
        } else {
            Self::Shape(e)
        }
    }
}
