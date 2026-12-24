//! Finds what an offset or shell leaves of a wall or gap when that is too thin for the grid
//!
//! A field has no triangles to look at, but where its values are distances, the ones around a wall
//! tell how thin it gets

use std::ops::Range;

use super::contour::Samples;
use super::grid::Grid;
use super::lost::{BAR_BREAKS, Lost, SEEN_NEAR, SEEN_SHARP, SHARP, wall_breaks};
use crate::error::ShapeError;
use crate::solid::{of_parts, parts};
use crate::threads::map_all;
use crate::vector::V3;

/// Leftovers thinner than this part of a cell count as gone, as distances are not exact enough to
/// tell
const GONE: f64 = 0.05;
/// Below this product of their normals two sides make a wall, about 3 degrees or less
///
/// This is stricter than the limit for solids. Closing a gap leaves a groove between two round
/// edges whose sides are nearly parallel at its end, and to lose that end is no loss
const LEVEL_SIDES: f64 = -0.9986;
/// Most samples in a bar thinner than [`BAR_BREAKS`], among those up to two cells away from one
/// beside it
const AROUND_BAR: usize = 18;
/// Distances around a sample that are off from one plane by more than this part of a cell come from
/// two sides
const MIXED: f64 = 0.05;
/// Planes whose normals have a product above this are the same side, about 2.5 degrees
const SAME_SIDE: f64 = 0.999;

/// Which part of a field an offset leaves
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Remains {
    /// What has values below the level
    Material,
    /// What has values above it
    Air,
}

/// What the values around a sample say about the part next to it
enum Beside {
    None,
    /// A bar that may break
    Bar(V3),
    /// Something else. It is lost if no sample within `reach` cells hits it
    Edge {
        at: V3,
        reach: usize,
    },
}

/// The plane that the values around a sample stand for
#[derive(Clone, Copy)]
struct Facade {
    /// The place of the sample
    at: V3,
    /// The way out of the part
    out: V3,
    /// How far the sample lies from the part
    past: f64,
}

impl Facade {
    /// How far a place lies in front of the plane
    fn before(self, q: V3) -> f64 {
        self.past + self.out.dot(q - self.at)
    }
}

/// How many samples there are, up to `reach` cells away along one axis
fn samples_near(at: usize, reach: usize, count: usize) -> Range<usize> {
    at.saturating_sub(reach)..(at + reach + 1).min(count)
}

/// The samples up to `reach` cells away from one, by rows along x
pub(super) fn cube_around(
    grid: Grid,
    at: [usize; 3],
    reach: usize,
) -> impl Iterator<Item = [usize; 3]> {
    let [x, y, z] = std::array::from_fn(|d| samples_near(at[d], reach, grid.count[d]));
    z.flat_map(move |k| {
        let x = x.clone();
        y.clone()
            .flat_map(move |j| x.clone().map(move |i| [i, j, k]))
    })
}

/// One side of a level in a field, whose values have to be distances on the other side of it
#[derive(Clone, Copy)]
struct Leftover<'a> {
    samples: Samples<'a>,
    level: f64,
    /// 1 for the part below the level and -1 for the part above it
    side: f64,
}

impl Samples<'_> {
    /// Finds a place where the part of a field on one side of `level` gets thin enough to fall
    /// between the samples
    ///
    /// The values have to be distances on the other side of the level
    pub(crate) fn thin_left(self, level: f64, part: Remains) -> Result<Option<Lost>, ShapeError> {
        let side = match part {
            Remains::Material => 1.0,
            Remains::Air => -1.0,
        };
        let left = Leftover {
            samples: self,
            level,
            side,
        };
        let layers: Vec<usize> = (0..self.grid.count[2]).collect();
        let found = map_all(&layers, |&z| left.thin_in(z))?;
        Ok(found.into_iter().flatten().next())
    }
}

/// The sample `by` steps after another one along `d`
fn after(mut at: [usize; 3], d: usize, by: usize) -> [usize; 3] {
    at[d] += by;
    at
}

impl Leftover<'_> {
    fn grid(self) -> Grid {
        self.samples.grid
    }

    fn thin_in(self, z: usize) -> Option<Lost> {
        let grid = self.grid();
        let [across, deep, high] = grid.count;
        if z == 0 || z + 1 == high {
            return None;
        }
        let rows = (1..deep - 1).flat_map(|y| (1..across - 1).map(move |x| [x, y, z]));
        for at in rows {
            let here = self.past(at);
            // a wall between the samples has a sample less than a cell from its surface
            if here < 0.0 || here > grid.cell {
                continue;
            }
            if let Some(thickness) = self.wall_after(at) {
                return Some(Lost {
                    place: grid.place(at),
                    thickness: Some(thickness),
                });
            }
            if self.count_near(at, 2) > AROUND_BAR {
                continue;
            }
            // the same rules as for solids
            let place = match self.beside(at) {
                Beside::None => continue,
                Beside::Bar(place) => place,
                Beside::Edge { reach, .. } if self.count_near(at, reach) > 0 => continue,
                Beside::Edge { at, .. } => at,
            };
            return Some(Lost {
                place,
                thickness: None,
            });
        }
        None
    }

    /// The thickness of a wall between a sample and the next one in some direction
    ///
    /// The samples around it may still hit the wall, which then comes out with holes
    fn wall_after(self, at: [usize; 3]) -> Option<f64> {
        let grid = self.grid();
        let here = self.past(at);
        (0..3).find_map(|d| {
            let end = grid.count[d];
            let mut next = after(at, d, 1);
            if next[d] + 1 == end {
                return None;
            }
            let mut there = self.past(next);
            let mut steps = 1.0;
            if there < 0.0 {
                // one sample hits the wall, and the one after it lies on the other side
                next = after(at, d, 2);
                if next[d] + 1 >= end {
                    return None;
                }
                there = self.past(next);
                steps = 2.0;
            }
            if there < 0.0 || here + there >= steps * grid.cell {
                return None;
            }
            let (a, b) = (self.way_out(at), self.way_out(next));
            if a.dot(b) >= LEVEL_SIDES {
                return None;
            }
            // both samples look at one wall along its normal, which is as thick as what their
            // distances leave
            let thickness =
                steps * (parts(b)[d] - parts(a)[d]).abs() / 2.0 - (here + there) / grid.cell;
            let is_lost = thickness > GONE && (steps == 1.0 || thickness < wall_breaks(a) - GONE);
            is_lost.then_some(thickness * grid.cell)
        })
    }

    /// How far a sample lies from the part that is looked for, below zero in it
    #[inline]
    fn past(self, at: [usize; 3]) -> f64 {
        self.side * (f64::from(self.samples.at(at)) - self.level)
    }

    /// How many samples within `reach` cells lie in the part
    fn count_near(self, at: [usize; 3], reach: usize) -> usize {
        cube_around(self.grid(), at, reach)
            .filter(|&at| self.past(at) < 0.0)
            .count()
    }

    /// The way away from the part at a sample, as long as the distance grows over one cell
    ///
    /// Close to the middle of a wall one neighbor lies beyond it. The one that is farther from the
    /// part is on the same side as the sample
    fn climb(self, at: [usize; 3]) -> V3 {
        let here = self.past(at);
        of_parts(std::array::from_fn(|d| {
            let mut before = at;
            before[d] -= 1;
            let (up, down) = (self.past(after(at, d, 1)), self.past(before));
            if up >= down { up - here } else { here - down }
        }))
    }

    /// Whether the neighbors of a sample look at different sides of the part, so that its climb is
    /// a plane that is not there
    ///
    /// Distances grow by a cell per cell. And a real plane never lies above the distance at the
    /// next sample across the corner of the cell
    fn is_mixed(self, at: [usize; 3], climb: V3) -> bool {
        let cell = self.grid().cell;
        let room = MIXED * cell;
        if (climb.len() - cell).abs() > room {
            return true;
        }
        let way = parts(climb);
        let across = std::array::from_fn(|d| if way[d] > 0.0 { at[d] + 1 } else { at[d] - 1 });
        self.past(at) + climb.x.abs() + climb.y.abs() + climb.z.abs() > self.past(across) + room
    }

    /// The direction away from the part at a sample
    fn way_out(self, at: [usize; 3]) -> V3 {
        let way = self.climb(at);
        if way.len() > 0.0 { way.unit() } else { way }
    }

    /// Looks for the part next to a sample by the planes that the values around it stand for
    fn beside(self, at: [usize; 3]) -> Beside {
        let grid = self.grid();
        let out = self.way_out(at);
        // the outermost samples have no neighbors on one side
        let planes: Vec<Facade> = cube_around(grid, at, 2)
            .filter(|&at| grid.is_within(at))
            .filter_map(|at| {
                let way = self.climb(at);
                (!self.is_mixed(at, way)).then(|| Facade {
                    at: grid.place(at),
                    out: way.unit(),
                    past: self.past(at),
                })
            })
            .collect();
        let p = grid.place(at);
        let mut deepest = -GONE / 2.0 * grid.cell;
        let mut found = None;
        for step in 1..15 {
            let q = p - out * (f64::from(step) / 8.0 * grid.cell);
            // no distance rises faster than along its plane, so the highest plane tells how near
            // the part is
            let most = planes
                .iter()
                .fold(f64::NEG_INFINITY, |most, a| most.max(a.before(q)));
            if most < deepest {
                deepest = most;
                found = Some(q);
            }
        }
        let Some(at) = found else {
            return Beside::None;
        };
        // the sides around that place, each once
        let mut sides: Vec<V3> = Vec::new();
        for a in &planes {
            if a.before(at) >= -BAR_BREAKS * grid.cell
                && !sides.iter().any(|n| n.dot(a.out) > SAME_SIDE)
            {
                sides.push(a.out);
            }
        }
        let through = |way: V3| way_through(&planes, at, way);
        let is_thin = |way: V3| through(way) + through(way * -1.0) < BAR_BREAKS * grid.cell;
        let mut product: f64 = 1.0;
        for &a in &sides {
            for &b in &sides {
                product = product.min(a.dot(b));
                // two sides that are not parallel give the direction of a bar
                let across = a.cross(b);
                if across.len() < 0.3 {
                    continue;
                }
                let along = across.unit();
                if through(along) < grid.cell || through(along * -1.0) < grid.cell {
                    continue;
                }
                if is_thin(a) && is_thin(along.cross(a)) {
                    return Beside::Bar(at);
                }
            }
        }
        Beside::Edge {
            at,
            reach: if product < SHARP {
                SEEN_SHARP
            } else {
                SEEN_NEAR
            },
        }
    }
}

/// How far a path from a place in the part leads until it crosses one of the planes
fn way_through(planes: &[Facade], at: V3, way: V3) -> f64 {
    planes.iter().fold(f64::INFINITY, |least, a| {
        let speed = a.out.dot(way);
        if speed > 1e-3 {
            least.min(-a.before(at) / speed)
        } else {
            least
        }
    })
}
