//! Shapes as distances on a grid of samples
//!
//! A field does what no exact step can: it joins, hollows and grows shapes however their triangles
//! lie, and builds one closed surface at the end. In return it rounds edges by up to a cell, and
//! the solid says so with [`Solid::grid_error`]. Work runs on all threads, and the result is the
//! same for any number of them

mod blend;
pub(crate) mod contour;
pub(crate) mod error;
pub(crate) mod facets;
pub(crate) mod grid;
pub(crate) mod hits;
mod left;
mod lost;
mod mesh;
mod pattern;
mod shapes;
#[cfg(test)]
mod tests;

pub use blend::Blend;
pub(crate) use blend::nearest::{BallPlace, Nearest};
pub use mesh::ThinParts;
pub use shapes::{voxel_cut, voxel_intersect, voxel_union};

use crate::bounds::Bounds;
use crate::error::ShapeError;
use crate::solid::Solid;
use crate::threads::fill_rows;
use crate::tolerance::REACH;
use crate::vector::V3;
use crate::winding::Surrounding;
use contour::{Contour, Samples};
use error::{
    FieldError,
    FieldErrorKind::{BadSize, DifferentGrids, LeavesGrid, Nothing, TooThin},
    ThinSpot,
};
use grid::{Grid, Sampling};
use hits::Hits;
use left::Remains;
use lost::Skin;

/// A wall needs this many cells to come out with its thickness
pub(crate) const CELLS_PER_WALL: f64 = 2.0;

/// The surface of a field lies at most this many cells off its shape, which is the diagonal of one
///
/// Each triangle stays in a cell with material on one corner and air on another, so the shape has
/// some of its surface in the same cell
pub(crate) const CELLS_OFF: f64 = 1.732_050_807_568_877_2;

/// On which side of the surface a value is the true distance to it
///
/// A union keeps the distance outside but not in the material behind a joint, and an intersection
/// the other way around. An outward offset needs the outside, an inward one the inside
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Exact {
    pub(crate) inside: bool,
    pub(crate) outside: bool,
}

impl Exact {
    pub(crate) const BOTH: Self = Self {
        inside: true,
        outside: true,
    };
    pub(crate) const NEITHER: Self = Self {
        inside: false,
        outside: false,
    };
}

/// A signed distance at every place of a grid
///
/// Combinations, offsets and shells change it in place, and [`Field::to_solid`] builds the surface
/// once at the end. A step that fails leaves it as it was. The field knows where a step has spoiled
/// its distances and measures them again before an offset or shell that needs them. brepjs calls
/// this a voxel field
#[derive(Clone, Debug)]
pub struct Field {
    grid: Grid,
    /// Below zero in the material
    values: Vec<f32>,
    exact: Exact,
    /// How many cells the surface may lie off the shape that was asked for
    cells_off: f64,
}

/// Whether a length is above zero and within reach
pub(crate) fn is_size(x: f64) -> bool {
    x > 0.0 && x <= REACH
}

/// Whether a length of any sign is a number within reach
pub(crate) fn is_in_reach(x: f64) -> bool {
    x.abs() <= REACH
}

impl Field {
    pub(crate) fn new(grid: Grid, values: Vec<f32>, exact: Exact) -> Self {
        debug_assert_eq!(values.len(), grid.samples());
        Self {
            grid,
            values,
            exact,
            cells_off: CELLS_OFF,
        }
    }

    /// The grid of the field
    pub fn grid(&self) -> Grid {
        self.grid
    }

    /// The value at each sample, below zero in the material
    pub(crate) fn values(&self) -> &[f32] {
        &self.values
    }

    /// The value at a place between the samples
    pub(crate) fn at(&self, p: V3) -> f64 {
        self.grid.between(&self.values, p)
    }

    /// Changes the values of each row along x, by the number of the row
    pub(crate) fn change_rows(
        &mut self,
        work: impl Fn(usize, &mut [f32]) + Sync,
    ) -> Result<(), ShapeError> {
        fill_rows(&mut self.values, self.grid.count[0], work)
    }

    fn samples(&self) -> Samples<'_> {
        Samples {
            grid: self.grid,
            values: &self.values,
        }
    }

    /// Changes every value on its own
    fn change(&mut self, now: impl Fn(f32) -> f32 + Sync) -> Result<(), ShapeError> {
        self.change_rows(|_, out| {
            for v in out {
                *v = now(*v);
            }
        })
    }

    /// Changes every value by the one of another field at the same place
    fn combine(
        &mut self,
        other: &Self,
        exact: Exact,
        both: impl Fn(f32, f32) -> f32 + Sync,
    ) -> Result<(), FieldError> {
        if self.grid != other.grid {
            return Err(DifferentGrids.into());
        }
        let row = self.grid.count[0];
        let mut values = vec![0.0; self.values.len()];
        fill_rows(&mut values, row, |r, out| {
            let of = r * row..(r + 1) * row;
            let pairs = self.values[of.clone()].iter().zip(&other.values[of]);
            for (v, (&a, &b)) in out.iter_mut().zip(pairs) {
                *v = both(a, b);
            }
        })?;
        self.values = values;
        self.exact = exact;
        self.cells_off = self.cells_off.max(other.cells_off);
        Ok(())
    }

    /// Adds the material of another field on the same grid
    pub fn union(&mut self, other: &Self) -> Result<(), FieldError> {
        let exact = Exact {
            inside: false,
            outside: self.exact.outside && other.exact.outside,
        };
        self.combine(other, exact, f32::min)
    }

    /// Keeps only the material that another field on the same grid has too
    pub fn intersect(&mut self, other: &Self) -> Result<(), FieldError> {
        let exact = Exact {
            inside: self.exact.inside && other.exact.inside,
            outside: false,
        };
        self.combine(other, exact, f32::max)
    }

    /// Removes the material of another field on the same grid
    pub fn cut(&mut self, tool: &Self) -> Result<(), FieldError> {
        let exact = Exact {
            inside: self.exact.inside && tool.exact.outside,
            outside: false,
        };
        self.combine(tool, exact, |a, b| a.max(-b))
    }

    /// Grows the material, or shrinks it for a distance below zero
    ///
    /// Growing by some distance and shrinking by the same closes narrow gaps. The other order
    /// removes thin parts. Fails when the grid has no room left around the result, or when a wall,
    /// bar or gap stays that is too thin for the cells
    pub fn offset(&mut self, distance: f64) -> Result<(), FieldError> {
        if !is_in_reach(distance) {
            return Err(BadSize.into());
        }
        if distance == 0.0 {
            return Ok(());
        }
        let by = distance as f32;
        let grows = distance > 0.0;
        let mut next = if grows {
            self.with_distances(self.exact.outside)?
        } else {
            self.with_distances(self.exact.inside)?
        };
        // material at the rim would hide where the surface goes
        if let Some(place) = next.samples().at_rim(by) {
            return Err(LeavesGrid.at(place));
        }
        // growing closes gaps, and shrinking takes walls away
        let part = if grows {
            Remains::Air
        } else {
            Remains::Material
        };
        if let Some(thin) = next.samples().thin_left(distance, part)? {
            return Err(thin.error(self.grid.cell));
        }
        next.change(|v| v - by)?;
        next.exact = Exact {
            inside: !grows,
            outside: grows,
        };
        *self = next;
        Ok(())
    }

    /// Hollows the material and leaves a wall of this thickness, measured inward from the surface
    ///
    /// Fails when the wall is thinner than two cells, and when it leaves no cavity or one too thin
    /// for the grid
    pub fn shell(&mut self, wall: f64) -> Result<(), FieldError> {
        let next = self.wall_in(wall)?;
        if let Some(thin) = next.samples().thin_left(-wall, Remains::Material)? {
            return Err(thin.error(self.grid.cell));
        }
        let by = wall as f32;
        if !next.values.iter().any(|&v| v < -by) {
            return Err(Nothing.into());
        }
        *self = next.hollowed(wall)?;
        Ok(())
    }

    /// Hollows the material like [`Field::shell`]. Infill needs no cavity where the walls meet
    fn skin(&self, wall: f64) -> Result<Self, FieldError> {
        Ok(self.wall_in(wall)?.hollowed(wall)?)
    }

    /// The field with true distances in the material, for a wall that is thick enough
    fn wall_in(&self, wall: f64) -> Result<Self, FieldError> {
        if !is_size(wall) {
            return Err(BadSize.into());
        }
        check_thickness(wall, self.grid.cell)?;
        self.with_distances(self.exact.inside)
    }

    fn hollowed(mut self, wall: f64) -> Result<Self, ShapeError> {
        let by = wall as f32;
        self.change(|v| v.max(-(v + by)))?;
        self.exact.inside = false;
        Ok(self)
    }

    /// The same field, with its distances measured again unless they are still true
    fn with_distances(&self, are_true: bool) -> Result<Self, FieldError> {
        let mut next = self.clone();
        if !are_true {
            next.values = self.measured()?;
            next.cells_off += CELLS_OFF;
        }
        Ok(next)
    }

    /// Measures the distance to the surface again at every place and leaves the surface where it is
    ///
    /// Offsets and shells do this when they need it. brepjs calls it `reinit`
    pub fn measure(&mut self) -> Result<(), FieldError> {
        let mut next = self.with_distances(self.exact == Exact::BOTH)?;
        next.exact = Exact::BOTH;
        *self = next;
        Ok(())
    }

    /// The distance to the surface at every place, measured from its triangles
    fn measured(&self) -> Result<Vec<f32>, FieldError> {
        let Contour { solid, trimmed } = self.samples().contour()?;
        let facets = solid.facets();
        if trimmed {
            // the signs of the field would bring back what was left out
            let rows = facets.hits_along(self.grid, 0)?;
            return Ok(solid.signed_on(&facets, self.grid, &rows, f64::INFINITY)?);
        }
        let mut far = facets.distances_on(self.grid, f64::INFINITY)?;
        let row = self.grid.count[0];
        // the sign stays as it is, as it says which side of the surface a place is on
        fill_rows(&mut far, row, |r, out| {
            for (v, &old) in out.iter_mut().zip(&self.values[r * row..]) {
                if old < 0.0 {
                    *v = -*v;
                }
            }
        })?;
        Ok(far)
    }

    /// Builds the surface at distance zero. brepjs calls this `contour`
    ///
    /// The result is closed, and its triangles do not pass through each other. Loose crumbs and
    /// closed pockets below half the volume of a cell are left out where they are within a cell of
    /// a larger surface. Fails when nothing is left or when material reaches the rim of the grid
    pub fn to_solid(&self) -> Result<Solid, FieldError> {
        let made = self.samples().contour()?.solid;
        Ok(made.with_blur(self.cells_off * self.grid.cell))
    }
}

/// Fails for a wall of less than two cells
pub(crate) fn check_thickness(thickness: f64, cell: f64) -> Result<(), FieldError> {
    if thickness < CELLS_PER_WALL * cell * (1.0 - 1e-9) {
        return Err(TooThin(ThinSpot {
            cell,
            thickness: Some(thickness),
        })
        .into());
    }
    Ok(())
}

impl Solid {
    /// Samples the distance to a solid. brepjs calls this `voxelFieldFromShape`
    pub fn to_field(&self, sampling: Sampling) -> Result<Field, FieldError> {
        self.sampled_on(Grid::over(self.bounds(), sampling)?)
    }

    /// Samples the distance to a solid on a grid. Parts outside of the grid are left out
    ///
    /// Fails when a wall, bar or gap of the solid falls between the samples
    pub fn sampled_on(&self, grid: Grid) -> Result<Field, FieldError> {
        self.sampled_near(grid, grid.bounds())
    }

    /// Samples like [`Solid::sampled_on`], but walls and gaps outside of `within` may fall between
    /// the samples
    fn sampled_near(&self, grid: Grid, within: Bounds) -> Result<Field, FieldError> {
        let facets = self.facets();
        let hits = facets.hits_on(grid)?;
        let values = self.signed_on(&facets, grid, &hits[0], f64::INFINITY)?;
        let samples = Samples {
            grid,
            values: &values,
        };
        let speck = facets.speck(self.points(), self.corners(), grid.cell, within);
        let lost = match speck {
            Some(speck) => Some(speck),
            None => facets.lost(samples, &hits, Skin::Closed, within)?,
        };
        if let Some(lost) = lost {
            return Err(lost.error(grid.cell));
        }
        Ok(Field::new(grid, values, Exact::BOTH))
    }

    /// The distance at every place of a grid, below zero in the solid. `rows` are the hits along x.
    /// Places farther away than `far` get `far`
    pub(crate) fn signed_on(
        &self,
        facets: &Surrounding,
        grid: Grid,
        rows: &Hits,
        far: f64,
    ) -> Result<Vec<f32>, ShapeError> {
        let mut values = facets.distances_on(grid, far)?;
        fill_rows(&mut values, grid.count[0], |r, out| {
            let line = rows.line(r);
            let total: i64 = line.iter().map(|h| h.turn()).sum();
            let mut depth = 0;
            let mut ahead = line.iter().peekable();
            for (value, p) in out.iter_mut().zip(grid.row(r)) {
                while let Some(hit) = ahead.next_if(|h| h.at < p.x) {
                    depth += hit.turn();
                }
                // a line that comes out of the solid as often as it goes in was counted without a
                // slip
                let is_inside = if total == 0 {
                    depth > 0
                } else {
                    self.winding_at(p) > 0.5
                };
                if is_inside {
                    *value = -*value;
                }
            }
        })?;
        Ok(values)
    }
}
