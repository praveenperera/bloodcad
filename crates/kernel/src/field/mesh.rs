//! Fields of meshes that need not be closed

use std::f64::consts::PI;

use super::contour::Samples;
use super::error::{
    FieldError,
    FieldErrorKind::{BadSize, EmptyMesh},
};
use super::grid::{Grid, Sampling};
use super::lost::Skin;
use super::{Exact, Field};
use crate::bounds::Bounds;
use crate::error::ShapeError;
use crate::ids::{Id, Triangle};
use crate::mesh::{Mesh, volume_inside};
use crate::solid::{Solid, solid_angle};
use crate::threads::{fill_rows, map_all};
use crate::vector::V3;
use crate::winding::Surrounding;

/// What to do with walls, bars, gaps and small bodies that are too thin for the cells
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThinParts {
    /// Fail with [`FieldErrorKind::TooThin`](super::error::FieldErrorKind::TooThin)
    #[default]
    Refuse,
    /// Go on without them. They get lost, close up or break into pieces, and nothing tells where
    LeaveOut,
}

/// How many places are looked at for each surface, and for all together at most about
const VIEWS: usize = 32;
const ALL_VIEWS: usize = 100_000;
/// How far they lie in front of a triangle, as a share of its size
const IN_FRONT: f64 = 0.001;
/// A place in front of a triangle that faces the wrong way has a number below this
const WRONG_WAY: f64 = -0.6;
/// For a surface alone, distances up to this many cells are enough at most samples. It has to be
/// more than one
const NEAR: f64 = 2.0;
/// The skin over a hole lies where the number goes through one half, so its place is as sure as the
/// number is. This moves it by about a five hundredth of the width of the hole
const SKIN_ERROR: f64 = 0.002;

impl Mesh {
    /// How often a surface surrounds each place: 1 inside and 0 outside of a closed one that faces
    /// out
    ///
    /// A mesh with holes gives numbers in between, and a place on the surface has no fixed one. The
    /// time grows with the number of places times the number of triangles
    pub fn winding_numbers(&self, places: &[V3]) -> Result<Vec<f64>, FieldError> {
        if let Some(p) = places.iter().find(|p| !p.is_in_reach()) {
            return Err(if p.is_finite() {
                BadSize.at(*p)
            } else {
                BadSize.into()
            });
        }
        if self.triangles().is_empty() {
            return Err(EmptyMesh.into());
        }
        let around =
            |&p: &V3| self.places().fold(0.0, |sum, t| sum + solid_angle(t, p)) / (4.0 * PI);
        Ok(map_all(places, around)?)
    }

    /// Whether the winding number of each place is above one half. brepjs calls this
    /// `pointsInside`
    ///
    /// This also answers for a mesh with holes, as if a skin were stretched over each of them
    pub fn surrounds(&self, places: &[V3]) -> Result<Vec<bool>, FieldError> {
        let numbers = self.winding_numbers(places)?;
        Ok(numbers.into_iter().map(|w| w > 0.5).collect())
    }

    /// Samples the distance to a mesh that may have holes
    pub fn to_field(&self, sampling: Sampling) -> Result<Field, FieldError> {
        self.sampled_on(self.grid_over(sampling)?)
    }

    /// Samples the distance to a mesh that may have holes. brepjs calls this `voxelField`
    ///
    /// Places that the mesh surrounds by more than half count as inside, also when it faces
    /// inward. A hole is closed by a smooth skin, which ends at the box around the mesh. Fails when
    /// a wall, bar or gap of the mesh falls between the samples
    pub fn sampled_on(&self, grid: Grid) -> Result<Field, FieldError> {
        self.sampled(grid, ThinParts::Refuse, f64::INFINITY)
    }

    /// Builds a solid from a mesh with holes, flipped, doubled or crossing triangles. brepjs calls
    /// this `repairMesh`
    ///
    /// The whole surface is new, so sharp edges are rounded by up to 0.9 of a cell. Models from
    /// scans and games nearly always have parts that are too thin for the cells, which `thin` can
    /// leave out
    pub fn voxel_repair(&self, sampling: Sampling, thin: ThinParts) -> Result<Solid, FieldError> {
        let grid = self.grid_over(sampling)?;
        self.facing_out()?
            .sampled(grid, thin, NEAR * grid.cell)?
            .to_solid()
    }

    /// A grid around the triangles
    fn grid_over(&self, sampling: Sampling) -> Result<Grid, FieldError> {
        let bounds = self.bounds().map_err(|_| EmptyMesh)?;
        Grid::over(bounds, sampling)
    }

    /// Samples whose distance is more than `far` may get less, unless the surface passes next to
    /// them. The side of each sample stays the same, and so does the surface
    fn sampled(&self, grid: Grid, thin: ThinParts, far: f64) -> Result<Field, FieldError> {
        if self.triangles().is_empty() {
            return Err(EmptyMesh.into());
        }
        if thin == ThinParts::Refuse {
            let closed =
                Solid::from_triangles(self.points().clone(), self.triangles().to_vec(), None);
            // counting lines through a closed surface is faster and exact, but looks for what is
            // lost
            if let Ok(s) = closed {
                return s.sampled_on(grid);
            }
        }
        let facets = self.facets();
        let row = grid.count[0];
        let mut turns = vec![0f32; grid.samples()];
        fill_rows(&mut turns, row, |r, out| {
            let mut stack = Vec::new();
            for (turn, p) in out.iter_mut().zip(grid.row(r)) {
                *turn = facets.winding(p, &mut stack).abs() as f32;
            }
        })?;
        let gaps = facets.distances_on(grid, far)?;
        let skin = facets.skin_over(grid, &turns, &gaps)?;
        let ends = facets.nodes[0].bounds;
        let turns = Samples {
            grid,
            values: &skin,
        };
        let mut values = vec![0f32; grid.samples()];
        fill_rows(&mut values, row, |r, out| {
            let mut stack = Vec::new();
            for ((x, value), p) in out.iter_mut().enumerate().zip(grid.row(r)) {
                let at = [x, r % grid.count[1], r / grid.count[1]];
                let mut gap = gaps[r * row + x];
                // the skin over a hole can be far from all triangles
                if gap >= far as f32 && is_beside_skin(turns, at) {
                    gap = facets.nearest2(p, f64::INFINITY, &mut stack).sqrt() as f32;
                }
                *value = skinned(turns, at, f64::from(gap), ends, p) as f32;
            }
        })?;
        if thin == ThinParts::Refuse {
            let hits = facets.hits_on(grid)?;
            let samples = Samples {
                grid,
                values: &values,
            };
            let corners = self.corners();
            let speck = facets.speck(self.points(), &corners, grid.cell, grid.bounds());
            let lost = match speck {
                Some(speck) => Some(speck),
                None => facets.lost(samples, &hits, Skin::Open, grid.bounds())?,
            };
            if let Some(lost) = lost {
                return Err(lost.error(grid.cell));
            }
        }
        Ok(Field::new(grid, values, Exact::NEITHER))
    }

    /// The same triangles, where neighbors face alike and no surface is inside out. Unchanged where
    /// a surface has only one side
    ///
    /// The winding numbers of bodies that overlap cancel out when one of them is inside out
    fn facing_out(&self) -> Result<Self, ShapeError> {
        let Ok(mut alike) = self.facing_alike() else {
            return Ok(self.clone());
        };
        let patches = alike.patches();
        let each = (ALL_VIEWS / patches.len().max(1)).clamp(1, VIEWS);
        let places: Vec<[V3; 3]> = alike.places().collect();
        // a little in front of some triangles of every surface. In front of one that faces out
        // nothing surrounds the place, or bodies that face out do
        let mut views = Vec::new();
        for (patch, mine) in patches.numbered() {
            let n = each.min(mine.len());
            for k in 0..n {
                let [a, b, c] = places[mine[k * mine.len() / n].row()];
                let across = (b - a).cross(c - a);
                if across.len() == 0.0 {
                    continue;
                }
                let step = across.unit() * (IN_FRONT * across.len().sqrt());
                views.push((patch, (a + b + c) * (1.0 / 3.0) + step));
            }
        }
        let facets = alike.facets();
        let turns = map_all(&views, |&(_, p)| {
            facets.winding_beside([WRONG_WAY; 2], p, &mut Vec::new())
        })?;
        // how many places of each patch there are, and at how many of them it is the wrong way
        let mut found = patches.map(|_| (0, 0));
        for (&(patch, _), turn) in views.iter().zip(turns) {
            let (seen, wrong) = &mut found[patch];
            *seen += 1;
            *wrong += usize::from(turn < WRONG_WAY);
        }
        let mut turns_over = vec![false; places.len()];
        for (patch, mine) in patches.numbered() {
            let (seen, wrong) = found[patch];
            // only a part of the views tells against a good body that runs into one that is inside
            // out, and all of them against a cavity
            let is_over =
                seen > 0 && (wrong == seen || 10 * wrong > seen && holds_less(&places, mine));
            if is_over {
                for t in mine {
                    turns_over[t.row()] = true;
                }
            }
        }
        alike.turn_over(|t| turns_over[t.row()]);
        Ok(alike)
    }
}

impl Surrounding {
    /// The numbers of the samples, surer around the skin that is stretched over holes
    fn skin_over(&self, grid: Grid, turns: &[f32], gaps: &[f32]) -> Result<Vec<f32>, ShapeError> {
        let (row, sheet) = (grid.count[0], grid.count[0] * grid.count[1]);
        let rough = Samples {
            grid,
            values: turns,
        };
        let place = |k: usize| [k % row, k / row % grid.count[1], k / sheet];
        let mut is_skin = vec![false; turns.len()];
        fill_rows(&mut is_skin, row, |r, out| {
            for (x, is_skin) in out.iter_mut().enumerate() {
                let k = r * row + x;
                *is_skin = f64::from(gaps[k]) > grid.cell && is_beside_skin(rough, place(k));
            }
        })?;
        let mut sure = turns.to_vec();
        fill_rows(&mut sure, row, |r, out| {
            let mut stack = Vec::new();
            for ((x, turn), p) in out.iter_mut().enumerate().zip(grid.row(r)) {
                let at = place(r * row + x);
                // the slope at a sample asks the ones beside it
                let counts = |[x, y, z]: [usize; 3]| is_skin[x + row * y + sheet * z];
                if counts(at) || (0..3).any(|d| beside(grid, at, d).into_iter().any(counts)) {
                    *turn = self.winding_within(SKIN_ERROR, p, &mut stack).abs() as f32;
                }
            }
        })?;
        Ok(sure)
    }
}

/// Whether triangles enclose less than nothing, as those of a body that is inside out do
fn holds_less(places: &[[V3; 3]], triangles: &[Triangle]) -> bool {
    let own = || triangles.iter().map(|t| places[t.row()]);
    let middle = own().flatten().fold(Bounds::NONE, Bounds::with).center();
    volume_inside(own(), middle) < 0.0
}

/// The distance to a mesh at a sample, or to the skin that is stretched over its holes
///
/// `turns` says how often the mesh surrounds each sample, `gap` is the distance to the nearest
/// triangle, and `ends` the box around all of them
fn skinned(turns: Samples<'_>, at: [usize; 3], gap: f64, ends: Bounds, p: V3) -> f64 {
    let level = 0.5 - f64::from(turns.at(at));
    // the number jumps at a triangle and changes smoothly across a hole, where the skin goes
    // through one half. Its slope tells how far away that is
    let far = if gap > turns.grid.cell {
        gap.min(level.abs() / slope(turns, at).max(1e-9))
    } else {
        gap
    };
    if level >= 0.0 {
        return far;
    }
    // nothing of the shape can lie beyond the outermost points, so the skin over a hole there ends
    // flat
    let (low, high) = (ends.low - p, p - ends.high);
    let beyond = low
        .x
        .max(low.y)
        .max(low.z)
        .max(high.x)
        .max(high.y)
        .max(high.z);
    (-far).max(beyond)
}

/// Whether one of the next samples lies on the other side of the skin
fn is_beside_skin(turns: Samples<'_>, at: [usize; 3]) -> bool {
    let is_inside = |at| turns.at(at) > 0.5;
    (0..3).any(|d| {
        let [down, up] = beside(turns.grid, at, d);
        is_inside(down) != is_inside(at) || is_inside(up) != is_inside(at)
    })
}

/// The samples before and after one, or that one itself at the rim
fn beside(grid: Grid, at: [usize; 3], d: usize) -> [[usize; 3]; 2] {
    let (mut down, mut up) = (at, at);
    down[d] = at[d].saturating_sub(1);
    up[d] = (at[d] + 1).min(grid.count[d] - 1);
    [down, up]
}

/// How fast a value changes per mm at a sample
fn slope(of: Samples<'_>, at: [usize; 3]) -> f64 {
    let grid = of.grid;
    let changes: [f64; 3] = std::array::from_fn(|d| {
        let [down, up] = beside(grid, at, d);
        let wide = (up[d] - down[d]) as f64 * grid.cell;
        (f64::from(of.at(up)) - f64::from(of.at(down))) / wide
    });
    changes.iter().fold(0.0, |sum, d| sum + d * d).sqrt()
}
