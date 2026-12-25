//! An outline or a guide of a loft by the share of its length, and by the way that all of them share

use crate::around::{best_corner, best_start};
use crate::budget::Limit;
use crate::curve::by_place;
use crate::error::ShapeErrorKind::OutOfReach;
use crate::freeform::error::{FreeformError, FreeformErrorKind::Doubled};
use crate::freeform::mesh::CREASE;
use crate::tolerance::SPECK;
use crate::vector::{ORIGIN, V3};
use crate::wire::{SpaceCurve, Wire};

/// Even steps through each curve at which its length is known
const SAMPLES: usize = 64;

/// A line by the share of its length: an outline, or a guide
#[derive(Clone, Debug)]
pub(super) struct Outline {
    curves: Vec<SpaceCurve>,
    pub(super) is_closed: bool,
    /// Shares of the length at the even steps through each curve
    shares: Vec<f64>,
    pub(super) length: f64,
    /// Shares at which one curve ends and the next begins
    pub(super) joints: Vec<f64>,
    /// Shares at which the outline has a corner
    pub(super) corners: Vec<f64>,
    middle: V3,
    /// The direction that a closed outline runs around, counterclockwise. Zero for a straight one
    pub(super) normal: V3,
    /// The same or the opposite direction, whichever leads on along the loft
    pub(super) onward: V3,
}

/// Where a guide comes closest to an outline: the shares of both, and the gap
#[derive(Clone, Copy, Debug)]
pub(super) struct Meeting {
    pub(super) share: f64,
    pub(super) pass: f64,
    pub(super) gap: f64,
}

impl Outline {
    pub(super) fn new(w: &Wire, is_closed: bool) -> Result<Self, FreeformError> {
        let curves = w.curves().to_vec();
        let first = w.first_place();
        if !first.is_in_reach() {
            return Err(OutOfReach.into());
        }
        let (mut way, mut middle, mut square, mut last) = (0.0, ORIGIN, ORIGIN, first);
        let mut shares = vec![0.0];
        let mut starts = Vec::with_capacity(curves.len());
        for c in &curves {
            starts.push(way);
            for i in 1..=SAMPLES {
                let p = c.at(i as f64 / SAMPLES as f64);
                if !p.is_in_reach() {
                    return Err(OutOfReach.into());
                }
                let step = (p - last).len();
                way += step;
                middle = middle + (p + last) * (0.5 * step);
                square = square + (last - first).cross(p - first);
                shares.push(way);
                last = p;
            }
        }
        if way <= 100.0 * SPECK {
            return Err(Doubled.at(first));
        }
        for s in &mut shares {
            *s /= way;
        }
        let (mut joints, mut corners) = (Vec::new(), Vec::new());
        for (i, c) in curves.iter().enumerate() {
            if i == 0 && !is_closed {
                continue;
            }
            let at = starts[i] / way;
            joints.push(at);
            let before = curves[(i + curves.len() - 1) % curves.len()].tangent(1.0);
            if before.vector().dot(c.tangent(0.0).vector()) < CREASE {
                corners.push(at);
            }
        }
        let normal = if square.len() > 1e-9 * way * way {
            square.unit()
        } else {
            ORIGIN
        };
        Ok(Self {
            curves,
            is_closed,
            shares,
            length: way,
            joints,
            corners,
            middle: middle * (1.0 / way),
            normal,
            onward: normal,
        })
    }

    /// The curve and the place on it at a share of the length. Shares go around a closed outline
    /// more than once
    fn spot(&self, share: f64) -> (SpaceCurve, f64) {
        let s = if self.is_closed {
            share - share.floor()
        } else {
            share.clamp(0.0, 1.0)
        };
        let after = self.shares.partition_point(|&x| x <= s);
        let low = after.clamp(1, self.shares.len() - 1) - 1;
        let size = self.shares[low + 1] - self.shares[low];
        let part = if size > 0.0 {
            (s - self.shares[low]) / size
        } else {
            0.0
        };
        let step = (low % SAMPLES) as f64;
        (self.curves[low / SAMPLES], (step + part) / SAMPLES as f64)
    }

    /// The place on the outline at a share of its length
    pub(super) fn along(&self, share: f64) -> V3 {
        let (c, t) = self.spot(share);
        c.at(t)
    }

    /// The direction in which it runs at a share of its length
    pub(super) fn way_at(&self, share: f64) -> V3 {
        let (c, t) = self.spot(share);
        c.tangent(t).vector()
    }

    /// Turns the outline around, so that it runs the other way
    pub(super) fn turn(&mut self) {
        self.curves.reverse();
        for c in &mut self.curves {
            *c = c.reversed();
        }
        self.shares.reverse();
        for s in &mut self.shares {
            *s = 1.0 - *s;
        }
        from_behind(&mut self.joints);
        from_behind(&mut self.corners);
        self.normal = self.normal * -1.0;
    }

    /// How far the corners of this outline have to turn to lie closest to those of the one before
    pub(super) fn corner_turn(&self, before: &Self, shares: &[f64]) -> Result<usize, Limit> {
        let first: Vec<V3> = shares.iter().map(|&s| before.along(s)).collect();
        let second: Vec<V3> = self.corners.iter().map(|&c| self.along(c)).collect();
        Ok(best_corner(&first, &second, before.normal, |_| true)?.unwrap_or(0))
    }

    /// The share of this outline that lies closest to the start of the one before, over the whole
    /// way around
    pub(super) fn closest_start(&self, before: &Self, start: f64) -> Result<f64, Limit> {
        const PLACES: u32 = 256;
        let round = |o: &Self| -> Vec<V3> {
            (0..PLACES)
                .map(|k| o.along(start + f64::from(k) / f64::from(PLACES)))
                .collect()
        };
        // here the outline before is the one that starts somewhere, so it turns the other way
        let turn = best_start(&round(self), &round(before), before.normal * -1.0)?;
        let share = start + turn;
        Ok(share - share.floor())
    }

    /// Where a guide comes closest to the outline
    pub(super) fn nearest(&self, guide: &Self) -> Meeting {
        const ROUNDS: usize = 28;
        let mut best = Meeting {
            share: 0.0,
            pass: 0.0,
            gap: f64::INFINITY,
        };
        // coarse first, then closer around the best pair. An outline through many points has short
        // curves
        let mut own = Around::whole(self);
        let mut other = Around::whole(guide);
        for _ in 0..ROUNDS {
            let passes = other.places();
            let shares = own.places();
            let on_ring: Vec<V3> = shares.iter().map(|&s| self.along(s)).collect();
            let (mut gap, mut at) = (f64::INFINITY, (0, 0));
            for (i, &w) in passes.iter().enumerate() {
                let p = guide.along(w);
                for (j, &q) in on_ring.iter().enumerate() {
                    let d = (p - q).len();
                    if d < gap {
                        (gap, at) = (d, (i, j));
                    }
                }
            }
            let pass = passes[at.0].clamp(0.0, 1.0);
            let share = if self.is_closed {
                shares[at.1]
            } else {
                shares[at.1].clamp(0.0, 1.0)
            };
            if gap < best.gap {
                best = Meeting { share, pass, gap };
            }
            own.close_in(share);
            other.close_in(pass);
        }
        if self.is_closed {
            best.share -= best.share.floor();
        }
        best
    }
}

/// The same places counted from the other end. The start of a ring stays where it is
fn from_behind(shares: &mut [f64]) {
    for s in shares.iter_mut() {
        *s = if *s == 0.0 { 0.0 } else { 1.0 - *s };
    }
    shares.sort_by(by_place);
}

/// Even steps around a share of a line, to both sides
struct Around {
    middle: f64,
    size: f64,
    steps: usize,
    is_whole: bool,
}

impl Around {
    fn whole(o: &Outline) -> Self {
        Self {
            middle: 0.5,
            size: 0.5,
            steps: (8 * o.curves.len()).max(256),
            is_whole: true,
        }
    }

    fn places(&self) -> Vec<f64> {
        let steps = self.steps as f64;
        (0..=self.steps)
            .map(|i| self.middle + self.size * (2.0 * i as f64 / steps - 1.0))
            .collect()
    }

    fn close_in(&mut self, middle: f64) {
        self.middle = middle;
        self.size = if self.is_whole {
            4.0 / self.steps as f64
        } else {
            self.size * 0.5
        };
        self.steps = 8;
        self.is_whole = false;
    }
}

/// Makes closed outlines run counterclockwise around the way of the loft, and open ones side by
/// side. `first` and `last` are the tips
pub(super) fn face_onward(rings: &mut [Outline], first: Option<V3>, last: Option<V3>) {
    for i in 0..rings.len() {
        let (done, rest) = rings.split_at_mut(i);
        let (own, after) = rest.split_at_mut(1);
        let own = &mut own[0];
        if !own.is_closed {
            // the front of an open loft is that of its first outline
            let Some(before) = done.last() else {
                continue;
            };
            let [a, b] = [0.0, 1.0].map(|s| before.along(s));
            let [c, d] = [0.0, 1.0].map(|s| own.along(s));
            if (a - c).len() + (b - d).len() > (a - d).len() + (b - c).len() {
                own.turn();
            }
            continue;
        }
        let from = done
            .last()
            .map(|r| r.middle)
            .or(first)
            .unwrap_or(own.middle);
        let to = after
            .first()
            .map(|r| r.middle)
            .or(last)
            .unwrap_or(own.middle);
        // a loft that turns back, like the wall of a cup, runs down inside with its rings the same
        // way around. Only where the outlines themselves turn does the way of the loft decide
        let same = done.last().map_or(0.0, |r| own.normal.dot(r.normal));
        let way = to - from;
        let sense = if same.abs() > 0.5 {
            same
        } else {
            own.normal.dot(way)
        };
        if sense < 0.0 {
            own.turn();
        }
        own.onward = if own.normal.dot(way) < 0.0 {
            own.normal * -1.0
        } else {
            own.normal
        };
    }
}

/// One place that all outlines share: `u` on the shared way, `share` on the outline, and the slopes
/// on both sides
#[derive(Clone, Copy, Debug)]
pub(super) struct Stop {
    pub(super) u: f64,
    pub(super) share: f64,
    before: f64,
    after: f64,
}

impl Stop {
    pub(super) fn new(u: f64, share: f64) -> Self {
        Self {
            u,
            share,
            before: 0.0,
            after: 0.0,
        }
    }
}

/// A line with the shared way along it: through all stops, always onward, smooth but for corners
#[derive(Clone, Debug)]
pub(super) struct Track {
    pub(super) line: Outline,
    /// Where the shared way begins, and the places that it passes
    stops: Vec<Stop>,
}

impl Track {
    /// Gives the stops slopes that never lead back. Those where `is_sharp` says so have two
    pub(super) fn new(
        line: Outline,
        mut stops: Vec<Stop>,
        is_sharp: impl Fn(usize) -> bool,
    ) -> Self {
        let rate: Vec<f64> = stops
            .windows(2)
            .map(|w| (w[1].share - w[0].share) / (w[1].u - w[0].u))
            .collect();
        let last = rate.len() - 1;
        for (i, s) in stops.iter_mut().enumerate() {
            let before = match i {
                0 if line.is_closed => rate[last],
                0 => rate[0],
                i => rate[i - 1],
            };
            let after = match i {
                i if i <= last => rate[i],
                _ if line.is_closed => rate[0],
                _ => rate[last],
            };
            if is_sharp(i) {
                (s.before, s.after) = (before, after);
            } else {
                // the harmonic mean stays below three times the smaller one
                let mean = 2.0 * before * after / (before + after);
                (s.before, s.after) = (mean, mean);
            }
        }
        Self { line, stops }
    }

    /// The share of the line at `u` on the shared way
    pub(super) fn share_at(&self, u: f64) -> f64 {
        let turns = if self.line.is_closed {
            (u - self.stops[0].u).floor()
        } else {
            0.0
        };
        let at = u - turns;
        let mut i = 0;
        while i + 2 < self.stops.len() && self.stops[i + 1].u <= at {
            i += 1;
        }
        let (a, b) = (self.stops[i], self.stops[i + 1]);
        let h = b.u - a.u;
        let t = (at - a.u) / h;
        let (t2, t3) = (t * t, t * t * t);
        turns
            + a.share * (2.0 * t3 - 3.0 * t2 + 1.0)
            + b.share * (3.0 * t2 - 2.0 * t3)
            + h * (a.after * (t3 - 2.0 * t2 + t) + b.before * (t3 - t2))
    }

    /// The place at `u` on the shared way
    pub(super) fn at(&self, u: f64) -> V3 {
        self.line.along(self.share_at(u))
    }

    /// Finds `u` for a share of the line
    pub(super) fn u_of(&self, share: f64) -> f64 {
        let start = self.stops[0];
        let s = if self.line.is_closed {
            share - (share - start.share).floor()
        } else {
            share
        };
        let (mut low, mut high) = (start.u, self.stops[self.stops.len() - 1].u);
        for _ in 0..50 {
            let middle = 0.5 * (low + high);
            if self.share_at(middle) < s {
                low = middle;
            } else {
                high = middle;
            }
        }
        0.5 * (low + high)
    }

    /// The `u` of a place that belongs to the stops, counted from the first of them
    pub(super) fn stop_u(&self, share: f64) -> f64 {
        if self.line.is_closed && share < self.stops[0].u {
            share + 1.0
        } else {
            share
        }
    }
}
