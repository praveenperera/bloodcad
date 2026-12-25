//! Where the material of two parts is in the same place

use std::sync::Arc;

use bloodcad_kernel::{Bounds, V3, v3};

use crate::camera::Camera;
use crate::error::SheetError;
use crate::mesh::{Mesh, bounds_of};
use crate::part::Part;
use crate::raster::Patch;

/// Shorter common stretches of a ray do not count, in mm
///
/// Parts that touch agree only up to rounding, and round surfaces that fit are made of flat pieces
pub const LEAST_OVERLAP: f64 = 0.05;

/// Rays along the longer side of the searched box
const RAYS: f64 = 256.0;

/// Most places where the rays of one direction pass a surface. They take 1.6 GB
const MOST_HITS: usize = 100_000_000;

/// Two parts with material in the same place
#[derive(Clone, Debug)]
pub struct Overlap {
    pub(crate) first: Arc<str>,
    pub(crate) second: Arc<str>,
    /// The middle of the box around the common material
    pub middle: V3,
    /// The size of that box in mm
    pub size: V3,
    /// An estimate of the common volume in mm³
    pub volume: f64,
    /// The stretches of rays in common material
    pub(crate) strokes: Vec<[V3; 2]>,
    /// Between neighboring strokes, in mm
    pub(crate) spacing: f64,
}

impl Overlap {
    /// The names of the two parts
    pub fn names(&self) -> [&str; 2] {
        [&self.first, &self.second]
    }

    /// Searches with rays along x, y and z where the boxes of both parts meet
    ///
    /// An overlap counts when neighboring rays find it. One that is smaller than a hundredth of the
    /// common box in two directions may be missed
    pub(crate) fn between(a: &Part, b: &Part) -> Result<Option<Self>, SheetError> {
        let window = Bounds {
            low: a.bounds.low.high(b.bounds.low),
            high: a.bounds.high.low(b.bounds.high),
        };
        let side = window.size();
        if side.x < LEAST_OVERLAP || side.y < LEAST_OVERLAP || side.z < LEAST_OVERLAP {
            return Ok(None);
        }
        let whole = a.bounds.join(b.bounds).size().len();
        let mut strokes = Vec::new();
        let (mut best, mut wide) = (Common::default(), 0.0_f64);
        for toward in [v3(1.0, 0.0, 0.0), v3(0.0, -1.0, 0.0), v3(0.0, 0.0, 1.0)] {
            let rays = Rays::through(window, Camera::from(toward), whole);
            wide = wide.max(rays.cell);
            let common = rays.common(&a.mesh, &b.mesh, &mut strokes)?;
            // the direction that sees the largest side measures best, as only one or two rows of
            // rays go through a thin layer from its edge
            if common.stretches > best.stretches {
                best = common;
            }
        }
        if strokes.is_empty() {
            return Ok(None);
        }
        let around = bounds_of(strokes.iter().flatten().copied());
        Ok(Some(Self {
            first: a.name.clone(),
            second: b.name.clone(),
            middle: around.center(),
            size: around.size(),
            volume: best.volume,
            strokes,
            spacing: 2.0 * wide,
        }))
    }
}

/// What the rays of one direction find in both parts at once
#[derive(Clone, Copy, Default)]
struct Common {
    /// How many stretches of rays run through both
    stretches: usize,
    /// In mm³
    volume: f64,
}

/// Where a ray passes the surface of a part
#[derive(Clone, Copy)]
struct Hit {
    z: f64,
    /// 1 where the ray enters the part, and -1 where it leaves
    step: i8,
    second: bool,
}

/// A grid of rays toward the viewer of a camera
struct Rays {
    camera: Camera,
    /// The left top corner of the grid, as the camera sees it
    left: f64,
    top: f64,
    cell: f64,
    width: usize,
    height: usize,
}

impl Rays {
    fn through(window: Bounds, camera: Camera, whole: f64) -> Self {
        let b = bounds_of([camera.see(window.low), camera.see(window.high)]);
        let side = b.size();
        // a cell is never so small that a far corner leaves the range of whole numbers
        let cell = (side.x.max(side.y) / RAYS).max(whole / 1e6);
        Self {
            camera,
            left: b.low.x - cell,
            top: b.high.y + cell,
            cell,
            width: (side.x / cell).ceil() as usize + 2,
            height: (side.y / cell).ceil() as usize + 2,
        }
    }

    /// Goes over each triangle that a ray passes
    fn cast(&self, m: &Mesh, mut found: impl FnMut(&Patch)) {
        let on_grid = |p: &V3| {
            let s = self.camera.see(*p);
            let (x, y) = ((s.x - self.left) / self.cell, (self.top - s.y) / self.cell);
            v3(x, y, s.z)
        };
        let seen: Vec<V3> = m.points.iter().map(on_grid).collect();
        for t in &m.corners {
            let corners = t.map(|c| seen[c as usize]);
            if let Some(patch) = Patch::of(corners, self.width, self.height) {
                found(&patch);
            }
        }
    }

    /// Adds the stretches of rays that run through both parts, and returns what they measure
    fn common(&self, a: &Mesh, b: &Mesh, strokes: &mut Vec<[V3; 2]>) -> Result<Common, SheetError> {
        // the hits of a ray lie side by side, so each has its place before any is kept
        let mut start = vec![0; self.width * self.height + 1];
        for m in [a, b] {
            self.cast(m, |patch| {
                for row in patch.rows() {
                    let first = row.y * self.width + 1;
                    let cells = &mut start[first + row.from..first + row.to];
                    cells.iter_mut().for_each(|n| *n += 1);
                }
            });
        }
        let mut sum = 0;
        for n in &mut start {
            sum += *n;
            *n = sum;
        }
        if sum > MOST_HITS {
            return Err(SheetError::TooManyTriangles);
        }
        let nothing = Hit {
            z: 0.0,
            step: 0,
            second: false,
        };
        let mut hits = vec![nothing; sum];
        let mut next = start.clone();
        for (m, second) in [(a, false), (b, true)] {
            self.cast(m, |patch| {
                let step = if patch.front { 1 } else { -1 };
                for row in patch.rows() {
                    for x in row.from..row.to {
                        let place = &mut next[row.y * self.width + x];
                        // a zero without its sign, so that equal heights keep their order
                        let z = patch.height(&row, x) + 0.0;
                        hits[*place] = Hit { z, step, second };
                        *place += 1;
                    }
                }
            });
        }

        let mut found: Vec<(usize, f64, f64)> = Vec::new();
        let mut flagged = vec![false; self.width * self.height];
        for (k, ends) in start.windows(2).enumerate() {
            let hits = &mut hits[ends[0]..ends[1]];
            // from the viewer on
            hits.sort_by(|a, b| b.z.total_cmp(&a.z));
            let (mut first, mut second) = (0, 0);
            let mut since = None;
            for h in hits {
                *(if h.second { &mut second } else { &mut first }) += i32::from(h.step);
                let both = first > 0 && second > 0;
                match since {
                    None if both => since = Some(h.z),
                    Some(from) if !both => {
                        if from - h.z >= LEAST_OVERLAP {
                            found.push((k, from, h.z));
                            flagged[k] = true;
                        }
                        since = None;
                    }
                    _ => {}
                }
            }
        }

        // a face that both parts share may slip between two rays, but then it is one ray wide
        let is_square = |x: usize, y: usize| {
            let k = y * self.width + x;
            (1..self.width).contains(&x)
                && (1..self.height).contains(&y)
                && [k, k - 1, k - self.width, k - self.width - 1]
                    .iter()
                    .all(|&k| flagged[k])
        };
        let mut common = Common::default();
        for (k, from, to) in found {
            let (x, y) = (k % self.width, k / self.width);
            let around = [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)];
            if !around.iter().any(|&(x, y)| is_square(x, y)) {
                continue;
            }
            common.stretches += 1;
            common.volume += (from - to) * self.cell * self.cell;
            // every second ray is enough to mark the place, and a square of four always holds one
            if x % 2 == 1 || y % 2 == 1 {
                continue;
            }
            let c = &self.camera;
            let place = c.right * (self.left + (x as f64 + 0.5) * self.cell)
                + c.up * (self.top - (y as f64 + 0.5) * self.cell);
            strokes.push([from, to].map(|z| place + c.toward * z));
        }
        Ok(common)
    }
}
