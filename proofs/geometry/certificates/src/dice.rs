//! Random numbers that are the same each time

use feruscad_kernel::{V3, v3};
use feruscad_trig::{exp, ln};

/// Rolls numbers from a seed
pub struct Dice(u64);

impl Dice {
    /// The same seed gives the same numbers
    #[must_use]
    pub fn new(seed: u64) -> Self {
        // the state goes on by the same step each time, so neighboring seeds have to begin far from each other
        Self(Self(seed).roll())
    }

    /// Any 64 bits
    pub fn roll(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A number below `n`
    pub fn below(&mut self, n: usize) -> usize {
        (self.roll() % n as u64) as usize
    }

    /// A number between two others
    pub fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * ((self.roll() >> 11) as f64 / (1u64 << 53) as f64)
    }

    /// A size between two others, where small ones come as often as large ones
    pub fn size(&mut self, low: f64, high: f64) -> f64 {
        exp(self.between(ln(low), ln(high)))
    }

    /// A way of length one
    pub fn way(&mut self) -> V3 {
        loop {
            let mut x = || self.between(-1.0, 1.0);
            let p = v3(x(), x(), x());
            if p.len() > 0.1 && p.len() <= 1.0 {
                return p.unit();
            }
        }
    }
}
