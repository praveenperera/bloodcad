//! Why a shape cannot be built

use std::fmt;

use crate::budget::Limit;
use crate::vector::{V2, V3};

/// How many there are and the most that work
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Excess {
    /// How many there are
    pub count: usize,
    /// The most that work
    pub most: usize,
}

/// Where something went wrong
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// In the plane of a sketch
    Sketch(V2),
    /// In space
    Space(V3),
}

/// Why the engine refuses a shape, and where, if that is known
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShapeError {
    /// What is wrong
    pub kind: ShapeErrorKind,
    /// The place that shows it
    pub place: Option<Place>,
}

/// What is wrong with a shape
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeErrorKind {
    /// A coordinate or size that is not a number or lies beyond [`REACH`](crate::REACH)
    OutOfReach,
    /// An edge, radius, direction or triangle without size
    Degenerate,
    /// A chord outside 0.00002 to 10 mm, or a turn per facet outside 0.1 to 90 degrees
    BadTolerance,
    /// A curve that needs too many facets for its tolerance
    TooFine,
    /// A drawing with more points or edges than a solid can be made of. Leave out some holes, or
    /// use fewer edges
    TooManyPoints(Excess),
    /// A mesh with more separate surfaces than one part can have
    TooManySurfaces(Excess),
    /// An angle outside the range of the operation
    BadAngle,
    /// A transform that flattens the shape
    Singular,
    /// The x direction of a plane runs along its normal
    ParallelAxes,
    /// Three arc points on one line
    StraightArc,
    /// An outline that crosses or touches itself or a hole
    SelfCrossing,
    /// A hole outside the outline or inside another hole
    StrayHole,
    /// A mirror line of zero length
    BadMirror,
    /// An inset that removes an edge, or meets a corner it cannot extend
    BadInset,
    /// Loft sections with different numbers of loops or edges
    Mismatch,
    /// Loft sections that are out of order or cross each other
    Folded,
    /// A profile that crosses the axis of a revolution, or touches it at a lone corner
    CrossesAxis,
    /// A triangle that names a point the mesh does not have
    StrayCorner,
    /// A mesh edge without exactly one triangle on each side
    Open,
    /// A surface that encloses no volume, faces inward from the open, or faces outward inside of
    /// another
    InsideOut,
    /// A surface that passes through itself or folds back onto itself. From a Boolean it means that
    /// the two solids are in nearly perfect contact, so move or resize one of them slightly
    Tangled,
    /// An operation or a selection that leaves nothing
    Nothing,
    /// Curves that do not start where the last one ends
    Apart,
    /// Outlines that touch or cross. No printer can make two parts that hang together in a point
    Touching,
    /// Edges so close together that inside and outside cannot be told apart
    Unclear,
    /// A size below zero where that has no meaning, or one too small to make a difference in a
    /// solid. Offsets and cut corners accept 0
    BadSize,
    /// No corner at the end of the pen, or none that the filter picks
    NoCorner,
    /// A rounded or cut corner that is larger than the edges beside it
    CornerTooLarge,
    /// Faces that do not lie in one plane
    NotFlat,
    /// A face or an edge that was picked on another solid
    WrongSolid,
    /// The budget of the run is used up
    OverBudget(Limit),
}

impl ShapeErrorKind {
    /// The error at a point in space
    pub(crate) fn at(self, place: V3) -> ShapeError {
        ShapeError {
            kind: self,
            place: Some(Place::Space(place)),
        }
    }

    /// The error at a point of a sketch
    pub(crate) fn in_sketch(self, place: V2) -> ShapeError {
        ShapeError {
            kind: self,
            place: Some(Place::Sketch(place)),
        }
    }
}

impl ShapeError {
    /// Whether a limit of the [`Budget`](crate::Budget) ended the work. Nothing else should be tried
    /// then
    pub fn is_over_budget(&self) -> bool {
        matches!(self.kind, ShapeErrorKind::OverBudget(_))
    }
}

impl From<Limit> for ShapeError {
    fn from(limit: Limit) -> Self {
        ShapeErrorKind::OverBudget(limit).into()
    }
}

impl From<ShapeErrorKind> for ShapeError {
    fn from(kind: ShapeErrorKind) -> Self {
        Self { kind, place: None }
    }
}

impl fmt::Display for ShapeErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::OutOfReach => {
                "a coordinate or size is not a number or lies farther than 1 km from the origin"
            }
            Self::Degenerate => "an edge, radius, direction or triangle has no size",
            Self::BadTolerance => {
                "a tolerance has a chord from 0.00002 to 10 mm and turns from 0.1 to 90 degrees"
            }
            Self::TooFine => "a curve needs too many facets for its tolerance",
            Self::TooManyPoints(e) => {
                return write!(
                    f,
                    "the drawing has {} points, and at most {} work",
                    e.count, e.most
                );
            }
            Self::TooManySurfaces(e) => {
                return write!(
                    f,
                    "the mesh has {} separate surfaces, and at most {} work",
                    e.count, e.most
                );
            }
            Self::BadAngle => "an angle is outside the range of the operation",
            Self::Singular => "a transform flattens the shape",
            Self::ParallelAxes => "the x direction of a plane runs along its normal",
            Self::StraightArc => "the three points of an arc lie on one line, or almost",
            Self::SelfCrossing => "an outline crosses or touches itself or a hole",
            Self::StrayHole => "a hole lies outside the outline or inside another hole",
            Self::BadMirror => "the mirror line has no length",
            Self::BadInset => "an inset removes an edge, or meets a corner that it cannot extend",
            Self::Mismatch => "the sections of a loft have different numbers of loops or edges",
            Self::Folded => "the sections of a loft are out of order or cross each other",
            Self::CrossesAxis => {
                "a profile crosses the axis of its revolution, or touches it at a lone corner"
            }
            Self::StrayCorner => "a triangle names a point that the mesh does not have",
            Self::Open => "an edge of the mesh does not have exactly one triangle on each side",
            Self::InsideOut => "a surface encloses no volume or faces the wrong way",
            Self::Tangled => "a surface passes through itself or folds back onto itself",
            Self::Nothing => "nothing is left",
            Self::Apart => "a curve does not start where the last one ends",
            Self::Touching => "outlines touch or cross each other",
            Self::Unclear => {
                "edges come so close to each other that inside and outside cannot be told apart"
            }
            Self::BadSize => "a size is below zero, or too small to make a difference",
            Self::NoCorner => "there is no corner to cut",
            Self::CornerTooLarge => "a cut corner is larger than the edges beside it",
            Self::NotFlat => "the faces do not lie in one plane",
            Self::WrongSolid => "a face or an edge was picked on another solid",
            Self::OverBudget(Limit::Time) => "the time of the budget is over",
            Self::OverBudget(Limit::Triangles) => {
                "a solid has more triangles than the budget allows"
            }
            Self::OverBudget(Limit::Stopped) => "the run was asked to stop",
        };
        f.write_str(text)
    }
}

impl fmt::Display for ShapeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.place {
            Some(Place::Sketch(p)) => write!(f, "{}, near ({}, {})", self.kind, p.x, p.y),
            Some(Place::Space(p)) => write!(f, "{}, near ({}, {}, {})", self.kind, p.x, p.y, p.z),
            None => self.kind.fmt(f),
        }
    }
}

impl std::error::Error for ShapeError {}
