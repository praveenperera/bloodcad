//! Walls, offsets and plates of shapes that people print, and of random ones

pub mod family;
pub mod judge;
pub mod mixed;
mod smooth;
pub(crate) mod tree;

use std::fmt;

use feruscad_kernel::{
    EdgeError, FaceReach, FreeformError, InspectError, OffsetError, ShapeError, Solid, SweepError,
    Tolerance, V3, WallError, Walled,
};

/// What to do with a shape
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WallWork {
    /// A wall inside, or a closed hollow where nothing is open
    Inside,
    /// A wall around it
    Around,
    /// The surface outward
    Grown,
    /// The surface inward
    Shrunk,
}

/// A flat face that stays open
#[derive(Clone, Copy, Debug)]
pub struct Opening {
    /// A place on it
    pub at: V3,
    /// The direction out of the part
    pub out: V3,
}

/// A shape and the wall that it gets
#[derive(Clone, Debug)]
pub struct WallCase {
    /// The shape
    pub part: Solid,
    /// Its faces without a wall
    pub open: Vec<Opening>,
    /// What to do with it
    pub work: WallWork,
    /// How thick the wall is, in mm
    pub wall: f64,
    /// The cells of a grid, or none for the usual ones
    pub cell: Option<f64>,
    /// What it is, for a report
    pub label: String,
}

impl WallCase {
    /// The wall by the exact way, or else from a grid
    pub fn any(&self) -> Result<Walled, WallCaseError> {
        let fine = Tolerance::STANDARD;
        let (s, wall, cell) = (&self.part, self.wall, self.cell);
        let open = || {
            let places: Vec<V3> = self.open.iter().map(|o| o.at).collect();
            s.faces_at(&places, FaceReach::Flat)
        };
        Ok(match self.work {
            WallWork::Inside if self.open.is_empty() => s.any_hollow(wall, fine, cell)?,
            WallWork::Inside => s.any_shell(&open()?, wall, fine, cell)?,
            WallWork::Around => s.any_shell_around(&open()?, wall, fine, cell)?,
            WallWork::Grown => s.any_offset(wall, fine, cell)?,
            WallWork::Shrunk => s.any_offset(-wall, fine, cell)?,
        })
    }

    /// The wall from the old faces
    pub fn exact(&self) -> Result<Solid, WallCaseError> {
        let fine = Tolerance::STANDARD;
        let (s, wall) = (&self.part, self.wall);
        let places: Vec<V3> = self.open.iter().map(|o| o.at).collect();
        Ok(match self.work {
            WallWork::Inside if places.is_empty() => s.hollow(wall, fine)?,
            WallWork::Inside => s.shell(&s.faces_at(&places, FaceReach::Flat)?, wall, fine)?,
            WallWork::Around => {
                s.shell_around(&s.faces_at(&places, FaceReach::Flat)?, wall, fine)?
            }
            WallWork::Grown => s.offset(wall, fine)?,
            WallWork::Shrunk => s.offset(-wall, fine)?,
        })
    }
}

/// Why there is no wall
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WallCaseError {
    /// A shape of the case itself
    Shape(ShapeError),
    /// A place that is on no edge or face
    Pick(InspectError),
    /// A round that the case is made of
    Edge(EdgeError),
    /// A sweep or a loft that the case is made of
    Sweep(SweepError),
    /// A free surface that the case is made of
    Freeform(FreeformError),
    /// The wall
    Wall(OffsetError),
    /// The wall by either way
    AnyWall(WallError),
}

impl From<ShapeError> for WallCaseError {
    fn from(e: ShapeError) -> Self {
        Self::Shape(e)
    }
}

impl From<InspectError> for WallCaseError {
    fn from(e: InspectError) -> Self {
        Self::Pick(e)
    }
}

impl From<EdgeError> for WallCaseError {
    fn from(e: EdgeError) -> Self {
        Self::Edge(e)
    }
}

impl From<SweepError> for WallCaseError {
    fn from(e: SweepError) -> Self {
        Self::Sweep(e)
    }
}

impl From<FreeformError> for WallCaseError {
    fn from(e: FreeformError) -> Self {
        Self::Freeform(e)
    }
}

impl From<WallError> for WallCaseError {
    fn from(e: WallError) -> Self {
        Self::AnyWall(e)
    }
}

impl From<OffsetError> for WallCaseError {
    fn from(e: OffsetError) -> Self {
        Self::Wall(e)
    }
}

impl fmt::Display for WallCaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Shape(e) => e.fmt(f),
            Self::Pick(e) => e.fmt(f),
            Self::Edge(e) => e.fmt(f),
            Self::Sweep(e) => e.fmt(f),
            Self::Freeform(e) => e.fmt(f),
            Self::Wall(e) => e.fmt(f),
            Self::AnyWall(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for WallCaseError {}
