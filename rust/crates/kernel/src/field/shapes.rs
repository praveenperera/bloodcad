//! Operations on solids by way of a field
//!
//! They take time and round edges, but do not depend on how the triangles of the solids lie on each
//! other

use super::error::{FieldError, FieldErrorKind::BadSize};
use super::grid::{Grid, Sampling};
use super::{Field, is_in_reach};
use crate::implicit::Implicit;
use crate::solid::Solid;

/// Material in either solid, by way of a field. brepjs calls this `voxelBoolean` with `union`
///
/// [`Solid::union`] keeps edges sharp and is the better choice for most parts
pub fn voxel_union(p: &Solid, q: &Solid, sampling: Sampling) -> Result<Solid, FieldError> {
    let grid = Grid::over(p.bounds().join(q.bounds()), sampling)?;
    let mut f = p.sampled_on(grid)?;
    f.union(&q.sampled_on(grid)?)?;
    f.to_solid()
}

/// Material in `p` and not in `tool`, by way of a field. brepjs calls this `voxelBoolean` with
/// `difference`
pub fn voxel_cut(p: &Solid, tool: &Solid, sampling: Sampling) -> Result<Solid, FieldError> {
    let mut f = p.to_field(sampling)?;
    f.cut(&tool.sampled_near(f.grid, p.bounds())?)?;
    f.to_solid()
}

/// Material in both solids, by way of a field. brepjs calls this `voxelBoolean` with
/// `intersection`
pub fn voxel_intersect(p: &Solid, q: &Solid, sampling: Sampling) -> Result<Solid, FieldError> {
    let mut f = p.sampled_near(Grid::over(p.bounds(), sampling)?, q.bounds())?;
    f.intersect(&q.sampled_near(f.grid, p.bounds())?)?;
    f.to_solid()
}

impl Solid {
    /// Grows a solid by a distance and rounds its outer edges, or shrinks it for a distance below
    /// zero. brepjs calls this `offsetShape` and `offsetMesh`
    pub fn voxel_offset(&self, distance: f64, sampling: Sampling) -> Result<Self, FieldError> {
        if !is_in_reach(distance) {
            return Err(BadSize.into());
        }
        let room = self.bounds().grown(distance.max(0.0));
        let mut f = self.sampled_on(Grid::over(room, sampling)?)?;
        f.offset(distance)?;
        f.to_solid()
    }

    /// Hollows a solid and leaves a wall that goes inward from the surface. The cavity has no
    /// opening, and a wall that leaves none is refused. brepjs calls this `shellShape` and
    /// `shellMesh`
    pub fn voxel_shell(&self, wall: f64, sampling: Sampling) -> Result<Self, FieldError> {
        let mut f = self.to_field(sampling)?;
        f.shell(wall)?;
        f.to_solid()
    }

    /// Keeps the part of a lattice inside a solid. brepjs calls this `latticeInfillShape` and
    /// `latticeInfill`
    ///
    /// The lattice ends where the solid did, without a skin. [`Solid::infilled`] adds one
    pub fn latticed(&self, lattice: &Implicit, sampling: Sampling) -> Result<Self, FieldError> {
        let mut f = self.to_field(sampling)?;
        f.intersect(&lattice.sampled_on(f.grid)?)?;
        f.to_solid()
    }

    /// Replaces the inside of a solid by a lattice and keeps a closed wall around it
    ///
    /// Fails when the wall or the lattice is thinner than two cells
    pub fn infilled(
        &self,
        lattice: &Implicit,
        wall: f64,
        sampling: Sampling,
    ) -> Result<Self, FieldError> {
        let mut whole: Field = self.to_field(sampling)?;
        let mut skin = whole.skin(wall)?;
        whole.intersect(&lattice.sampled_on(whole.grid)?)?;
        skin.union(&whole)?;
        skin.to_solid()
    }
}
