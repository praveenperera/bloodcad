//! Walls and offsets for solids whose faces the exact way cannot put together
//!
//! The exact way goes first, and the answer always says which one it was

pub(crate) mod grid;
mod left;
mod level;
mod miss;
mod reach;
mod room;

#[cfg(test)]
mod tests;

use std::fmt;

use crate::budget::Limit;
use crate::chosen::ChosenFaces;
use crate::error::{ShapeError, ShapeErrorKind};
use crate::field::error::{FieldError, FieldErrorKind, ThinSpot};
use crate::field::grid::Grid;
use crate::file_mesh::FileMesh;
use crate::ids::{Table, Triangle};
use crate::offset::{LayerEffort, LayerPlace, LayerUse, OffsetError};
use crate::solid::{Shell, Solid};
use crate::tolerance::{Tolerance, is_off};
use crate::vector::v3;
use grid::{check_cell, wall_grid};
use left::{Faces, LEAST_MISSING};
use reach::{ReachSide, WallReach};
use room::{Below, OldSolid, keep_roomy};

/// How far the grid moves for each attempt, in cells
const GRID_SHIFTS: [f64; 3] = [0.0, 0.37, -0.29];

/// Loose pieces below this volume in cubed cells are crumbs. The largest that random parts left had
/// 45
const LOOSE_BIT: f64 = 64.0;

/// How the new faces of a wall or an offset were made
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WallWay {
    /// From the old faces themselves, like [`Solid::shell`] and [`Solid::offset`] do
    Exact,
    /// On a grid
    Grid(GridMade),
}

/// How good new faces from a grid are, in mm
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridMade {
    /// The size of the cells
    pub cell: f64,
    /// No place on a new face is farther than this from its right place. The facets of the old faces
    /// say where that is
    pub error: f64,
    /// How far the narrow parts that are missing reach from the new faces, or 0 if nothing more than
    /// a cell away is missing
    ///
    /// Where no ball with a radius of one cell fits, a grid cannot build a hollow, the gap between
    /// two grown walls or a shrunk part. A wall is thicker there, and a thin post that shrinks is
    /// gone. A wall around a part also loses its tip where it ends at a small angle, and loose bits
    /// of 64 cells or less
    pub left_out: f64,
}

/// A solid, and the way in which its new faces were made
#[derive(Clone, Debug)]
pub struct Walled {
    /// The solid
    pub solid: Solid,
    /// How exact it is
    pub way: WallWay,
}

/// Why neither way gives a wall or an offset
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WallError {
    /// The exact way refuses for a reason that holds for a grid too
    Offset(OffsetError),
    /// The grid refuses
    Field(FieldError),
}

impl From<OffsetError> for WallError {
    fn from(e: OffsetError) -> Self {
        Self::Offset(e)
    }
}

impl From<FieldError> for WallError {
    fn from(e: FieldError) -> Self {
        Self::Field(e)
    }
}

impl From<ShapeError> for WallError {
    fn from(e: ShapeError) -> Self {
        Self::Field(e.into())
    }
}

impl fmt::Display for WallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Offset(e) => e.fmt(f),
            Self::Field(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for WallError {}

/// What to build from a layer over the kept faces of a solid
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WallUse {
    /// The solid without the hollow beyond the layer inside
    Wall,
    /// The layer outside, without the solid
    Around,
    /// The solid with the layer outside
    Grown,
    /// The solid without the layer inside
    Shrunk,
}

impl WallUse {
    fn side(self) -> ReachSide {
        match self {
            Self::Around | Self::Grown => ReachSide::Outside,
            Self::Wall | Self::Shrunk => ReachSide::Inside,
        }
    }

    fn exact(self) -> LayerUse {
        match self {
            Self::Wall => LayerUse::Wall,
            Self::Around => LayerUse::Around,
            Self::Grown => LayerUse::Grown,
            Self::Shrunk => LayerUse::Shrunk,
        }
    }

    /// What becomes of the solid below a layer on the outside
    fn below(self) -> Below {
        if self == Self::Around {
            Below::Leaves
        } else {
            Below::Stays
        }
    }
}

impl Solid {
    /// Hollows any solid out, also where [`Solid::shell`] refuses
    ///
    /// Goes the way of `shell` first. Where that fails with
    /// [`NoExactWall`](OffsetError::NoExactWall), could take a minute, or makes a solid that no file
    /// can hold, the hollow comes from a grid, and everything outside stays exact. [`Walled::way`]
    /// says which one it was
    ///
    /// The cells of the grid are a quarter of the thickness, up to half of it for a large part, and
    /// smaller for a thick wall on a small one. Give `cell` for another size, half of the thickness
    /// at most
    pub fn any_shell(
        &self,
        open: &ChosenFaces,
        thickness: f64,
        tolerance: Tolerance,
        cell: Option<f64>,
    ) -> Result<Walled, WallError> {
        let size = AnySize {
            depth: thickness,
            tolerance,
            cell,
        };
        self.any_layer(&self.all_but(open)?, WallUse::Wall, size)
    }

    /// Hollows any solid out and leaves the space inside closed, also where [`Solid::hollow`]
    /// refuses
    ///
    /// It works like [`Solid::any_shell`]
    pub fn any_hollow(
        &self,
        thickness: f64,
        tolerance: Tolerance,
        cell: Option<f64>,
    ) -> Result<Walled, WallError> {
        let size = AnySize {
            depth: thickness,
            tolerance,
            cell,
        };
        self.any_layer(&self.all_kept(), WallUse::Wall, size)
    }

    /// Puts a wall around the outside of any solid and takes the solid away, also where
    /// [`Solid::shell_around`] refuses
    ///
    /// It works like [`Solid::any_shell`]. The inside of the wall is exact, and its outside and ends
    /// come from the grid
    pub fn any_shell_around(
        &self,
        open: &ChosenFaces,
        thickness: f64,
        tolerance: Tolerance,
        cell: Option<f64>,
    ) -> Result<Walled, WallError> {
        let size = AnySize {
            depth: thickness,
            tolerance,
            cell,
        };
        self.any_layer(&self.all_but(open)?, WallUse::Around, size)
    }

    /// Moves the whole surface of any solid outward, or inward for a negative distance, also where
    /// [`Solid::offset`] refuses
    ///
    /// It works like [`Solid::any_shell`], but the whole surface comes from the grid, and edges that
    /// stay sharp in an exact offset are rounded by up to a cell
    pub fn any_offset(
        &self,
        distance: f64,
        tolerance: Tolerance,
        cell: Option<f64>,
    ) -> Result<Walled, WallError> {
        let size = AnySize {
            depth: distance.abs(),
            tolerance,
            cell,
        };
        check_cell(size.depth, cell)?;
        if is_off(distance) {
            return Ok(Walled {
                solid: self.clone(),
                way: WallWay::Exact,
            });
        }
        let what = if distance > 0.0 {
            WallUse::Grown
        } else {
            WallUse::Shrunk
        };
        self.any_layer(&self.all_kept(), what, size)
    }

    /// Goes the exact way as long as that takes seconds, and else over a grid
    fn any_layer(
        &self,
        kept: &Table<Triangle, bool>,
        what: WallUse,
        size: AnySize,
    ) -> Result<Walled, WallError> {
        check_cell(size.depth, size.cell)?;
        let place = LayerPlace {
            solid: self,
            kept,
            distance: what.side().sign() * size.depth,
            tolerance: size.tolerance,
        };
        let exact = place.made_into(what.exact(), LayerEffort::Limited);
        match self.if_built(exact)? {
            Some(solid) => Ok(Walled {
                solid,
                way: WallWay::Exact,
            }),
            None => Ok(self.layer_on_grid(kept, what, size.depth, size.cell)?),
        }
    }

    /// The solid of the exact way, or none where a grid can help. All other refusals hold for both
    /// ways
    fn if_built(&self, made: Result<Self, OffsetError>) -> Result<Option<Self>, OffsetError> {
        match made {
            // a grid does not help if the part itself is what a file cannot hold
            Ok(solid) => Ok((solid.fits_file() || !self.fits_file()).then_some(solid)),
            Err(OffsetError::NoExactWall(_) | OffsetError::TooLarge) => Ok(None),
            // the steps of the exact way can also fail in the kernel
            Err(OffsetError::Shape(e))
                if matches!(e.kind, ShapeErrorKind::Tangled | ShapeErrorKind::InsideOut) =>
            {
                Ok(None)
            }
            Err(e) => Err(e),
        }
    }

    /// Whether the numbers of an STL file keep the surface closed and free of crossings
    fn fits_file(&self) -> bool {
        FileMesh::new([self]).is_ok()
    }

    /// Builds what the exact way does, with the far side of the layer from a grid
    ///
    /// Where the grid lies does not show in the result, but it decides where the new faces cross the
    /// old ones. So it moves a little when they do so too close to a corner for a file
    fn layer_on_grid(
        &self,
        kept: &Table<Triangle, bool>,
        what: WallUse,
        depth: f64,
        cell: Option<f64>,
    ) -> Result<Walled, FieldError> {
        let side = what.side();
        let grid = wall_grid(
            self.bounds().grown(depth * side.sign().max(0.0)),
            depth,
            cell,
        )?;
        let reach = WallReach::new(self, kept, side, depth, grid.cell);
        let mut worst = FieldError::from(FieldErrorKind::Tangled);
        for by in GRID_SHIFTS {
            let shift = v3(by, 0.6 * by, 0.3 * by) * grid.cell;
            let moved = Grid {
                first: grid.first + shift,
                ..grid
            };
            match reach.build(self, kept, what, moved) {
                Ok(made) if made.solid.fits_file() => return Ok(made),
                Ok(_) => {}
                Err(e) if e.is_tangled() => worst = e,
                Err(e) => return Err(e),
            }
        }
        Err(worst)
    }
}

/// The size of a layer, and how it is made
#[derive(Clone, Copy, Debug)]
struct AnySize {
    depth: f64,
    /// For the exact way
    tolerance: Tolerance,
    /// For the grid
    cell: Option<f64>,
}

impl FieldError {
    /// Whether another place of the grid can help
    fn is_tangled(self) -> bool {
        matches!(
            self.kind,
            FieldErrorKind::Tangled | FieldErrorKind::Shape(ShapeErrorKind::Tangled)
        )
    }
}

impl WallReach {
    fn build(
        &self,
        s: &Solid,
        kept: &Table<Triangle, bool>,
        what: WallUse,
        grid: Grid,
    ) -> Result<Walled, FieldError> {
        let cell = grid.cell;
        let facets = s.facets();
        // farther away than any rule looks, only the side matters
        let rows = facets.hits_along(grid, 0)?;
        let values = s.signed_on(&facets, grid, &rows, self.far_off(cell))?;
        let old = OldSolid {
            grid,
            values: &values,
        };
        let has_room = |room: &crate::field::Field| room.values().iter().any(|&v| v < 0.0);
        let mut room = self.beyond(&old, what.below())?;
        if !has_room(&room) {
            return Err(FieldErrorKind::Nothing.into());
        }
        let wanted = room.values().to_vec();
        keep_roomy(&mut room)?;
        if !has_room(&room) {
            return Err(FieldErrorKind::TooThin(ThinSpot {
                cell,
                thickness: None,
            })
            .into());
        }
        let closed = if what == WallUse::Wall {
            self.closed_openings(s, kept, &room)?
        } else {
            Vec::new()
        };
        if self.is_outside() {
            self.turn_into_layer(&mut room, &old, what.below())?;
        }
        let far = room.to_solid()?;
        let faces = Faces {
            old: &facets,
            far: &far.facets(),
        };
        let mut left_out = self.left_out(&room, &wanted, &old, faces, &closed)?;
        let Kept { solid, gone } = match what {
            WallUse::Wall => s.cut(&far)?.without_crumbs(s, cell)?,
            WallUse::Around => far.cut(s)?.without_crumbs(s, cell)?,
            WallUse::Grown | WallUse::Shrunk => Kept {
                solid: far,
                gone: 0.0,
            },
        };
        if gone > LEAST_MISSING * cell {
            left_out = left_out.max(gone);
        }
        let error = self.error_of(&solid, &facets, cell)?;
        // the solid itself says how far off it can be, which a missing part adds to
        let off = error.max(left_out) + s.blur_under(kept);
        Ok(Walled {
            solid: solid.with_blur_raised(off),
            way: WallWay::Grid(GridMade {
                cell,
                error,
                left_out,
            }),
        })
    }
}

/// What is left of a solid without its crumbs
struct Kept {
    solid: Solid,
    /// How far they reached from it, or 0 without any
    gone: f64,
}

impl Solid {
    /// Takes away the loose bits that a cut leaves beside an open face in an inner corner, where a
    /// layer can end within a cell of the old surface. `of` is the solid from before, and its own
    /// small pieces stay. A small hollow stays too, as somebody asked for it
    fn without_crumbs(self, of: &Self, cell: f64) -> Result<Kept, Limit> {
        let shells = self.shells();
        let whole = |solid| Kept { solid, gone: 0.0 };
        if shells.count == 1 {
            return Ok(whole(self));
        }
        let own = of.closed_surfaces().into_iter().map(|c| c.volume);
        let limit = own
            .filter(|&v| v > 0.0)
            .fold(LOOSE_BIT * cell * cell * cell, f64::min);
        let is_crumb: Table<Shell, bool> = self
            .closed_surfaces()
            .iter()
            .map(|c| c.volume > 0.0 && c.volume < limit * (1.0 - 1e-9))
            .collect();
        let (gone, kept): (Vec<Triangle>, Vec<Triangle>) =
            self.triangles().partition(|&t| is_crumb[shells.of[t]]);
        if gone.is_empty() || kept.is_empty() {
            return Ok(whole(self));
        }
        let solid = self.part_of(&kept)?;
        let faces = solid.facets();
        let mut stack = Vec::new();
        let far = gone
            .iter()
            .flat_map(|&t| self.triangle(t))
            .map(|p| faces.nearest2(p, 1e18, &mut stack))
            .fold(0.0, f64::max);
        Ok(Kept {
            solid,
            gone: far.sqrt(),
        })
    }
}
