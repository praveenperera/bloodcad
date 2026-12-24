//! The surface of values that are known only near a seam

use super::seam::{SeamGrid, SeamRun};
use crate::budget::check_triangles;
use crate::field::contour::{Slab, cell_crossings, crossing_between, joined_slabs, pattern_of};
use crate::field::error::{
    FieldError,
    FieldErrorKind::{Nothing, Tangled},
};
use crate::field::pattern::{CELL_EDGES, PATTERNS};
use crate::ids::{Id, PointId};
use crate::solid::Solid;
use crate::threads::map_all;
use crate::vector::ORIGIN;

/// Walks along four rows at once: the one at `y, z` and those at `y + 1, z`, at `y, z + 1` and at
/// `y + 1, z + 1`
struct RowWalk<'a> {
    rows: [&'a [SeamRun]; 4],
}

impl RowWalk<'_> {
    /// The run around `x` in row `k`. `x` must not go down from one call to the next
    #[inline]
    fn run(&mut self, k: usize, x: usize) -> Option<SeamRun> {
        while let [run, rest @ ..] = self.rows[k] {
            if x < run.places().end {
                return (run.places().start <= x).then_some(*run);
            }
            self.rows[k] = rest;
        }
        None
    }

    /// The number of the place at `x` in row `k`
    #[inline]
    fn number(&mut self, k: usize, x: usize) -> Option<usize> {
        self.run(k, x)?.number(x)
    }

    /// The number of the place at `x` in row `k`, if the one after it is near the seam too
    #[inline]
    fn pair(&mut self, k: usize, x: usize) -> Option<usize> {
        let run = self.run(k, x)?;
        run.number(x + 1).map(|next| next - 1)
    }
}

impl SeamGrid {
    /// The surface where the values pass zero. All places that are not near the seam count as
    /// outside, and so has to count each one for which [`SeamGrid::is_last`] holds
    pub(super) fn to_solid(&self, values: &[f32]) -> Result<Solid, FieldError> {
        let layers: Vec<usize> = (0..self.grid.count[2]).collect();
        let counts = map_all(&layers, |&z| {
            let mut count = 0;
            self.crossings_from(values, z, |_, _, _| count += 1);
            count
        })?;
        let mut first = vec![0];
        for count in counts {
            first.push(first[first.len() - 1] + count);
        }
        let count = first[layers.len()];
        if count == 0 {
            return Err(Nothing.into());
        }
        // even the smallest surface, around a single sample, has 8 triangles for 6 points
        check_triangles(count)?;
        let slabs = map_all(&layers, |&z| self.slab(values, z, &first))?;
        Ok(joined_slabs(slabs, count, self.grid.cell)?.solid)
    }

    fn walk(&self, y: usize, z: usize) -> RowWalk<'_> {
        let [_, deep, high] = self.grid.count;
        RowWalk {
            rows: std::array::from_fn(|k| {
                let (y, z) = (y + (k & 1), z + (k >> 1));
                if y < deep && z < high {
                    self.runs_in(self.row(y, z))
                } else {
                    &[]
                }
            }),
        }
    }

    /// Visits the crossings on the edges that go up from the places of a layer, in order. `found`
    /// gets the place, the direction of the edge and the numbers of both ends
    fn crossings_from(
        &self,
        values: &[f32],
        z: usize,
        mut found: impl FnMut([usize; 3], usize, [usize; 2]),
    ) {
        for y in 0..self.grid.count[1] {
            let mut walk = self.walk(y, z);
            for &run in self.runs_in(self.row(y, z)) {
                for (x, i) in run.places().zip(run.numbers()) {
                    let is_full = values[i] < 0.0;
                    // what is beyond the run is outside, and so is its last place
                    let next = [run.number(x + 1), walk.number(1, x), walk.number(2, x)];
                    for (d, j) in next.into_iter().enumerate() {
                        if let Some(j) = j
                            && (values[j] < 0.0) != is_full
                        {
                            found([x, y, z], d, [i, j]);
                        }
                    }
                }
            }
        }
    }

    /// The numbers of the points on the edges that go up from the places of layer `z`, where
    /// `first` is that of the first one. There are three slots per place
    fn numbered_points(&self, values: &[f32], z: usize, first: usize) -> Vec<u32> {
        let base = self.first_of(z);
        let end = if z + 1 < self.grid.count[2] {
            self.first_of(z + 1)
        } else {
            self.count
        };
        let mut ids = vec![0; 3 * (end - base)];
        let mut n = first;
        self.crossings_from(values, z, |_, d, [i, _]| {
            ids[3 * (i - base) + d] = PointId::new(n).row() as u32;
            n += 1;
        });
        ids
    }

    /// The points on the edges that go up from layer `z`, and the surface between it and the next
    /// one. `first` has the number of the first point of each layer
    fn slab(&self, values: &[f32], z: usize, first: &[usize]) -> Result<Slab, FieldError> {
        let grid = self.grid;
        let is_highest = z + 1 == grid.count[2];
        let mut out = Slab {
            points: Vec::with_capacity(first[z + 1] - first[z]),
            corners: Vec::new(),
        };
        let is_empty = |z: usize| first[z] == first[z + 1];
        if is_empty(z) && (is_highest || is_empty(z + 1)) {
            return Ok(out);
        }
        self.crossings_from(values, z, |at, d, [i, j]| {
            let mut next = at;
            next[d] += 1;
            let ends = [grid.place(at), grid.place(next)];
            out.points
                .push(crossing_between(ends[0], ends[1], values[i], values[j]));
        });
        if is_highest {
            return Ok(out);
        }
        let ids = [
            self.numbered_points(values, z, first[z]),
            self.numbered_points(values, z + 1, first[z + 1]),
        ];
        let bases = [self.first_of(z), self.first_of(z + 1)];
        let mut at = [ORIGIN; 12];
        for y in 0..grid.count[1] {
            let mut walk = self.walk(y, z);
            for &run in self.runs_in(self.row(y, z)) {
                for x in run.places() {
                    // a cell that is not whole has only places outside
                    let rows = [0, 1, 2, 3].map(|k| walk.pair(k, x));
                    let [Some(a), Some(b), Some(c), Some(d)] = rows else {
                        continue;
                    };
                    let own = [a, b, c, d];
                    let near: [f32; 8] = std::array::from_fn(|k| values[own[k >> 1] + (k & 1)]);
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
                        let layer = from >> 2;
                        let sample = own[from >> 1] + (from & 1) - bases[layer];
                        PointId::new(ids[layer][3 * sample + usize::from(e / 4)] as usize)
                    }));
                }
            }
        }
        Ok(out)
    }
}
