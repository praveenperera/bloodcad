//! Where the lines of samples of a grid pass through a surface

use crate::budget::check_budget;
use crate::error::ShapeError;
use crate::field::grid::Grid;
use crate::solid::parts;
use crate::threads::map_all;
use crate::vector::V3;
use crate::winding::Surrounding;

/// Where a line of samples passes through a triangle
#[derive(Clone, Copy, Debug)]
pub(crate) struct Hit {
    pub(crate) at: f64,
    /// Whether the line goes in there, and not out
    pub(crate) enters: bool,
    pub(crate) triangle: u32,
}

impl Hit {
    /// By how much the line is deeper in the surface after it
    #[inline]
    pub(crate) fn turn(self) -> i64 {
        if self.enters { 1 } else { -1 }
    }
}

/// The hits of all lines along one direction, in rising order
#[derive(Debug)]
pub(crate) struct Hits {
    /// Where the hits of each line start, and the end of the last one
    first: Vec<usize>,
    hits: Vec<Hit>,
}

impl Hits {
    /// How many lines there are
    pub(crate) fn lines(&self) -> usize {
        self.first.len() - 1
    }

    /// The hits of one line
    #[inline]
    pub(crate) fn line(&self, r: usize) -> &[Hit] {
        &self.hits[self.first[r]..self.first[r + 1]]
    }
}

/// On which side of the line from `a` to `b` a place lies: 1 for left and -1 for right
///
/// A place on the line counts as moved a little along u, and even less along v. The two triangles
/// at an edge get opposite answers, so a line through an edge or a corner is counted once and never
/// missed
fn side_of(a: [f64; 2], b: [f64; 2], at: [f64; 2]) -> i8 {
    // the order of the ends must not change how the numbers are rounded
    if a[0] > b[0] || a[0] == b[0] && a[1] > b[1] {
        return -side_of(b, a, at);
    }
    let s = (b[0] - a[0]) * (at[1] - a[1]) - (b[1] - a[1]) * (at[0] - a[0]);
    if s > 0.0 {
        1
    } else if s < 0.0 {
        -1
    } else if b[1] < a[1] {
        1
    } else if b[1] > a[1] {
        -1
    } else {
        i8::from(b[0] > a[0])
    }
}

/// The lines whose coordinate lies between two numbers, and a little more to be safe
fn lines_between(
    low: f64,
    high: f64,
    first: f64,
    cell: f64,
    count: usize,
) -> std::ops::Range<usize> {
    let from = ((low - first) / cell - 1e-6).ceil().max(0.0);
    let end = (((high - first) / cell + 1e-6).floor() + 1.0).min(count as f64);
    if end > from {
        from as usize..end as usize
    } else {
        0..0
    }
}

impl Surrounding {
    /// The hits of the lines along x, y and z
    pub(crate) fn hits_on(&self, grid: Grid) -> Result<[Hits; 3], ShapeError> {
        let hits = map_all(&[0, 1, 2], |&d| self.hits_along(grid, d))?;
        let hits = hits.into_iter().collect::<Result<Vec<_>, _>>()?;
        Ok(hits.try_into().expect("each direction gave its hits"))
    }

    /// Finds every hit of the lines of samples along direction `d`
    pub(crate) fn hits_along(&self, grid: Grid, d: usize) -> Result<Hits, ShapeError> {
        let (u, v) = ((d + 1) % 3, (d + 2) % 3);
        let first = parts(grid.first);
        let mut found: Vec<(usize, Hit)> = Vec::new();
        for (number, &triangle) in (0u32..).zip(&self.triangles) {
            if number.is_multiple_of(4096) {
                check_budget()?;
            }
            let [a, b, c] = triangle;
            let n = parts((b - a).cross(c - a));
            if n[d] == 0.0 {
                continue;
            }
            let [a, b, c] = triangle.map(parts);
            let ends = |k: usize| (a[k].min(b[k]).min(c[k]), a[k].max(b[k]).max(c[k]));
            let lines = |k: usize| {
                let (low, high) = ends(k);
                lines_between(low, high, first[k], grid.cell, grid.count[k])
            };
            let (lowest, highest) = ends(d);
            let columns = lines(u);
            for j in lines(v) {
                for i in columns.clone() {
                    let at = [
                        first[u] + i as f64 * grid.cell,
                        first[v] + j as f64 * grid.cell,
                    ];
                    let side = |p: [f64; 3], q: [f64; 3]| side_of([p[u], p[v]], [q[u], q[v]], at);
                    let s = side(a, b);
                    if s == 0 || side(b, c) != s || side(c, a) != s {
                        continue;
                    }
                    let height = a[d] - (n[u] * (at[0] - a[u]) + n[v] * (at[1] - a[v])) / n[d];
                    let hit = Hit {
                        at: height.clamp(lowest, highest),
                        enters: s < 0,
                        triangle: number,
                    };
                    found.push((j * grid.count[u] + i, hit));
                }
            }
        }
        Ok(sorted_by_line(&found, grid.count[u] * grid.count[v]))
    }
}

/// Puts the hits of each line together and in rising order
fn sorted_by_line(found: &[(usize, Hit)], lines: usize) -> Hits {
    let mut first = vec![0; lines + 1];
    for (r, _) in found {
        first[r + 1] += 1;
    }
    for r in 0..lines {
        first[r + 1] += first[r];
    }
    let mut next = first.clone();
    let blank = Hit {
        at: 0.0,
        enters: false,
        triangle: 0,
    };
    let mut hits = vec![blank; found.len()];
    for &(r, hit) in found {
        // most lines have few hits, so each one moves to its place among them right away
        let mut k = next[r];
        while k > first[r] && hits[k - 1].at > hit.at {
            hits[k] = hits[k - 1];
            k -= 1;
        }
        hits[k] = hit;
        next[r] += 1;
    }
    Hits { first, hits }
}

/// The place on line `r` along direction `d` that has the coordinate `at` along it
pub(crate) fn on_line(grid: Grid, d: usize, r: usize, at: f64) -> V3 {
    let (u, v) = ((d + 1) % 3, (d + 2) % 3);
    let across = grid.count[u];
    let first = parts(grid.first);
    let mut p = [0.0; 3];
    p[d] = at;
    p[u] = first[u] + (r % across) as f64 * grid.cell;
    p[v] = first[v] + (r / across) as f64 * grid.cell;
    crate::solid::of_parts(p)
}
