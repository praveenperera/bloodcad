//! Why something cannot be drawn

use feruscad_kernel::{Limit, ShapeError, ShapeErrorKind, V3};
use thiserror::Error;

use crate::sheet::{MOST_VIEWS, NARROWEST, WIDEST};

/// Why triangles cannot be drawn as a part
#[derive(Clone, Copy, Debug, PartialEq, Error)]
pub enum MeshError {
    /// No triangles
    #[error("it has no triangles")]
    Empty,
    /// A coordinate that is no number, or beyond a kilometer
    #[error("point {point} is farther than a kilometer away, or no number")]
    #[expect(missing_docs, reason = "counted from 0")]
    OutOfReach { point: usize },
    /// More triangles than a picture takes
    #[error("it has too many triangles for a picture")]
    TooMany,
    /// A triangle with a corner that is not in the list of points
    #[error("triangle {triangle} has a corner that is no point of the list")]
    #[expect(missing_docs, reason = "counted from 0")]
    MissingPoint { triangle: usize },
    /// No triangle with an area
    #[error("it has no triangle with an area")]
    Flat,
    /// Edges without one triangle on each side, so the surface has a hole or a stray sheet
    #[error("it is not closed: {edges} open edges")]
    Open {
        /// How many there are
        edges: usize,
        /// The middle of one of them
        place: V3,
    },
    /// A surface that encloses no volume, or a body that faces inward
    #[error("it is inside out, or one of its bodies is")]
    InsideOut {
        /// The middle of the surface or the body
        place: V3,
    },
}

/// Why the 3D viewer cannot play a track
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum TrackError {
    /// A motion without a part that moves, or an assembly without a step
    #[error("nothing in it moves")]
    Empty,
    /// A drive that ends where it starts, or beyond what the engine takes
    #[error("its drive needs two different ends, each at most a million from 0")]
    BadRange,
    /// A part that goes farther for each unit of the drive than the engine takes, or by no number
    #[error("a part of it goes at most a million for each unit of the drive")]
    BadRatio,
    /// A turn whose axis has a point beyond reach or a non-finite direction
    #[error("a turn needs an axis through a point within reach and a finite direction")]
    BadAxis,
    /// The bounds of a part on a path have no finite middle
    #[error("a path needs a finite middle for the part that follows it")]
    BadPath,
    /// A part that does not come from anywhere, or from too far away
    #[error("a part goes in from more than 0 mm and at most 1 km away")]
    BadDistance,
    /// The number of a part that the viewer does not have
    #[error("it moves part {part}, and there is none")]
    #[expect(missing_docs, reason = "counted from 0")]
    MissingPart { part: usize },
}

/// Why a sheet cannot be drawn as asked
#[derive(Clone, Copy, Debug, PartialEq, Error)]
pub enum SheetError {
    /// No parts to draw
    #[error("there is no part to draw")]
    NoParts,
    /// No views to draw them from
    #[error("there is no view to draw")]
    NoViews,
    /// Views that would be too small to read
    #[error("a picture has at most {MOST_VIEWS} views")]
    TooManyViews,
    /// A width that is too small to read or too large
    #[error("a picture is from {NARROWEST} to {WIDEST} pixels wide")]
    BadWidth,
    /// A plane without a direction, or with one too long to measure
    #[error("a cut needs a direction")]
    NoDirection,
    /// A cut that goes through no body, such as one between two parts
    #[error("the cut does not go through the parts")]
    CutMisses(crate::Cut),
    /// A marked point farther than a kilometer away, or not a number
    #[error("a marked point is farther than a kilometer away, or no number")]
    BadPoint,
    /// A zoom that is wider than a kilometer, narrower than a thousandth of the box around its place
    /// and the parts, or narrower than a millionth of a millimeter
    #[error(
        "a zoom is at least a thousandth of the parts and the way to them wide, and at most a kilometer"
    )]
    BadZoom {
        /// The narrowest that these parts take, in mm
        least: f64,
    },
    /// An angle outside 0 to 90 degrees
    #[error("an overhang is marked from an angle of 0 to 90 degrees")]
    BadAngle,
    /// A bed without a size, or larger than a kilometer
    #[error("a bed is wider than nothing and at most a kilometer")]
    BadBed,
    /// More triangles, or more of them behind each other, than there is memory for
    #[error("the parts have too many triangles for a picture")]
    TooManyTriangles,
    /// More triangles than an interactive 3D viewer takes
    #[error("the parts have too many triangles for a 3D viewer")]
    TooManyViewerTriangles,
    /// Something that an interactive 3D viewer cannot play
    #[error("a track cannot be played: {0}")]
    BadTrack(#[from] TrackError),
    /// A heading so long that the picture would have more than
    /// [`MOST_PIXELS`](crate::MOST_PIXELS)
    #[error("the heading of so many parts leaves no room for a picture")]
    TooLarge,
    /// The budget of the run is used up
    #[error("{}", ShapeErrorKind::OverBudget(*.0))]
    OverBudget(Limit),
}

impl From<ShapeError> for SheetError {
    /// The budget is the only thing that the kernel can refuse here
    fn from(e: ShapeError) -> Self {
        match e.kind {
            ShapeErrorKind::OverBudget(limit) => Self::OverBudget(limit),
            _ => Self::TooManyTriangles,
        }
    }
}
