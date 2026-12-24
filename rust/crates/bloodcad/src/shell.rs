//! Walls of even thickness, and faces that move

use bloodcad_kernel::{
    self as kernel, GridWall, NoExactWall, OffsetError, Tolerance, WallError, WallTrouble,
};
use bloodcad_units::{Angle, Length};

use crate::face::Faces;
use crate::fault::{Fault, FaultCode, FaultPlace, Result};
use crate::field::InGridStep;
use crate::place::Plane;
use crate::solid::Solid;

/// How the new faces of a wall or an offset were made
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WallWay {
    /// From the faces of the part, like the exact steps do
    Exact,
    /// On a grid
    Grid {
        /// The size of its cells
        cell: Length,
        /// No place on a new face is farther than this from its right place
        error: Length,
        /// How far the narrow parts that are missing reach from the new faces, or 0 where nothing
        /// farther than a cell away is missing
        ///
        /// A hollow, a gap between two walls or a post narrower than two cells cannot come from a
        /// grid. A wall is thicker there, and a thin post that shrinks is gone
        left_out: Length,
    },
}

/// A part with a wall or an offset, and how it came about
#[derive(Clone, Debug)]
pub struct Walled {
    /// The part
    pub solid: Solid,
    /// How exact it is
    pub way: WallWay,
}

/// Walls, plates and offsets. They keep one distance from the old faces, and round where a corner is
/// farther away than that
impl Solid {
    /// Hollows it out and leaves a wall inside its surface
    ///
    /// The `open` faces get no wall, so the hollow opens there
    pub fn shell(&self, open: impl Into<Faces>, thickness: Length) -> Result<Self> {
        let made = self
            .0
            .shell(&open.into().0, thickness.in_mm(), Tolerance::STANDARD);
        made.on_faces("shell")
    }

    /// Hollows it out and leaves the space inside closed
    ///
    /// A printer needs a way out for powder or resin, or walls that carry the top of the hollow
    pub fn hollow(&self, thickness: Length) -> Result<Self> {
        let made = self.0.hollow(thickness.in_mm(), Tolerance::STANDARD);
        made.on_faces("hollow")
    }

    /// Puts a wall around the outside of it and takes the part itself away, as for a case or a mold
    ///
    /// The `open` faces get no wall, and the wall ends in line with them
    pub fn shell_around(&self, open: impl Into<Faces>, thickness: Length) -> Result<Self> {
        let made = self
            .0
            .shell_around(&open.into().0, thickness.in_mm(), Tolerance::STANDARD);
        made.on_faces("shell around")
    }

    /// Moves the whole surface outward, or inward for a distance below zero
    ///
    /// Outer edges get rounds when it grows, and inner ones when it shrinks. For room around a part
    /// that goes into another one
    pub fn offset(&self, distance: Length) -> Result<Self> {
        let made = self.0.offset(distance.in_mm(), Tolerance::STANDARD);
        made.on_faces("offset")
    }

    /// Makes a plate out of faces, on their outside or for a thickness below zero inside of the part
    ///
    /// The plate is a part of its own
    pub fn thicken(&self, faces: impl Into<Faces>, thickness: Length) -> Result<Self> {
        let made = self
            .0
            .thicken(&faces.into().0, thickness.in_mm(), Tolerance::STANDARD);
        made.on_faces("thicken")
    }

    /// Moves faces outward, or inward for a distance below zero
    ///
    /// The faces around them grow or shrink to meet them, and edges stay sharp. What goes on
    /// without an edge from a chosen face moves with it. For more room in a hole, or a taller boss
    pub fn move_faces(&self, faces: impl Into<Faces>, distance: Length) -> Result<Self> {
        self.move_all_faces(faces, distance, Length::ZERO)
    }

    /// Moves faces by one distance and all others by another one, outward or for a distance below
    /// zero inward
    pub fn move_all_faces(
        &self,
        faces: impl Into<Faces>,
        distance: Length,
        others: Length,
    ) -> Result<Self> {
        let made = self
            .0
            .move_faces(&faces.into().0, distance.in_mm(), others.in_mm());
        made.on_faces("move faces")
    }

    /// Tilts faces for a mold, around the line where each of them meets the neutral plane
    ///
    /// The neutral plane faces the way in which the mold opens. A positive angle makes the part
    /// narrower in that direction. Round faces turn into cones, and the faces keep their names.
    /// Faces square to the direction cannot tilt and are refused
    pub fn draft(&self, faces: impl Into<Faces>, neutral: Plane, angle: Angle) -> Result<Self> {
        let made = self.0.draft(&faces.into().0, neutral.0, angle.in_degrees());
        made.on_faces("draft")
    }

    /// Hollows any part out, also where [`shell`](Self::shell) refuses
    ///
    /// The exact way goes first. Where it does not work or could take a minute, the hollow comes
    /// from a grid, and everything outside stays exact. [`Walled::way`] says which one it was. The
    /// cells are about a quarter of the thickness, or as large as `cell` says, up to half of it
    pub fn any_shell(
        &self,
        open: impl Into<Faces>,
        thickness: Length,
        cell: Option<Length>,
    ) -> Result<Walled> {
        let (wall, cell) = (thickness.in_mm(), cell.map(Length::in_mm));
        let made = self
            .0
            .any_shell(&open.into().0, wall, Tolerance::STANDARD, cell);
        made.on_any_way("any shell")
    }

    /// Hollows any part out and leaves the space inside closed, like [`any_shell`](Self::any_shell)
    pub fn any_hollow(&self, thickness: Length, cell: Option<Length>) -> Result<Walled> {
        let (wall, cell) = (thickness.in_mm(), cell.map(Length::in_mm));
        let made = self.0.any_hollow(wall, Tolerance::STANDARD, cell);
        made.on_any_way("any hollow")
    }

    /// Puts a wall around any part and takes the part away, like [`any_shell`](Self::any_shell)
    ///
    /// The inside of the wall is always exact
    pub fn any_shell_around(
        &self,
        open: impl Into<Faces>,
        thickness: Length,
        cell: Option<Length>,
    ) -> Result<Walled> {
        let (wall, cell) = (thickness.in_mm(), cell.map(Length::in_mm));
        let made = self
            .0
            .any_shell_around(&open.into().0, wall, Tolerance::STANDARD, cell);
        made.on_any_way("any shell around")
    }

    /// Moves the whole surface of any part, like [`any_shell`](Self::any_shell)
    ///
    /// From a grid, all of the surface is new, and edges are rounded by up to a cell
    pub fn any_offset(&self, distance: Length, cell: Option<Length>) -> Result<Walled> {
        let (by, cell) = (distance.in_mm(), cell.map(Length::in_mm));
        let made = self.0.any_offset(by, Tolerance::STANDARD, cell);
        made.on_any_way("any offset")
    }
}

trait OnFaces {
    fn on_faces(self, step: &str) -> Result<Solid>;
}

impl OnFaces for std::result::Result<kernel::Solid, OffsetError> {
    fn on_faces(self, step: &str) -> Result<Solid> {
        self.map(Solid::from_kernel)
            .map_err(|e| Fault::of_offset(step, e))
    }
}

trait OnAnyWay {
    fn on_any_way(self, step: &str) -> Result<Walled>;
}

impl OnAnyWay for std::result::Result<kernel::Walled, WallError> {
    fn on_any_way(self, step: &str) -> Result<Walled> {
        let made = match self {
            Ok(made) => made,
            Err(WallError::Offset(e)) => return Err(Fault::of_offset(step, e)),
            Err(WallError::Field(e)) => return Err(e).on_grid(step),
        };
        let way = match made.way {
            kernel::WallWay::Exact => WallWay::Exact,
            kernel::WallWay::Grid(grid) => WallWay::Grid {
                cell: Length::mm(grid.cell),
                error: Length::mm(grid.error),
                left_out: Length::mm(grid.left_out),
            },
        };
        Ok(Walled {
            solid: Solid::from_kernel(made.solid),
            way,
        })
    }
}

impl Fault {
    fn of_offset(step: &str, e: OffsetError) -> Self {
        let fault = |code| Self::new(code, step, e.to_string());
        match e {
            OffsetError::Shape(e) => Self::of_shape(step, e),
            OffsetError::BadSize => fault(FaultCode::BadSize),
            OffsetError::NoFaces => {
                fault(FaultCode::EmptyList).hint("leave at least one face for the wall")
            }
            OffsetError::TooLarge => fault(FaultCode::NoWallRoom).hint("use a smaller size"),
            OffsetError::BadEdge => fault(FaultCode::BadEdge).hint("use another thickness"),
            OffsetError::PartedCorner(at) => Self::new(
                FaultCode::NoWallRoom,
                step,
                "the faces around a corner do not meet in a point once they have moved",
            )
            .at(FaultPlace::Space(at.into()))
            .hint("move all faces around the corner by the same distance"),
            OffsetError::NoExactWall(wall) => Self::of_no_exact_wall(step, wall),
        }
    }

    fn of_no_exact_wall(step: &str, wall: NoExactWall) -> Self {
        let fault = |reason: &str| Self::new(FaultCode::NoExactWall, step, reason);
        let (call, size) = match wall.instead {
            GridWall::Shell(size) => ("any_shell", Some(size)),
            GridWall::Hollow(size) => ("any_hollow", Some(size)),
            GridWall::ShellAround(size) => ("any_shell_around", Some(size)),
            GridWall::Offset(size) => ("any_offset", Some(size.abs())),
            GridWall::Thicker => ("", None),
        };
        let fault = match wall.why {
            WallTrouble::Uneven { place, by } => {
                let how = if by > 0.0 { "too thick" } else { "too thin" };
                let fault = fault(&format!("the wall would be {how} at one place"))
                    .at(FaultPlace::Space(place.into()));
                match size {
                    Some(size) => {
                        // a wall that is missing altogether has no thickness
                        let found = (size + by).max(0.0);
                        fault.measured(Length::mm(found), Length::mm(size))
                    }
                    None => fault,
                }
            }
            WallTrouble::Beyond { place } => fault("the wall would come out beside an open face")
                .at(FaultPlace::Space(place.into())),
            WallTrouble::Apart => fault("the pieces over the single faces do not join to one wall"),
        };
        if size.is_some() {
            fault.hint(format!(
                "`{call}` builds it on a grid and says how far off it is"
            ))
        } else {
            fault.hint("use a thicker wall, or split the part, as no grid is fine enough either")
        }
    }
}
