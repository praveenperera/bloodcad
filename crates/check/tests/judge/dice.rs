//! Numbers that look random and are the same each time

pub struct Dice(pub u64);

impl Dice {
    /// A number from 0 up to and without `sides`
    pub fn roll(&mut self, sides: usize) -> usize {
        // the steps of splitmix64
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((x ^ (x >> 31)) % sides.max(1) as u64) as usize
    }
}

/// How many garbled files or lines of each kind are tried. `GARBLED=1000000` tries more
pub fn rounds() -> u64 {
    std::env::var("GARBLED").map_or(4000, |n| n.parse().expect("GARBLED is a number"))
}
