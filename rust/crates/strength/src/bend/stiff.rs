//! How much each bit resists a movement, exactly summed up over its volume

use feruscad_kernel::V3;

use crate::bend::cut::{Bit, PAIRS};
use crate::bend::lattice::{EDGES, Frame};

/// How a plastic answers a strain, for a stiffness of 1
#[derive(Clone, Copy, Debug)]
pub(crate) struct Elastic {
    /// Stress from a change of volume (Lame's first number)
    pub(crate) swell: f64,
    /// Stress from a shear
    pub(crate) shear: f64,
}

impl Elastic {
    /// From how much a bar gets thinner when it gets longer
    pub(crate) fn new(poisson: f64) -> Self {
        Self {
            swell: poisson / ((1.0 + poisson) * (1.0 - 2.0 * poisson)),
            shear: 0.5 / (1.0 + poisson),
        }
    }
}

/// The slope of each node's count, as a sum over the corners: that at corner `k` times its share
pub(crate) type Slopes = [[V3; 4]; 10];

pub(crate) fn slopes(f: &Frame) -> Slopes {
    std::array::from_fn(|n| {
        std::array::from_fn(|k| match n.checked_sub(4) {
            None => f.slopes[n] * if n == k { 3.0 } else { -1.0 },
            Some(e) => {
                let [i, j] = EDGES[e];
                if k == i {
                    f.slopes[j] * 4.0
                } else if k == j {
                    f.slopes[i] * 4.0
                } else {
                    V3::default()
                }
            }
        })
    })
}

/// Forces on the ten nodes of a bit for each of their movements. Row and column are 3 times the
/// node, and the axis
pub(crate) type Table = [[f64; 30]; 30];

pub(crate) const EMPTY: Table = [[0.0; 30]; 30];

pub(crate) fn resistance(bit: &Bit, f: &Frame, e: Elastic) -> Table {
    let of = slopes(f);
    let mut out = EMPTY;
    // each node's slopes, weighed with the volume that lies near each corner
    let weighed: [[V3; 4]; 10] = std::array::from_fn(|n| {
        std::array::from_fn(|k| {
            (0..4).fold(V3::default(), |sum, l| {
                sum + of[n][l] * bit.moments[PAIRS[k][l]]
            })
        })
    });
    for i in 0..10 {
        for j in 0..=i {
            let mut sum = [[0.0; 3]; 3];
            for (a, b) in weighed[i].iter().zip(&of[j]) {
                for (row, x) in sum.iter_mut().zip([a.x, a.y, a.z]) {
                    for (to, y) in row.iter_mut().zip([b.x, b.y, b.z]) {
                        *to += x * y;
                    }
                }
            }
            let along = e.shear * (sum[0][0] + sum[1][1] + sum[2][2]);
            for p in 0..3 {
                for q in 0..3 {
                    let mut much = e.swell * sum[p][q] + e.shear * sum[q][p];
                    if p == q {
                        much += along;
                    }
                    out[3 * i + p][3 * j + q] = much;
                    out[3 * j + q][3 * i + p] = much;
                }
            }
        }
    }
    out
}

/// Stress as xx, yy, zz, xy, yz, zx
pub(crate) type Stress = [f64; 6];

/// The stress at each corner of the cell of a bit. In between it is the sum by their shares
pub(crate) fn stress_at_corners(f: &Frame, moves: &[V3; 10], e: Elastic) -> [Stress; 4] {
    let of = slopes(f);
    std::array::from_fn(|k| {
        let mut g = [[0.0; 3]; 3];
        for (slopes, m) in of.iter().zip(moves) {
            let s = slopes[k];
            for (row, m) in g.iter_mut().zip([m.x, m.y, m.z]) {
                for (to, s) in row.iter_mut().zip([s.x, s.y, s.z]) {
                    *to += m * s;
                }
            }
        }
        let swell = e.swell * (g[0][0] + g[1][1] + g[2][2]);
        [
            swell + 2.0 * e.shear * g[0][0],
            swell + 2.0 * e.shear * g[1][1],
            swell + 2.0 * e.shear * g[2][2],
            e.shear * (g[0][1] + g[1][0]),
            e.shear * (g[1][2] + g[2][1]),
            e.shear * (g[2][0] + g[0][2]),
        ]
    })
}
