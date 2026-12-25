//! Beams that bend out of the way

use crate::trig::hypot;
use crate::vector::{V2, v2};

/// A beam along x that is held at x = 0 and pushed at `to`, until it is `down` mm lower at `long`.
/// `to` is `long` or farther out
#[derive(Clone, Copy, Debug)]
pub(super) struct Bend {
    pub(super) long: f64,
    pub(super) to: f64,
    pub(super) down: f64,
    /// The height of the line in the beam that keeps its length
    pub(super) middle: f64,
}

impl Bend {
    /// Where a point of the straight beam goes
    pub(super) fn at(self, p: V2) -> V2 {
        if p.x <= 0.0 {
            return p;
        }
        let Self {
            long,
            to,
            down,
            middle,
        } = self;
        let x = p.x.min(to);
        let share = down / (long * long * (3.0 * to - long));
        let slope = -3.0 * share * x * (2.0 * to - x);
        // past the push, the beam goes on straight
        let sinks = -share * x * x * (3.0 * to - x) + slope * (p.x - to).max(0.0);
        // cuts across the beam stay square to it
        let along = hypot(1.0, slope);
        let up = p.y - middle;
        v2(p.x - up * slope / along, sinks + middle + up / along)
    }
}

/// Cuts long edges of an outline into pieces
pub(super) fn in_pieces(corners: &[V2], piece: f64) -> Vec<V2> {
    let before = corners.iter().cycle().skip(corners.len().saturating_sub(1));
    let edges = before.zip(corners);
    edges
        .flat_map(|(&from, &to)| {
            let n = ((to - from).len() / piece).ceil().clamp(1.0, 1000.0);
            (1..=n as usize).map(move |k| from + (to - from) * (k as f64 / n))
        })
        .collect()
}
