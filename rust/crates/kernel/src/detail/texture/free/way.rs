//! True lengths along the rows and the columns of a free surface

use crate::freeform::net::{Line, Net, Shares, Spot, spot_at};
use crate::skin::Span;
use crate::tolerance::SPECK;
use crate::vector::{ORIGIN, V3};

/// How many steps measure the length of each piece of a surface at least
const STEPS: usize = 16;

/// A length on a row or a column is true to this, in mm. Where the surface runs unevenly, a piece
/// gets more steps
const MISS: f64 = 0.0005;

/// The shortest step, as a share of a piece. Only a front that jumps asks for a shorter one
const LEAST_STEP: f64 = 1e-9;

/// How far beside a tip the front counts that the tip itself does not have, as a share of a piece
const BESIDE: f64 = 1e-3;

/// Lengths along a row or a column of a surface, in mm from its start
///
/// `shares` rise from 0 to 1 and `lengths` with them
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Way {
    shares: Vec<f64>,
    lengths: Vec<f64>,
}

/// The value of `to` where `from`, which rises, has the value `x`
fn value_at(from: &[f64], to: &[f64], x: f64) -> f64 {
    let (mut low, mut high) = (0, from.len() - 1);
    while high - low > 1 {
        let middle = usize::midpoint(low, high);
        if from[middle] <= x {
            low = middle;
        } else {
            high = middle;
        }
    }
    let step = from[high] - from[low];
    let t = if step > 0.0 {
        ((x - from[low]) / step).clamp(0.0, 1.0)
    } else {
        0.0
    };
    to[low] + (to[high] - to[low]) * t
}

/// A point in front of a surface. At a tip, which has no front of its own, that of the place next to
/// it counts
pub(super) fn in_front(line: &Line, n: &Net, spot: Spot, height: f64) -> V3 {
    let look = |way: f64| {
        let shares = Shares::new(n.degree_along, spot.piece, way);
        line.look(n.degree_along, &shares)
    };
    let here = look(spot.way);
    if height == 0.0 {
        return here.at;
    }
    let beside = || look(spot.way.clamp(BESIDE, 1.0 - BESIDE)).front();
    here.at + here.front().or_else(beside).unwrap_or(ORIGIN) * height
}

impl Way {
    /// Measures along the row of a net at a share of the way up, at a height in front of it
    pub(super) fn along_row(n: &Net, share: f64, height: f64) -> Self {
        let line = n.line(&Shares::at(n.degree_up, &n.stops_up, share));
        let mut out = Self {
            shares: vec![0.0],
            lengths: vec![0.0],
        };
        let place = |piece: usize, way: f64| in_front(&line, n, Spot { piece, way }, height);
        let mut last = place(0, 0.0);
        for piece in 0..n.pieces_along() {
            for k in 0..STEPS {
                let share = |k: usize| k as f64 / STEPS as f64;
                let (mut start, end) = (share(k), share(k + 1));
                // the next step to measure comes last
                let mut waiting = vec![(end, place(piece, end))];
                while let Some((t, p)) = waiting.pop() {
                    let half = 0.5 * (start + t);
                    let middle = place(piece, half);
                    let (a, b) = ((middle - last).len(), (p - middle).len());
                    // lengths between the ends are taken from a straight line, which is off by half
                    // of this in the middle and by a quarter of that once the middle is known
                    if (a - b).abs() > 8.0 * MISS && t - start > LEAST_STEP {
                        waiting.push((t, p));
                        waiting.push((half, middle));
                        continue;
                    }
                    // two chords are too short by a third of what they are longer than one
                    let more = if a + b > 0.0 {
                        1.0 + (a + b - (p - last).len()) / (3.0 * (a + b))
                    } else {
                        1.0
                    };
                    let (from, to) = (n.stops_along[piece], n.stops_along[piece + 1]);
                    out.push(from + (to - from) * half, a * more);
                    out.push(from + (to - from) * t, b * more);
                    start = t;
                    last = p;
                }
            }
        }
        out
    }

    fn push(&mut self, share: f64, step: f64) {
        self.lengths.push(self.length() + step);
        self.shares.push(share);
    }

    pub(super) fn length(&self) -> f64 {
        self.lengths[self.lengths.len() - 1]
    }

    pub(super) fn share_at(&self, length: f64) -> f64 {
        value_at(&self.lengths, &self.shares, length)
    }

    pub(super) fn length_at(&self, share: f64) -> f64 {
        value_at(&self.shares, &self.lengths, share)
    }

    /// The share of the way where half of the length lies behind
    pub(super) fn middle(&self) -> f64 {
        self.share_at(0.5 * self.length())
    }

    /// The shares of `count + 1` places over `size` mm around a middle. On a ring they go on past
    /// its ends. A `size` below zero runs backwards
    pub(super) fn places(&self, middle: f64, size: f64, count: usize, is_ring: bool) -> Vec<f64> {
        let all = self.length();
        (0..=count)
            .map(|i| {
                let x = middle + size * (i as f64 / count as f64 - 0.5);
                let x = if is_ring {
                    x - all * (x / all).floor()
                } else {
                    x
                };
                self.share_at(x)
            })
            .collect()
    }

    /// `count` places in each piece of the way between two lengths, with the first and the last one
    /// there. `count` is at least 2
    ///
    /// The lengths may go on past the ends of a ring by one round
    pub(super) fn looks(&self, stops: &[f64], reach: Span, count: usize) -> Vec<Spot> {
        let mut out = Vec::new();
        for lap in [-self.length(), 0.0, self.length()] {
            for (piece, ends) in stops.windows(2).enumerate() {
                let (first, last) = (ends[0], ends[1]);
                let low = (self.length_at(first) + lap).max(reach.low);
                let high = (self.length_at(last) + lap).min(reach.high);
                let has_length = high - low > SPECK;
                if !has_length {
                    continue;
                }
                let (start, end) = (self.share_at(low - lap), self.share_at(high - lap));
                out.extend((0..count).map(|i| {
                    let share = start + (end - start) * i as f64 / (count - 1) as f64;
                    let way = ((share - first) / (last - first)).clamp(0.0, 1.0);
                    Spot { piece, way }
                }));
            }
        }
        out
    }
}

impl Shares {
    /// The shares at a share of the whole way
    pub(super) fn at(degree: usize, stops: &[f64], share: f64) -> Self {
        let spot = spot_at(stops, share);
        Self::new(degree, spot.piece, spot.way)
    }
}
