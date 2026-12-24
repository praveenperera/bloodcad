//! How far off a computed stress may be

use crate::bend::cut::{Bit, PAIRS};
use crate::bend::stage::Stage;
use crate::bend::stiff::{Elastic, Stress};

/// How much energy a stress stores in a volume of 1, times 2, for a stiffness of 1
fn energy(e: Elastic, a: Stress, b: Stress) -> f64 {
    let shear = 0.5 / e.shear;
    let less = e.swell / (3.0 * e.swell + 2.0 * e.shear);
    let (p, q) = (a[0] + a[1] + a[2], b[0] + b[1] + b[2]);
    let straight = a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let slanted = a[3] * b[3] + a[4] * b[4] + a[5] * b[5];
    shear * (straight + 2.0 * slanted - less * p * q)
}

/// How much energy the stress in each bit lacks or has too much, from its jumps to the bits beside
/// it (Zienkiewicz and Zhu 1987). The true stress has none
pub(crate) fn misses(stage: &Stage, e: Elastic, corners: &[[Stress; 4]]) -> Miss {
    let bits = &stage.bits.all;
    let same = &stage.space.same_corner;
    let mut sums: Vec<(f64, Stress)> = vec![(0.0, Stress::default()); 10 * bits.len()];
    for ((bit, own), at) in bits.iter().zip(corners).zip(same) {
        for (stress, &n) in own.iter().zip(at) {
            let (volume, sum) = &mut sums[n as usize];
            *volume += bit.volume;
            for (to, x) in sum.iter_mut().zip(stress) {
                *to += bit.volume * x;
            }
        }
    }
    let jumps = corners.iter().zip(same).map(|(own, at)| {
        std::array::from_fn(|k| {
            let (volume, sum) = &sums[at[k] as usize];
            std::array::from_fn(|n| sum[n] / volume - own[k][n])
        })
    });
    let jumps: Vec<[Stress; 4]> = jumps.collect();
    let of = |(bit, jump)| shared(e, bit, jump, jump).max(0.0).sqrt();
    let sizes = bits.iter().zip(&jumps).map(of).collect();
    Miss { jumps, sizes }
}

/// How far the stress of each bit is from the evened one of all bits around its corners
pub(crate) struct Miss {
    jumps: Vec<[Stress; 4]>,
    /// The energy of that
    pub(crate) sizes: Vec<f64>,
}

impl Miss {
    /// The energy that two of them share in each bit
    pub(crate) fn with(&self, other: &Self, stage: &Stage, e: Elastic) -> f64 {
        let both = self.jumps.iter().zip(&other.jumps);
        let each = stage.bits.all.iter().zip(both);
        each.map(|(bit, (a, b))| shared(e, bit, a, b)).sum()
    }
}

fn shared(e: Elastic, bit: &Bit, a: &[Stress; 4], b: &[Stress; 4]) -> f64 {
    let mut all = 0.0;
    for (i, row) in PAIRS.iter().enumerate() {
        for (j, &pair) in row.iter().enumerate() {
            all += bit.moments[pair] * energy(e, a[i], b[j]);
        }
    }
    all
}
