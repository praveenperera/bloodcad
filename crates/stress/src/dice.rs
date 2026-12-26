//! Repeatable random numbers

use feruscad_kernel::trig::pow;
use feruscad_kernel::{Affine, V3, v3};

/// Random numbers that depend on nothing but the seed (SplitMix64)
#[derive(Clone, Debug)]
pub struct Dice {
    state: u64,
}

impl Dice {
    /// The numbers of a seed
    pub fn new(seed: u64) -> Self {
        let mut d = Self { state: seed };
        // neighboring seeds start with numbers that are too much alike
        d.roll();
        d
    }

    /// The next number of 64 bits
    pub fn roll(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ z >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ z >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ z >> 31
    }

    /// A whole number below `n`
    pub fn pick(&mut self, n: u64) -> u64 {
        self.roll() % n
    }

    /// The place of a row in a list of `len`
    pub fn row(&mut self, len: usize) -> usize {
        self.pick(len as u64) as usize
    }

    /// Yes for one in `n`
    pub fn one_in(&mut self, n: u64) -> bool {
        self.pick(n) == 0
    }

    /// A number from `low` to `high`
    pub fn between(&mut self, low: f64, high: f64) -> f64 {
        const STEPS: f64 = (1u64 << 53) as f64;
        low + (high - low) * ((self.roll() >> 11) as f64 / STEPS)
    }

    /// 1 or -1
    pub fn sign(&mut self) -> f64 {
        if self.one_in(2) { 1.0 } else { -1.0 }
    }

    /// 10 to the power of a number from `low` to `high`
    pub fn tiny(&mut self, low: f64, high: f64) -> f64 {
        pow(10.0, self.between(low, high))
    }

    /// Three numbers of random sign, each 10 to the power of a number from `low` to `high`
    pub fn tiny_shift(&mut self, low: f64, high: f64) -> V3 {
        let mut one = || self.sign() * self.tiny(low, high);
        let (x, y, z) = (one(), one(), one());
        v3(x, y, z)
    }

    /// A move by at most `reach` along each axis
    pub fn shift(&mut self, reach: f64) -> V3 {
        let mut one = || self.between(-reach, reach);
        let (x, y, z) = (one(), one(), one());
        v3(x, y, z)
    }

    /// A turn around x, then y, then z
    pub fn turn(&mut self) -> Affine {
        let x = Affine::turn_x(self.between(0.0, 360.0));
        let y = Affine::turn_y(self.between(0.0, 360.0));
        let z = Affine::turn_z(self.between(0.0, 360.0));
        x.then(y).then(z)
    }

    /// A turn, and then a move by at most `reach` along each axis
    pub fn place(&mut self, reach: f64) -> Affine {
        let turn = self.turn();
        turn.then(Affine::shift(self.shift(reach)))
    }
}
