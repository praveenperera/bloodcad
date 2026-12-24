//! How one cube resists

use crate::cubes::{Bit, Cubes};
use crate::dense::{Bench, trail};
use crate::lines::{FINE, SHORT_AT, SHORT_WEIGHT, V3, beside};

/// How much a pulled piece of plastic gets thinner, as a share of how much it gets longer. Data sheets say 0.33 to 0.4
pub const POISSON: f64 = 0.35;
/// Pressure that comes with a change of volume, and with a change of shape, for plastic of stiffness 1
pub const SWELL: f64 = POISSON / ((1.0 + POISSON) * (1.0 - 2.0 * POISSON));
pub const SHEAR: f64 = 0.5 / (1.0 + POISSON);
/// What a cube resists where it holds air, so that a wave with hardly any material in it still has an answer
pub const AIR: f64 = 1e-6;

/// Unknowns of one cube: 27 points that move along three axes. Rows are filled up to whole tiles
pub const MOVES: usize = 81;
const ROOM: usize = 84;

/// The three waves that reach into a cube along one axis, at a place from 0 to 1, and how steep they are there
#[inline]
fn waves(t: f64) -> ([f64; 3], [f64; 3]) {
    ([(1.0 - t) * (1.0 - t) / 2.0, 0.5 + t - t * t, t * t / 2.0], [t - 1.0, 1.0 - 2.0 * t, t])
}

/// How much each of the 27 points counts at a place in a cube
pub fn counts(t: V3) -> [f64; 27] {
    let (x, _) = waves(t[0]);
    let (y, _) = waves(t[1]);
    let (z, _) = waves(t[2]);
    std::array::from_fn(|k| x[k % 3] * y[k / 3 % 3] * z[k / 9])
}

/// How steep the 27 waves are at a place in a cube, along x, y and z
pub fn slopes(t: V3) -> [V3; 27] {
    let (x, dx) = waves(t[0]);
    let (y, dy) = waves(t[1]);
    let (z, dz) = waves(t[2]);
    std::array::from_fn(|k| {
        let (i, j, l) = (k % 3, k / 3 % 3, k / 9);
        [dx[i] * y[j] * z[l], x[i] * dy[j] * z[l], x[i] * y[j] * dz[l]]
    })
}

/// Adds up how a cube resists, from places in its material
#[derive(Debug, Default)]
pub struct Resist {
    count: usize,
    slopes: Vec<f64>,
    work: Vec<f64>,
    bench: Bench,
}

impl Resist {
    pub fn add(&mut self, t: V3, weight: f64) {
        let (s, w) = (slopes(t), weight.sqrt());
        for k in 0..27 {
            for a in 0..3 {
                self.slopes.push(s[k][a] * w);
            }
        }
        self.count += 1;
    }

    /// The stiffness of all places since the last call, for cubes of 1 mm. The lower half counts
    pub fn total(&mut self) -> Vec<f64> {
        let count = self.count;
        let n = count + ROOM;
        if self.work.len() < n * n {
            self.work = vec![0.0; n * n];
        }
        for q in 0..count {
            for i in 0..ROOM {
                self.work[q * n + count + i] = if i < MOVES { self.slopes[q * MOVES + i] } else { 0.0 };
            }
        }
        for j in 0..ROOM {
            for i in 0..ROOM {
                self.work[(count + j) * n + count + i] = 0.0;
            }
        }
        trail(&mut self.work, n, 0, count, &mut self.bench);
        let mut out = vec![0.0; MOVES * MOVES];
        for j in 0..27 {
            for i in j..27 {
                // the products of the slopes of two waves, which are on file for the lower half only
                let mut m = [[0.0; 3]; 3];
                for a in 0..3 {
                    for b in 0..3 {
                        let (p, q) = (3 * i + a, 3 * j + b);
                        m[a][b] = -self.work[(count + p.min(q)) * n + count + p.max(q)];
                    }
                }
                let sum = SHEAR * (m[0][0] + m[1][1] + m[2][2]);
                for a in 0..3 {
                    for b in 0..3 {
                        out[(3 * j + b) * MOVES + 3 * i + a] =
                            SWELL * m[a][b] + SHEAR * m[b][a] + if a == b { sum } else { 0.0 };
                    }
                }
            }
        }
        self.slopes.clear();
        self.count = 0;
        out
    }

    /// The stiffness of a full cube
    pub fn full(&mut self) -> Vec<f64> {
        for [i, j, k] in triples() {
            self.add([SHORT_AT[i], SHORT_AT[j], SHORT_AT[k]], SHORT_WEIGHT[i] * SHORT_WEIGHT[j] * SHORT_WEIGHT[k]);
        }
        self.total()
    }

    /// The stiffness of each of the 27 grains of a full cube on its own, so that a cube of which only some is solid costs no more than adding
    /// them up
    pub fn grains(&mut self) -> Vec<Vec<f64>> {
        triples()
            .map(|[i, j, k]| {
                self.add([SHORT_AT[i], SHORT_AT[j], SHORT_AT[k]], SHORT_WEIGHT[i] * SHORT_WEIGHT[j] * SHORT_WEIGHT[k]);
                self.total()
            })
            .collect()
    }
}

/// The 27 places in a full cube, the last one moving first
fn triples() -> impl Iterator<Item = [usize; 3]> {
    (0..27).map(|q| [q / 9, q / 3 % 3, q % 3])
}

/// A place in the material of a cube, from 0 to 1 along each axis, with its share of the cube and the box that it stands for
#[derive(Debug, Clone, Copy)]
pub struct Grain {
    pub at: V3,
    pub share: f64,
    pub wide: V3,
}

impl Cubes {
    /// Places all over the material of a bit
    pub fn grains(&self, b: Bit) -> Vec<Grain> {
        if b.full {
            return triples()
                .map(|[i, j, k]| Grain {
                    at: [SHORT_AT[i], SHORT_AT[j], SHORT_AT[k]],
                    share: SHORT_WEIGHT[i] * SHORT_WEIGHT[j] * SHORT_WEIGHT[k],
                    wide: [SHORT_WEIGHT[i], SHORT_WEIGHT[j], SHORT_WEIGHT[k]],
                })
                .collect();
        }
        let mut out = Vec::new();
        let (u, v) = beside(b.axis);
        for &p in &self.pieces[b.first..b.last] {
            let long = p.to - p.from;
            let mut wide = [0.0; 3];
            wide[u] = self.grid.combs[u][b.cell[u]].share[p.line % FINE];
            wide[v] = self.grid.combs[v][b.cell[v]].share[p.line / FINE];
            for k in 0..3 {
                let mut at = [0.0; 3];
                at[u] = self.lies(b, p, u);
                at[v] = self.lies(b, p, v);
                at[b.axis] = p.from + long * SHORT_AT[k];
                wide[b.axis] = long * SHORT_WEIGHT[k];
                out.push(Grain { at, share: wide[0] * wide[1] * wide[2], wide });
            }
        }
        out
    }
}

/// Springs at a place, for plastic of stiffness 1 and in N/mm: `stiff` along `way`, and `side` square to it
#[derive(Debug, Clone, Copy)]
pub struct Grip {
    pub bit: usize,
    pub at: V3,
    pub way: V3,
    pub stiff: f64,
    pub side: f64,
}
