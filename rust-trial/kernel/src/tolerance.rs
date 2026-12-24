//! `cad/tolerance.blood`

use crate::math::hypot;
use crate::trig::acos;

pub const REACH: f64 = 1e6;
pub const SPECK: f64 = 2e-5;
pub const FINEST: f64 = 2e-7;
pub const LEVEL: f64 = 1e-6;
pub const HAIR: f64 = 1e-6;
pub const JOIN: f64 = 1e-9;
/// What a slicer or a person can still tell apart in a sketch
pub const MEET: f64 = SPECK;
pub const MOST_POINTS: usize = 10_000;
pub const MOST_DRAWN: usize = 500_000;
pub const MOST_TRIANGLES: usize = 4_000_000;

/// How far facets may leave a curve, and how far they may turn from one to the next
#[derive(Clone, Copy, Debug)]
pub struct Tolerance {
    pub chord: f64,
    pub step: f64,
}

impl Tolerance {
    pub fn standard() -> Tolerance {
        Tolerance { chord: 0.01, step: 8.0 * std::f64::consts::PI / 180.0 }
    }
    pub(crate) fn shrunk(self, stretch: f64) -> Tolerance {
        Tolerance { chord: self.chord / stretch, step: self.step }
    }
    pub(crate) fn facets(self, radius: f64, sweep: f64) -> usize {
        let by_chord = 2.0 * acos((1.0 - self.chord / radius).max(-1.0));
        let n = (sweep / by_chord.min(self.step) - 1e-9).ceil();
        if !(n <= MOST_POINTS as f64) {
            MOST_POINTS + 1
        } else if n >= 1.0 {
            n as usize
        } else {
            1
        }
    }
}

pub(crate) fn longest_reach(uu: f64, vv: f64, uv: f64) -> f64 {
    ((uu + vv + hypot(uu - vv, 2.0 * uv)) / 2.0).sqrt()
}
