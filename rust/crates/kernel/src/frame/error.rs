//! Why a frame cannot be built

use std::fmt;

use crate::budget::Limit;
use crate::error::{Place, ShapeError, ShapeErrorKind};
use crate::topology::short::Short;
use crate::vector::V3;

/// Why a frame cannot be built, and where
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameError {
    /// What is wrong
    pub kind: FrameErrorKind,
    /// The place that shows it: a point, or the middle of a bar
    pub place: Option<V3>,
}

/// What is wrong with a frame. Points and bars go by their number in the list, from 0
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FrameErrorKind {
    /// No bars
    Empty,
    /// A bar names a point that is not in the list
    NoPoint {
        /// The bar
        bar: usize,
        /// The number that no point has
        point: usize,
    },
    /// Both ends of a bar are the same point
    NoLength {
        /// The bar
        bar: usize,
    },
    /// Two bars between the same points
    SameBar {
        /// The one that comes first in the list
        first: usize,
        /// The other one
        second: usize,
    },
    /// Two points less than 0.01 mm apart. Use one of them for all bars there
    SamePlace {
        /// The one that comes first in the list
        first: usize,
        /// The other one
        second: usize,
    },
    /// A bar passes a point that is not one of its ends. End it there, and go on with a second one
    PassesPoint {
        /// The bar
        bar: usize,
        /// The point
        point: usize,
    },
    /// A point that no bar uses
    UnusedPoint {
        /// The point
        point: usize,
    },
    /// A point that is not a number or beyond [`REACH`](crate::REACH)
    OutOfReach {
        /// The point
        point: usize,
    },
    /// The radius of a bar is not a number or not above 0.01 mm
    BadRadius {
        /// The bar
        bar: usize,
    },
    /// Not as many radii as bars
    BadCount {
        /// How many bars there are
        bars: usize,
        /// How many radii
        radii: usize,
    },
    /// The balls are too small to cover the ends of the bars at this point
    SmallBall {
        /// The point
        point: usize,
        /// The smallest radius that does, in mm
        least: f64,
    },
    /// The radius of the balls is not a number, not above zero or beyond [`REACH`](crate::REACH)
    BadBall,
    /// This point is not in one body with the first one. Join them with bars, or allow
    /// [`Several`](crate::FrameBodies::Several) bodies
    Apart {
        /// The point
        point: usize,
    },
    /// Trimming cut off a piece, so there would be several bodies
    CutOff,
    /// Trimming left nothing
    Nothing,
    /// The engine refused a bar, a ball or a step of joining them. If it says `Tangled`, move a
    /// point by 0.01 mm or more
    Shape(ShapeErrorKind),
}

impl FrameErrorKind {
    pub(super) fn at(self, place: V3) -> FrameError {
        FrameError {
            kind: self,
            place: Some(place),
        }
    }
}

impl From<FrameErrorKind> for FrameError {
    fn from(kind: FrameErrorKind) -> Self {
        Self { kind, place: None }
    }
}

impl From<Limit> for FrameError {
    fn from(limit: Limit) -> Self {
        ShapeError::from(limit).into()
    }
}

impl From<ShapeError> for FrameError {
    fn from(e: ShapeError) -> Self {
        let place = match e.place {
            Some(Place::Space(p)) => Some(p),
            Some(Place::Sketch(_)) | None => None,
        };
        Self {
            kind: FrameErrorKind::Shape(e.kind),
            place,
        }
    }
}

impl fmt::Display for FrameErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("a frame has at least one bar"),
            Self::NoPoint { bar, point } => {
                write!(f, "bar {bar} names point {point}, which is not there")
            }
            Self::NoLength { bar } => write!(f, "both ends of bar {bar} are one point"),
            Self::SameBar { first, second } => {
                write!(f, "bars {first} and {second} go between the same points")
            }
            Self::SamePlace { first, second } => {
                write!(f, "points {first} and {second} are less than 0.01 mm apart")
            }
            Self::PassesPoint { bar, point } => {
                write!(f, "bar {bar} passes point {point} without ending there")
            }
            Self::UnusedPoint { point } => write!(f, "no bar ends at point {point}"),
            Self::OutOfReach { point } => {
                write!(f, "point {point} is not a number or farther than 1 km away")
            }
            Self::BadRadius { bar } => {
                write!(f, "the radius of bar {bar} is not above 0.01 mm")
            }
            Self::BadCount { bars, radii } => {
                write!(f, "there are {bars} bars and {radii} radii")
            }
            Self::SmallBall { point, least } => write!(
                f,
                "the ball at point {point} does not cover the ends of its bars, which takes {} mm",
                Short(*least)
            ),
            Self::BadBall => f.write_str("the radius of the balls is not a length"),
            Self::Apart { point } => {
                write!(
                    f,
                    "point {point} is not in one body with the first point of the frame"
                )
            }
            Self::CutOff => f.write_str("trimming cut off a piece, which would be a second body"),
            Self::Nothing => f.write_str("trimming left nothing"),
            Self::Shape(kind) => kind.fmt(f),
        }
    }
}

impl fmt::Display for FrameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.kind.fmt(f)?;
        match self.place {
            Some(V3 { x, y, z }) => write!(f, ", near ({x}, {y}, {z})"),
            None => Ok(()),
        }
    }
}

impl std::error::Error for FrameError {}
