//! Why a sweep, loft, thread or spring cannot be built

use std::fmt;

use crate::budget::Limit;
use crate::error::{Place, ShapeError, ShapeErrorKind};
use crate::field::error::{FieldError, FieldErrorKind};
use crate::topology::short::Short;
use crate::vector::V3;
use crate::works::AtLeast;

/// Why the engine refuses a sweep, loft, thread, spring or pipe
///
/// Every `along` is the way from the start of the path in mm. A `least` is exact, and
/// [`AtLeast`] gives the shortest number that still works
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SweepError {
    /// The core refused an outline, a size, a transform or a Boolean. `Tangled` means that the
    /// result would pass through itself
    Shape(ShapeError),
    /// The round of a crotch comes from a grid, which refused it
    Blend(FieldError),
    /// A length, factor or radius that is not a usable number
    BadSize,
    /// An angle outside the range of the operation, or a twist that does not bring the outline of a
    /// closed path back onto itself
    BadAngle,
    /// A path with too few points or a doubled point, one that runs along the way that has to stay
    /// up, or a guide that does not pass beside the whole path
    BadPath,
    /// Outlines with different numbers of holes, stops that do not rise from 0 to 1, or a wall
    /// around an outline with holes
    Mismatch,
    /// A path bends too tightly for the outline that follows it
    ///
    /// The outline reaches further to the inside of the bend than its `radius`. A radius of `least`
    /// works, and so does a smaller outline
    TightBend {
        /// Where the bend is
        along: f64,
        /// The radius of the path there
        radius: f64,
        /// The radius at which the outline no longer runs back into itself. An even wall can need more
        least: f64,
    },
    /// A path turns straight back on itself. Nothing that follows it can turn that sharply
    TurnsBack {
        /// Where it turns
        along: f64,
    },
    /// A piece between two corners of a path, or between a corner and a stop of an outline, size or
    /// twist, is too short for the miters or arcs at its ends
    ShortPiece {
        /// The middle of the piece
        along: f64,
        /// How long it is
        length: f64,
        /// How long it has to be at least
        least: f64,
    },
    /// What follows a path runs into itself at these two places
    MeetsItself {
        /// The place closer to the start
        along: f64,
        /// The other one
        other: f64,
    },
    /// The outline has no room for this wall. Or the wall would close a neck of it, and part the
    /// passage
    NoRoom {
        /// Where the room is missing
        along: f64,
        /// How thick the wall was to be
        wall: f64,
    },
    /// The wall cannot have this thickness everywhere, as the outline changes too fast there
    UnevenWall {
        /// Where the outline changes too fast
        along: f64,
        /// How thick the wall was to be
        wall: f64,
    },
    /// The coils of a spring are too close, from the middle of one to the middle of the next
    ///
    /// A greater length without a load, fewer turns or thinner wire give a larger pitch
    CoilsTouch {
        /// The pitch that was asked for, or that follows from the length
        pitch: f64,
        /// The pitch that works
        least: f64,
    },
    /// Wire that is too high for its coil, a thread that leaves no core, or an arm of a pipe that is
    /// wider than the one it starts in
    TooLarge,
    /// An arm of a pipe that does not reach the others, or a surface that the drawing passes beside
    Missed,
    /// An open end that lies inside of the material, or a drawing that starts in it
    Buried,
    /// Something stands in the way of only a part of the drawing
    Hidden,
    /// A smooth loft swells, dips or swings past its sections here. Add a section there, or allow it
    /// with `bulge`
    ///
    /// For a sweep it is the place on the path, seen before any size or twist
    Bulges {
        /// Where it is farthest beyond them
        at: V3,
        /// How far, in mm
        by: f64,
    },
}

impl SweepError {
    /// Whether the surface would pass through itself, which finer or other facets may change
    pub(crate) fn is_tangled(self) -> bool {
        matches!(self, Self::Shape(e) if e.kind == ShapeErrorKind::Tangled)
    }
}

impl From<Limit> for SweepError {
    fn from(limit: Limit) -> Self {
        ShapeError::from(limit).into()
    }
}

impl From<ShapeError> for SweepError {
    fn from(e: ShapeError) -> Self {
        Self::Shape(e)
    }
}

impl From<ShapeErrorKind> for SweepError {
    fn from(kind: ShapeErrorKind) -> Self {
        Self::Shape(kind.into())
    }
}

impl From<FieldError> for SweepError {
    fn from(e: FieldError) -> Self {
        match e.kind {
            FieldErrorKind::Shape(kind) => Self::Shape(ShapeError {
                kind,
                place: e.place.map(Place::Space),
            }),
            _ => Self::Blend(e),
        }
    }
}

/// A length for a message, to a hundredth of a mm
pub(super) fn in_hundredths(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

impl fmt::Display for SweepError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Shape(e) => e.fmt(f),
            Self::Blend(e) => e.fmt(f),
            Self::BadSize => f.write_str("a length, factor or radius is not a usable number"),
            Self::BadAngle => f.write_str(
                "an angle is out of range, or a twist does not close the outline of a ring",
            ),
            Self::BadPath => {
                f.write_str("the path or a guide beside it does not lead where it has to")
            }
            Self::Mismatch => f.write_str(
                "outlines or holes do not go together, or stops do not rise from 0 to 1",
            ),
            Self::TightBend {
                along,
                radius,
                least,
            } => write!(
                f,
                "the path bends with a radius of {} mm at {} mm from its start, and the outline \
                 needs at least {} mm",
                Short(*radius),
                Short(*along),
                AtLeast(*least)
            ),
            Self::TurnsBack { along } => {
                write!(
                    f,
                    "the path turns straight back {} mm from its start",
                    Short(*along)
                )
            }
            Self::ShortPiece {
                along,
                length,
                least,
            } => write!(
                f,
                "the piece of the path at {} mm from its start is {} mm long and needs {} mm",
                Short(*along),
                Short(*length),
                AtLeast(*least)
            ),
            Self::MeetsItself { along, other } => write!(
                f,
                "the shape runs into itself at {} mm and {} mm from the start of the path",
                Short(*along),
                Short(*other)
            ),
            Self::NoRoom { along, wall } => write!(
                f,
                "the outline has no room for a wall of {} mm at {} mm from the start of the path",
                Short(*wall),
                Short(*along)
            ),
            Self::UnevenWall { along, wall } => write!(
                f,
                "a wall of {} mm cannot keep its thickness at {} mm from the start of the path",
                Short(*wall),
                Short(*along)
            ),
            Self::CoilsTouch { pitch, least } => write!(
                f,
                "the coils are {} mm apart from middle to middle and need {} mm",
                Short(*pitch),
                AtLeast(*least)
            ),
            Self::TooLarge => f.write_str("the size leaves no room for what is around it"),
            Self::Missed => f.write_str("the shape does not reach what it has to meet"),
            Self::Buried => f.write_str("the shape starts or ends inside of the material"),
            Self::Hidden => f.write_str("something stands in the way of a part of the drawing"),
            Self::Bulges { at, by } => write!(
                f,
                "the loft goes {} mm past its sections, near ({}, {}, {})",
                AtLeast(*by),
                Short(at.x),
                Short(at.y),
                Short(at.z)
            ),
        }
    }
}

impl std::error::Error for SweepError {}
