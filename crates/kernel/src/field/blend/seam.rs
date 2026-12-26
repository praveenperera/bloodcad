//! The places near two surfaces at once
//!
//! The filling of a blend lies close to both solids, and that is a small part of the box around
//! them. So only the places near both are sampled, as runs along x. Whatever looks farther out
//! measures that place alone

use std::ops::Range;

use crate::budget::check_budget;
use crate::error::ShapeError;
use crate::field::error::{
    CellLimit, FieldError,
    FieldErrorKind::{self, TooManySamples},
};
use crate::field::facets::facet_gap2;
use crate::field::grid::{Grid, MOST_SAMPLES};
use crate::field::hits::Hits;
use crate::solid::Solid;
use crate::threads::map_all;
use crate::vector::{V3, v3};
use crate::winding::Surrounding;

/// Blocks with this many samples along each side are taken or left out as a whole
pub(super) const SEAM_BLOCK: usize = 4;

/// Most samples in the box around a seam. Its blocks take 67 MB then
pub(super) const MOST_AROUND_SEAM: usize = 4_294_967_296;

/// Most rows of samples in the box around a seam
const MOST_SEAM_ROWS: usize = 16_777_216;

/// A block with more triangles than this around it looks for the nearest one of each place in the
/// tree
const FEW_FACETS: usize = 32;

/// A part of one row of samples
#[derive(Clone, Copy, Debug)]
pub(super) struct SeamRun {
    pub(super) y: usize,
    pub(super) z: usize,
    from: usize,
    to: usize,
    /// The number, among all samples near the seam, of the one at `from`
    pub(super) first: usize,
}

impl SeamRun {
    /// Where the run lies along x
    pub(super) fn places(self) -> Range<usize> {
        self.from..self.to
    }

    /// The numbers of its samples among all that are near the seam
    pub(super) fn numbers(self) -> Range<usize> {
        self.first..self.first + self.to - self.from
    }

    /// The number of its sample at `x`, or `None` beyond its ends
    #[inline]
    pub(super) fn number(self, x: usize) -> Option<usize> {
        (self.from <= x && x < self.to).then(|| self.first + x - self.from)
    }
}

/// How far from two surfaces a place still counts as near their seam
#[derive(Clone, Copy, Debug)]
pub(super) struct SeamReach {
    /// Outside of both solids
    pub(super) out: f64,
    /// Below the surface of both solids joined
    pub(super) root: f64,
}

/// The surfaces that make a seam
#[derive(Clone, Copy)]
pub(super) struct SeamSurfaces<'a> {
    pub(super) p: &'a Surrounding,
    pub(super) q: &'a Surrounding,
    /// Both solids joined, so a face that they share does not count as surface
    pub(super) whole: &'a Surrounding,
}

/// The places of a grid that are near two surfaces, taken in whole blocks
#[derive(Debug)]
pub(super) struct SeamGrid {
    pub(super) grid: Grid,
    /// How many blocks there are along x, y and z
    blocks_along: [usize; 3],
    /// Whether each block counts
    is_near: Vec<bool>,
    /// The first places of the blocks that count
    blocks: Vec<[usize; 3]>,
    pub(super) runs: Vec<SeamRun>,
    /// Where the runs of each row start, and the end of the last one
    starts: Vec<usize>,
    /// How many places are near the seam
    pub(super) count: usize,
}

fn too_many(grid: Grid) -> FieldErrorKind {
    TooManySamples(CellLimit {
        cell: grid.cell,
        fits: None,
    })
}

impl SeamGrid {
    /// Finds the places within reach of the seam, and some around them
    pub(super) fn near(
        grid: Grid,
        surfaces: SeamSurfaces<'_>,
        reach: SeamReach,
    ) -> Result<Self, FieldError> {
        if grid.count[1] * grid.count[2] > MOST_SEAM_ROWS {
            return Err(too_many(grid).into());
        }
        let blocks_along = grid.count.map(|n| n.div_ceil(SEAM_BLOCK));
        let mut out = Self {
            grid,
            blocks_along,
            is_near: vec![false; blocks_along.iter().product()],
            blocks: Vec::new(),
            runs: Vec::new(),
            starts: vec![0],
            count: 0,
        };
        out.find_blocks(surfaces, reach)?;
        out.join_runs();
        Ok(out)
    }

    /// The place of a block in the list of all of them
    #[inline]
    fn block_index(&self, [x, y, z]: [usize; 3]) -> usize {
        let [across, deep, _] = self.blocks_along;
        (z * deep + y) * across + x
    }

    /// Halves cubes of blocks until each is a single block or too far away
    fn find_blocks(
        &mut self,
        SeamSurfaces { p, q, whole }: SeamSurfaces<'_>,
        reach: SeamReach,
    ) -> Result<(), FieldError> {
        let grid = self.grid;
        let widest = self.blocks_along.map(usize::next_power_of_two);
        let widest = widest[0].max(widest[1]).max(widest[2]);
        let mut work = vec![([0, 0, 0], widest)];
        let (mut nodes, mut stack) = (Vec::new(), Vec::new());
        let mut looks = 0usize;
        // a block at the end of the grid has places beyond it that do not count
        let places = |at: [usize; 3]| -> usize {
            (0..3)
                .map(|d| SEAM_BLOCK.min(grid.count[d] - at[d] * SEAM_BLOCK))
                .product()
        };
        let mut count = 0;
        while let Some((at, wide)) = work.pop() {
            if (0..3).any(|d| at[d] >= self.blocks_along[d]) {
                continue;
            }
            looks += 1;
            if looks.is_multiple_of(4096) {
                check_budget()?;
            }
            let half = 0.5 * ((wide * SEAM_BLOCK) as f64 - 1.0);
            let [x, y, z] = at.map(|n| (n * SEAM_BLOCK) as f64 + half);
            let center = grid.first + v3(x, y, z) * grid.cell;
            let around = half * grid.cell * 3f64.sqrt();
            let mut is_within =
                |s: &Surrounding, far: f64| s.nearest2(center, far * far, &mut nodes) < far * far;
            let (far, deep) = (reach.out + around, reach.root + around);
            if !is_within(p, far) || !is_within(q, far) {
                continue;
            }
            if !is_within(whole, deep) && whole.winding(center, &mut stack) > 0.5 {
                continue;
            }
            if wide == 1 {
                let i = self.block_index(at);
                self.is_near[i] = true;
                self.blocks.push(at.map(|n| n * SEAM_BLOCK));
                count += places(at);
                if count > MOST_SAMPLES {
                    return Err(too_many(grid).into());
                }
                continue;
            }
            let next = wide / 2;
            work.extend((0..8).map(|k| {
                let [x, y, z] = at;
                let half = [
                    x + (k & 1) * next,
                    y + (k >> 1 & 1) * next,
                    z + (k >> 2) * next,
                ];
                (half, next)
            }));
        }
        Ok(())
    }

    /// Joins the blocks beside each other to runs, row by row
    fn join_runs(&mut self) {
        let [across, deep, high] = self.grid.count;
        for z in 0..high {
            for y in 0..deep {
                let row = self.block_index([0, y / SEAM_BLOCK, z / SEAM_BLOCK]);
                let near = &self.is_near[row..row + self.blocks_along[0]];
                let mut x = 0;
                while let Some(ahead) = near[x..].iter().position(|&is| is) {
                    let begin = x + ahead;
                    x = near[begin..]
                        .iter()
                        .position(|&is| !is)
                        .map_or(near.len(), |n| begin + n);
                    let (from, to) = (begin * SEAM_BLOCK, across.min(x * SEAM_BLOCK));
                    self.runs.push(SeamRun {
                        y,
                        z,
                        from,
                        to,
                        first: self.count,
                    });
                    self.count += to - from;
                }
                self.starts.push(self.runs.len());
            }
        }
    }

    /// The number of a row of the grid along x
    #[inline]
    pub(super) fn row(&self, y: usize, z: usize) -> usize {
        z * self.grid.count[1] + y
    }

    /// The runs of a row, in rising order
    #[inline]
    pub(super) fn runs_in(&self, row: usize) -> &[SeamRun] {
        &self.runs[self.starts[row]..self.starts[row + 1]]
    }

    /// The run that holds a place
    #[inline]
    pub(super) fn run_at(&self, [x, y, z]: [usize; 3]) -> Option<SeamRun> {
        let runs = self.runs_in(self.row(y, z));
        let run = runs.iter().find(|run| x < run.to)?;
        (x >= run.from).then_some(*run)
    }

    /// The number of a place, or `None` if it is not near the seam
    #[inline]
    pub(super) fn number(&self, at: [usize; 3]) -> Option<usize> {
        self.run_at(at)?.number(at[0])
    }

    /// The place with this number
    pub(super) fn numbered(&self, number: usize) -> [usize; 3] {
        let after = self.runs.partition_point(|run| run.first <= number);
        let run = self.runs[after - 1];
        [run.from + number - run.first, run.y, run.z]
    }

    /// The number of the first place of a layer near the seam
    pub(super) fn first_of(&self, z: usize) -> usize {
        let run = self.starts[z * self.grid.count[1]];
        self.runs.get(run).map_or(self.count, |run| run.first)
    }

    /// Whether a place, which must not be on the rim of the grid, is beside one that is not near
    /// the seam
    pub(super) fn is_last(&self, at: [usize; 3]) -> bool {
        let [i, j, k] = at.map(|n| (n - 1) / SEAM_BLOCK..=(n + 1) / SEAM_BLOCK);
        k.into_iter().any(|z| {
            j.clone().any(|y| {
                i.clone()
                    .any(|x| !self.is_near[self.block_index([x, y, z])])
            })
        })
    }

    /// Works something out for each run, and joins it to one list with a value for every place
    pub(super) fn each_run<T: Send + Copy>(
        &self,
        work: impl Fn(SeamRun) -> Vec<T> + Sync,
    ) -> Result<Vec<T>, ShapeError> {
        Ok(map_all(&self.runs, |&run| work(run))?.concat())
    }

    /// Measures the distance to a solid at every place near the seam
    pub(super) fn side(&self, solid: &Solid, facets: Surrounding) -> Result<SeamSide, ShapeError> {
        let [across, deep, high] = self.grid.count;
        let rows = facets.hits_along(self.grid, 0)?;
        let parts = map_all(&self.blocks, |&block| {
            self.block_distances(solid, &facets, &rows, block)
        })?;
        let mut values = vec![0f32; self.count];
        for (part, &[x, y, z]) in parts.iter().zip(&self.blocks) {
            for (row, found) in part.as_chunks::<SEAM_BLOCK>().0.iter().enumerate() {
                let (y, z) = (y + row % SEAM_BLOCK, z + row / SEAM_BLOCK);
                // a block at the end of the grid has places beyond it
                if y < deep
                    && z < high
                    && let Some(first) = self.number([x, y, z])
                {
                    let wide = SEAM_BLOCK.min(across - x);
                    values[first..first + wide].copy_from_slice(&found[..wide]);
                }
            }
        }
        Ok(SeamSide { facets, values })
    }

    /// The distances at the places of a block, row after row. `rows` are the hits along x
    fn block_distances(
        &self,
        solid: &Solid,
        facets: &Surrounding,
        rows: &Hits,
        [left, front, low]: [usize; 3],
    ) -> Vec<f32> {
        let grid = self.grid;
        let mut out = Vec::with_capacity(SEAM_BLOCK * SEAM_BLOCK * SEAM_BLOCK);
        let mut nodes = Vec::new();
        let half = 0.5 * (SEAM_BLOCK - 1) as f64 * grid.cell;
        let center = grid.place([left, front, low]) + v3(half, half, half);
        // the nearest triangle of each place is at most a diagonal of the block farther from its
        // center than the nearest of all
        let far = facets.nearest2(center, f64::INFINITY, &mut nodes).sqrt() * (1.0 + 1e-9)
            + 2.0 * half * 3f64.sqrt() * (1.0 + 1e-9);
        let mut near = Vec::new();
        let is_few = facets.collect_near(center, far * far, FEW_FACETS, &mut Vec::new(), &mut near);
        for z in low..low + SEAM_BLOCK {
            for y in front..front + SEAM_BLOCK {
                let hits = if y < grid.count[1] && z < grid.count[2] {
                    rows.line(self.row(y, z))
                } else {
                    &[]
                };
                let total: i64 = hits.iter().map(|h| h.turn()).sum();
                let mut ahead = hits.iter().peekable();
                let mut depth = 0;
                let mut last = 2.0 * far;
                for x in left..left + SEAM_BLOCK {
                    let p = grid.place([x, y, z]);
                    let gap2 = if is_few {
                        let gaps = near.iter().map(|&t| facet_gap2(p, facets.triangles[t]));
                        gaps.fold(f64::INFINITY, f64::min)
                    } else {
                        // one step along the row can add no more than its length
                        let most = (last + grid.cell) * 1.000001;
                        let gap2 = facets.nearest2(p, most * most, &mut nodes);
                        last = gap2.sqrt();
                        gap2
                    };
                    while let Some(hit) = ahead.next_if(|hit| hit.at < p.x) {
                        depth += hit.turn();
                    }
                    // a line that comes out of the solid as often as it goes in was counted
                    // without a slip
                    let is_inside = if total == 0 {
                        depth > 0
                    } else {
                        solid.contains(p)
                    };
                    let gap = gap2.sqrt() as f32;
                    out.push(if is_inside { -gap } else { gap });
                }
            }
        }
        out
    }

    /// The cell around a place, and where in it the place lies
    fn spot(&self, p: V3) -> Spot {
        let grid = self.grid;
        let q = (p - grid.first) * (1.0 / grid.cell);
        let [x, y, z] = [
            within_row(q.x, grid.count[0]),
            within_row(q.y, grid.count[1]),
            within_row(q.z, grid.count[2]),
        ];
        let cell = [x, y, z].map(|a| a as usize);
        Spot {
            cell,
            part: [x - cell[0] as f64, y - cell[1] as f64, z - cell[2] as f64],
            nearest: [x, y, z].map(|a| (a + 0.5) as usize),
        }
    }

    /// The sample nearest to a place
    pub(super) fn nearest_sample(&self, p: V3) -> [usize; 3] {
        self.spot(p).nearest
    }

    /// The distance at a place of the grid. One that is not near the seam is measured now
    pub(super) fn at(&self, side: &SeamSide, at: [usize; 3]) -> f64 {
        if let Some(i) = self.number(at) {
            return f64::from(side.values[i]);
        }
        let p = self.grid.place(at);
        let gap = side.facets.nearest2(p, f64::INFINITY, &mut Vec::new());
        let gap = f64::from(gap.sqrt() as f32);
        if side.facets.winding(p, &mut Vec::new()) > 0.5 {
            -gap
        } else {
            gap
        }
    }

    /// The direction in which the distance to a solid grows fastest at a place of the grid, which
    /// must not be on its rim
    pub(super) fn slope_at(&self, side: &SeamSide, [x, y, z]: [usize; 3]) -> V3 {
        unit_or_none(v3(
            self.at(side, [x + 1, y, z]) - self.at(side, [x - 1, y, z]),
            self.at(side, [x, y + 1, z]) - self.at(side, [x, y - 1, z]),
            self.at(side, [x, y, z + 1]) - self.at(side, [x, y, z - 1]),
        ))
    }

    /// The distance to a solid between the samples around a place, and the direction in which it
    /// grows fastest
    ///
    /// The slope is measured over two cells. Between samples that is the same as the mix of their
    /// own slopes
    pub(super) fn look(&self, side: &SeamSide, p: V3) -> Look {
        let spot = self.spot(p);
        let [i, j, k] = spot.cell;
        let count = self.grid.count;
        if (0..3).any(|d| spot.cell[d] == 0 || spot.cell[d] + 2 >= count[d]) {
            return Look {
                gap: self.between(side, p),
                away: V3::default(),
            };
        }
        // the samples around the cell, four along each direction
        let mut near = [0f64; 64];
        for row in 0..16 {
            let (back, up) = (row & 3, row >> 2);
            // the ones at the edges of this block have no part in it
            if (back == 0 || back == 3) && (up == 0 || up == 3) {
                continue;
            }
            let (y, z) = (j + back - 1, k + up - 1);
            let four = &mut near[4 * row..4 * row + 4];
            match self.run_at([i - 1, y, z]) {
                Some(run) if i + 2 < run.to => {
                    let n = run.first + i - 1 - run.from;
                    for (to, &from) in four.iter_mut().zip(&side.values[n..n + 4]) {
                        *to = f64::from(from);
                    }
                }
                _ => {
                    for (d, to) in four.iter_mut().enumerate() {
                        *to = self.at(side, [i + d - 1, y, z]);
                    }
                }
            }
        }
        let [u, v, w] = spot.part;
        let part = |is_far: usize, x: f64| if is_far == 1 { x } else { 1.0 - x };
        let (mut gap, mut way) = (0.0, V3::default());
        for corner in 0..8 {
            let (right, back, up) = (corner & 1, corner >> 1 & 1, corner >> 2);
            let share = part(right, u) * part(back, v) * part(up, w);
            let n = 16 * (up + 1) + 4 * (back + 1) + right + 1;
            gap += share * near[n];
            way = way
                + v3(
                    near[n + 1] - near[n - 1],
                    near[n + 4] - near[n - 4],
                    near[n + 16] - near[n - 16],
                ) * share;
        }
        Look {
            gap,
            away: unit_or_none(way),
        }
    }

    /// The distance at a place from the eight samples around it. Places beyond the grid count as
    /// on its rim
    pub(super) fn between(&self, side: &SeamSide, p: V3) -> f64 {
        let Spot {
            cell: [i, j, k],
            part: [u, v, w],
            ..
        } = self.spot(p);
        let mut sum = 0.0;
        for row in 0..4 {
            let (back, up) = (row & 1, row >> 1);
            let (y, z) = (j + back, k + up);
            let (a, b) = match self.run_at([i, y, z]) {
                Some(run) if i + 1 < run.to => {
                    let n = run.first + i - run.from;
                    (f64::from(side.values[n]), f64::from(side.values[n + 1]))
                }
                _ => (self.at(side, [i, y, z]), self.at(side, [i + 1, y, z])),
            };
            let share = if back == 1 { v } else { 1.0 - v } * if up == 1 { w } else { 1.0 - w };
            sum += share * ((1.0 - u) * a + u * b);
        }
        sum
    }
}

/// The signed distance to one of the solids, with a value for every place of a [`SeamGrid`]
#[derive(Debug)]
pub(super) struct SeamSide {
    facets: Surrounding,
    pub(super) values: Vec<f32>,
}

/// What a place sees of a surface
#[derive(Clone, Copy, Debug)]
pub(super) struct Look {
    /// The signed distance to it
    pub(super) gap: f64,
    /// The direction in which that grows fastest, or nothing where it is the same all around
    pub(super) away: V3,
}

/// A place between the samples of a grid
struct Spot {
    /// The first corner of the cell around it
    cell: [usize; 3],
    /// How far into the cell it lies, from 0 to 1
    part: [f64; 3],
    /// The sample nearest to it
    nearest: [usize; 3],
}

/// A place along a row of samples that has a sample on both sides
#[inline]
fn within_row(x: f64, samples: usize) -> f64 {
    x.clamp(0.0, (samples - 1) as f64 - 1e-9)
}

fn unit_or_none(way: V3) -> V3 {
    if way.len() > 0.0 { way.unit() } else { way }
}
