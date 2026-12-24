//! Why triangles could not become a solid

use std::fmt;

use crate::budget::Limit;
use crate::error::{Place, ShapeError, ShapeErrorKind};
use crate::vector::V3;
use crate::works::AtLeast;

/// Why a mesh could not be repaired, and where, if one place shows it
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RepairError {
    /// What is wrong
    pub kind: RepairErrorKind,
    /// The place that shows it
    pub place: Option<V3>,
}

/// What stands in the way of a repair
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RepairErrorKind {
    /// An option that is negative or not a number, or points that weld from farther than 1 mm
    BadNumber,
    /// A mesh without triangles
    Empty,
    /// Nothing is left: no piece encloses a volume, or none lies in front of the cut
    Nothing,
    /// Nothing lies behind the plane of the cut
    Missed,
    /// A surface with one side only, such as a twisted band
    OneSided,
    /// Holes that are wider than the options allow. It names the widest
    HoleTooWide {
        /// The diagonal of the box around it, in mm
        width: f64,
        /// The widest that would be closed
        most: f64,
    },
    /// A hole that is not flat and has too many corners
    HoleTooRagged {
        /// How many there are
        corners: usize,
        /// The most that would be closed
        most: usize,
    },
    /// Surfaces that meet along an edge so that nobody can tell which belong together
    BranchingEdge,
    /// A body that passes through itself, or two that cannot be joined
    CrossesItself,
    /// A surface that faces inward without lying in a body
    Misfacing,
    /// The holes and flaps leave open what the volume was
    UncertainVolume {
        /// How much of the volume is in doubt, as a share
        share: f64,
        /// The largest share that the options allow
        most: f64,
    },
    /// The budget of the run is used up, or a file has too many surfaces
    Shape(ShapeErrorKind),
}

impl RepairErrorKind {
    /// Whether points that were moved together, or an edge that was cut at a point beside it, can be
    /// the reason. The size of a hole or an open volume is none
    pub(super) fn may_come_from_welding(self) -> bool {
        match self {
            Self::Shape(_) => !self.is_over_budget(),
            Self::BranchingEdge | Self::CrossesItself | Self::OneSided | Self::Misfacing => true,
            Self::BadNumber
            | Self::Empty
            | Self::Nothing
            | Self::Missed
            | Self::HoleTooWide { .. }
            | Self::HoleTooRagged { .. }
            | Self::UncertainVolume { .. } => false,
        }
    }

    /// Whether the run has to end, so that no other try may follow
    pub(super) fn is_over_budget(self) -> bool {
        matches!(self, Self::Shape(ShapeErrorKind::OverBudget(_)))
    }

    /// The error at a place
    pub(super) fn at(self, place: V3) -> RepairError {
        RepairError {
            kind: self,
            place: Some(place),
        }
    }
}

impl From<RepairErrorKind> for RepairError {
    fn from(kind: RepairErrorKind) -> Self {
        Self { kind, place: None }
    }
}

impl From<ShapeError> for RepairError {
    fn from(e: ShapeError) -> Self {
        let place = match e.place {
            Some(Place::Space(p)) => Some(p),
            Some(Place::Sketch(_)) | None => None,
        };
        Self {
            kind: RepairErrorKind::Shape(e.kind),
            place,
        }
    }
}

impl From<Limit> for RepairError {
    fn from(limit: Limit) -> Self {
        RepairErrorKind::Shape(ShapeErrorKind::OverBudget(limit)).into()
    }
}

impl RepairError {
    /// What a Boolean that failed says about the bodies
    pub(super) fn of_boolean(e: ShapeError, place: V3) -> Self {
        match e.kind {
            ShapeErrorKind::Nothing => RepairErrorKind::Nothing.into(),
            ShapeErrorKind::OverBudget(_) => e.into(),
            _ => RepairErrorKind::CrossesItself.at(place),
        }
    }
}

impl fmt::Display for RepairErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadNumber => f.write_str("an option is negative, too large or not a number"),
            Self::Empty => f.write_str("the mesh has no triangles"),
            Self::Nothing => f.write_str("nothing is left that encloses a volume"),
            Self::Missed => f.write_str("nothing lies behind the plane of the cut"),
            Self::OneSided => f.write_str("the surface has one side only"),
            Self::HoleTooWide { width, most } => {
                write!(
                    f,
                    "a hole is {} mm wide, and at most {most} mm are closed",
                    AtLeast(*width)
                )
            }
            Self::HoleTooRagged { corners, most } => write!(
                f,
                "a hole that is not flat has {corners} corners, and at most {most} are closed"
            ),
            Self::BranchingEdge => {
                f.write_str("nobody can tell which surfaces belong together at an edge")
            }
            Self::CrossesItself => f.write_str("the surface passes through itself"),
            Self::Misfacing => f.write_str("a surface faces inward and lies in no body"),
            Self::UncertainVolume { share, most } => write!(
                f,
                "holes and surfaces inside leave {} of the volume open, and at most {most} is allowed",
                AtLeast(*share)
            ),
            Self::Shape(kind) => kind.fmt(f),
        }
    }
}

impl fmt::Display for RepairError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.kind.fmt(f)?;
        self.place
            .map_or(Ok(()), |p| write!(f, ", near ({}, {}, {})", p.x, p.y, p.z))
    }
}

impl std::error::Error for RepairError {}
