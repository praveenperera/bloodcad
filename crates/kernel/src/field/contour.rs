//! The surface where the distance of a field is zero

use std::ops::Range;

use super::error::{
    FieldError,
    FieldErrorKind::{LeavesGrid, Nothing, Tangled},
};
use super::grid::Grid;
use super::lost::{Apart, surfaces_apart};
use super::pattern::{CELL_EDGES, PATTERNS};
use crate::bounds::Bounds;
use crate::budget::check_triangles;
use crate::ids::{Id, PointId, Side, Table};
use crate::solid::{Solid, Weaving};
use crate::threads::map_all;
use crate::tree::BoxTree;
use crate::vector::{ORIGIN, V3};

/// Crossings stay this part of an edge away from its ends, so that no triangle gets lost to
/// rounding
const EDGE_MARGIN: f64 = 0.01;

/// Smaller pieces of the new surface, in cells, are crumbs if a larger one is within a cell of them
const CRUMB: f64 = 0.5;

/// Values at all places of a grid
#[derive(Clone, Copy)]
pub(crate) struct Samples<'a> {
    pub(crate) grid: Grid,
    pub(crate) values: &'a [f32],
}

/// The surface between two layers of samples
pub(crate) struct Slab {
    pub(crate) points: Vec<V3>,
    /// The corners of its triangles by their numbers among the points of all slabs
    pub(crate) corners: Vec<PointId>,
}

/// The solid of a field. It is `trimmed` if crumbs or pockets were left out, whose places still
/// have the sign of the other side in the field
pub(crate) struct Contour {
    pub(crate) solid: Solid,
    pub(crate) trimmed: bool,
}

/// Where the surface crosses the edge between two samples
pub(crate) fn crossing_between(p: V3, q: V3, a: f32, b: f32) -> V3 {
    let from = f64::from(a);
    let t = (from / (from - f64::from(b))).clamp(EDGE_MARGIN, 1.0 - EDGE_MARGIN);
    p + (q - p) * t
}

/// The places where the surface crosses the edges of a cell, from the values at its corners. The
/// other edges keep what they had
pub(crate) fn cell_crossings(
    grid: Grid,
    [x, y, z]: [usize; 3],
    near: &[f32; 8],
    at: &mut [V3; 12],
) {
    let corner = |k: usize| grid.place([x + (k & 1), y + (k >> 1 & 1), z + (k >> 2)]);
    for (place, &(from, to)) in at.iter_mut().zip(&CELL_EDGES) {
        if (near[from] < 0.0) != (near[to] < 0.0) {
            *place = crossing_between(corner(from), corner(to), near[from], near[to]);
        }
    }
}

/// The pattern of a cell with these values at its corners
pub(crate) fn pattern_of(near: &[f32; 8]) -> usize {
    near.iter()
        .enumerate()
        .fold(0, |full, (k, &v)| full | usize::from(v < 0.0) << k)
}

impl Samples<'_> {
    /// The value at a sample
    #[inline]
    pub(crate) fn at(self, at: [usize; 3]) -> f32 {
        self.values[self.grid.index(at)]
    }

    /// Some outermost sample below `level`
    pub(crate) fn at_rim(self, level: f32) -> Option<V3> {
        let grid = self.grid;
        let [x, y, z] = grid.count;
        for k in 0..z {
            for j in 0..y {
                let is_rim = k == 0 || j == 0 || k + 1 == z || j + 1 == y;
                let step = if is_rim { 1 } else { x - 1 };
                let below = (0..x).step_by(step).find(|&i| self.at([i, j, k]) < level);
                if let Some(i) = below {
                    return Some(grid.place([i, j, k]));
                }
            }
        }
        None
    }

    /// Builds the surface at distance zero
    ///
    /// The result is closed, and its triangles do not pass through each other: each one stays in
    /// its cell, and the ones in a cell are chosen apart
    pub(crate) fn contour(self) -> Result<Contour, FieldError> {
        if let Some(place) = self.at_rim(0.0) {
            return Err(LeavesGrid.at(place));
        }
        let layers: Vec<usize> = (0..self.grid.count[2]).collect();
        let counts = map_all(&layers, |&z| self.crossings_from(z, |_, _| {}))?;
        let mut first = vec![0];
        for count in counts {
            first.push(first[first.len() - 1] + count);
        }
        let count = first[layers.len()];
        if count == 0 {
            return Err(Nothing.into());
        }
        // even the smallest surface, around a single sample, has 8 triangles for 6 points. So this
        // refuses nothing that the count at the end would let pass
        check_triangles(count)?;
        let slabs = map_all(&layers, |&z| self.slab(z, &first))?;
        joined_slabs(slabs, count, self.grid.cell)
    }

    /// Visits the crossings on the edges that start in layer `z` in order, and counts them. `found`
    /// gets the first sample of each edge and its direction
    fn crossings_from(self, z: usize, mut found: impl FnMut([usize; 3], usize)) -> usize {
        let grid = self.grid;
        let [across, deep, high] = grid.count;
        let steps = grid.steps();
        let mut count = 0;
        for y in 0..deep {
            for x in 0..across {
                let i = grid.index([x, y, z]);
                let is_full = self.values[i] < 0.0;
                for (d, has_next) in [x + 1 < across, y + 1 < deep, z + 1 < high]
                    .into_iter()
                    .enumerate()
                {
                    if has_next && (self.values[i + steps[d]] < 0.0) != is_full {
                        found([x, y, z], d);
                        count += 1;
                    }
                }
            }
        }
        count
    }

    /// The number of each crossing on the edges that start in layer `z`, where `first` is that of
    /// the first one. There are three slots per sample
    fn numbered(self, z: usize, first: usize) -> Vec<u32> {
        let [across, deep, _] = self.grid.count;
        let mut ids = vec![0; 3 * across * deep];
        let mut n = first;
        self.crossings_from(z, |[x, y, _], d| {
            ids[3 * (y * across + x) + d] = PointId::new(n).row() as u32;
            n += 1;
        });
        ids
    }

    /// The surface above layer `z`, where `first` has the number of the first point of each layer
    fn slab(self, z: usize, first: &[usize]) -> Result<Slab, FieldError> {
        let grid = self.grid;
        let [across, deep, high] = grid.count;
        let mut out = Slab {
            points: Vec::with_capacity(first[z + 1] - first[z]),
            corners: Vec::new(),
        };
        let is_empty = |z: usize| first[z] == first[z + 1];
        if is_empty(z) && (z + 1 == high || is_empty(z + 1)) {
            return Ok(out);
        }
        self.crossings_from(z, |at, d| {
            let mut next = at;
            next[d] += 1;
            let place =
                crossing_between(grid.place(at), grid.place(next), self.at(at), self.at(next));
            out.points.push(place);
        });
        if z + 1 == high {
            return Ok(out);
        }
        let ids = [
            self.numbered(z, first[z]),
            self.numbered(z + 1, first[z + 1]),
        ];
        let [_, row, layer] = grid.steps();
        let mut at = [ORIGIN; 12];
        for y in 0..deep - 1 {
            for x in 0..across - 1 {
                let i = grid.index([x, y, z]);
                let near: [f32; 8] = std::array::from_fn(|k| {
                    self.values[i + (k & 1) + (k >> 1 & 1) * row + (k >> 2) * layer]
                });
                let full = pattern_of(&near);
                if full == 0 || full == 255 {
                    continue;
                }
                cell_crossings(grid, [x, y, z], &near, &mut at);
                let best = PATTERNS[full]
                    .best(&at)
                    .ok_or_else(|| Tangled.at(grid.place([x, y, z])))?;
                out.corners.extend(best.iter().flatten().map(|&e| {
                    let from = CELL_EDGES[usize::from(e)].0;
                    let sample = (y + (from >> 1 & 1)) * across + x + (from & 1);
                    PointId::new(ids[from >> 2][3 * sample + usize::from(e / 4)] as usize)
                }));
            }
        }
        Ok(out)
    }
}

/// Joins the surfaces between all layers, which have `count` points together
///
/// Loose crumbs and closed pockets below half the volume of a cell are left out where they are
/// within a cell of a larger surface
pub(crate) fn joined_slabs(
    slabs: Vec<Result<Slab, FieldError>>,
    count: usize,
    cell: f64,
) -> Result<Contour, FieldError> {
    let mut points: Table<PointId, V3> = Table::with_capacity(count);
    let mut corners: Table<Side, PointId> = Table::with_capacity(6 * count);
    for slab in slabs {
        let slab = slab?;
        points.extend(slab.points);
        corners.extend(slab.corners);
    }
    let loose = crumbs(&points, &corners, cell);
    let trimmed = loose.is_some();
    if let Some(goes) = loose {
        (points, corners) = without_points(&points, &corners, &goes);
    }
    if corners.is_empty() {
        return Err(Nothing.into());
    }
    check_triangles(corners.len() / 3)?;
    // `Solid::from_triangles` would search for all this again, which takes most of the time for a
    // lattice
    let pair = pairs_of_cells(points.len(), &corners);
    let solid = Solid::from_sides(&points, Weaving { corners, pair }, None);
    let holds_material = solid.volume() > 0.0;
    if !holds_material {
        return Err(Tangled.into());
    }
    Ok(Contour { solid, trimmed })
}

/// The points of separate surfaces around less than [`CRUMB`] cells that are within a cell of a
/// larger one: crumbs that came loose from a sharp corner, and pockets that closed between two
/// walls. One that stands alone is a body that got small, so it stays
fn crumbs(
    points: &Table<PointId, V3>,
    corners: &Table<Side, PointId>,
    cell: f64,
) -> Option<Table<PointId, bool>> {
    let least = CRUMB * cell * cell * cell;
    let Apart { root, volume } = surfaces_apart(points, corners);
    let is_small = |k: PointId| volume[k].abs() < least;
    // the place of each small surface in the list of boxes
    let mut number: Table<PointId, Option<usize>> = Table::filled(points.len(), None);
    let mut boxes: Vec<Bounds> = Vec::new();
    for (p, &k) in root.numbered().filter(|&(_, &k)| is_small(k)) {
        let n = *number[k].get_or_insert_with(|| {
            boxes.push(Bounds::NONE);
            boxes.len() - 1
        });
        boxes[n] = boxes[n].with(points[p]);
    }
    if boxes.is_empty() {
        return None;
    }
    let mut loose = vec![false; boxes.len()];
    let tree = BoxTree::new(boxes.iter().map(|b| b.grown(cell)).collect());
    let (mut stack, mut found) = (Vec::new(), Vec::new());
    for (p, _) in root.numbered().filter(|&(_, &k)| !is_small(k)) {
        found.clear();
        tree.collect(Bounds::point(points[p]), &mut stack, &mut found);
        for &n in &found {
            loose[n as usize] = true;
        }
    }
    loose
        .contains(&true)
        .then(|| root.map(|&k| number[k].is_some_and(|n| loose[n])))
}

/// What is left of a surface without some points and the triangles at them
fn without_points(
    points: &Table<PointId, V3>,
    corners: &Table<Side, PointId>,
    goes: &Table<PointId, bool>,
) -> (Table<PointId, V3>, Table<Side, PointId>) {
    let mut kept = Table::new();
    let now: Table<PointId, Option<PointId>> = points
        .numbered()
        .map(|(p, &at)| (!goes[p]).then(|| kept.push(at)))
        .collect();
    let corners = corners.iter().filter_map(|&c| now[c]).collect();
    (kept, corners)
}

/// Finds the other side of every edge
///
/// Each edge lies on two triangles that run along it in opposite directions, as the cells around it
/// agree on its loops. Few sides leave from one point, so a look at those is enough
fn pairs_of_cells(points: usize, corners: &Table<Side, PointId>) -> Table<Side, Side> {
    let mut first = vec![0; points + 1];
    for c in corners {
        first[c.row() + 1] += 1;
    }
    for p in 0..points {
        first[p + 1] += first[p];
    }
    let mut next = first.clone();
    let mut sides = vec![Side::new(0); corners.len()];
    for (h, c) in corners.numbered() {
        sides[next[c.row()]] = h;
        next[c.row()] += 1;
    }
    let leaving = |p: PointId| -> Range<usize> { first[p.row()]..first[p.row() + 1] };
    corners
        .numbered()
        .map(|(h, &from)| {
            sides[leaving(corners[h.after()])]
                .iter()
                .copied()
                .find(|k| corners[k.after()] == from)
                .expect("the cells around an edge agree on it")
        })
        .collect()
}
