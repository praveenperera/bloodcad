//! How a loft leaves its first outline and arrives at its last one

use super::LoftEnd;
use super::outline::{Outline, Track};
use crate::error::ShapeErrorKind::BadAngle;
use crate::freeform::error::{
    FreeformError,
    FreeformErrorKind::{NotClosed, Pinched, Shape},
};
use crate::tolerance::SPECK;
use crate::trig::{atan2, sin_cos, sin_cos_degrees};
use crate::vector::{ORIGIN, V3};

/// Shares of an outline closer than this are the same place
const SAME_SHARE: f64 = 1e-7;

/// The first or the last end of a loft
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    First,
    Last,
}

impl LoftEnd {
    /// The directions in which the surface leaves the first outline, or arrives at the last one
    ///
    /// `at` are the columns and `next` is the row beside the outline or the tip
    pub(super) fn ways(
        self,
        ring: &Track,
        at: &[f64],
        next: &[V3],
        side: Side,
    ) -> Result<Option<Vec<V3>>, FreeformError> {
        let line = &ring.line;
        let has_side = line.is_closed && line.normal.len() > 0.0;
        match self {
            Self::Free | Self::Point(_) => Ok(None),
            Self::Along(d) => Ok(Some(vec![d.vector(); at.len()])),
            Self::Leaning(degrees) => {
                let leans = degrees.abs() < 90.0;
                if !leans {
                    return Err(Shape(BadAngle).at(line.along(0.0)));
                }
                if !has_side {
                    return Err(NotClosed.at(line.along(0.0)));
                }
                let (s, c) = sin_cos_degrees(degrees);
                let way = |&u| line.onward * c + line.outward(ring.share_at(u)) * s;
                Ok(Some(at.iter().map(way).collect()))
            }
            Self::Round(tip) => {
                let level = line.normal;
                if level.len() == 0.0 {
                    return Err(NotClosed.at(line.along(0.0)));
                }
                let flat = |&p: &V3| {
                    let way = match side {
                        Side::First => p - tip,
                        Side::Last => tip - p,
                    };
                    let flat = way - level * way.dot(level);
                    if flat.len() > SPECK {
                        Ok(flat.unit())
                    } else {
                        Err(Pinched.at(tip))
                    }
                };
                let ways = next.iter().map(flat).collect::<Result<_, _>>()?;
                Ok(Some(fanned(ways, at, level)))
            }
        }
    }
}

impl Outline {
    /// The way out of the outline, square to its normal
    ///
    /// At a corner it reaches farther, so that both sides move out by the same, and along a side it
    /// turns evenly from the one corner to the other
    fn outward(&self, share: f64) -> V3 {
        let way = self.way_at(share);
        let out = way.cross(self.normal).unit();
        let (Some(&first), Some(&last)) = (self.corners.first(), self.corners.last()) else {
            return out;
        };
        let s = share - share.floor();
        let next = self
            .corners
            .iter()
            .take_while(|&&c| c <= s + SAME_SHARE)
            .count();
        let from = if next == 0 {
            last - 1.0
        } else {
            self.corners[next - 1]
        };
        let to = self.corners.get(next).copied().unwrap_or(first + 1.0);
        if s - from <= SAME_SHARE {
            return self.corner_out(from);
        }
        let first = self.corner_out(from).dot(self.way_at(from + SAME_SHARE));
        let last = self.corner_out(to).dot(self.way_at(to - SAME_SHARE));
        let part = (s - from) / (to - from);
        out + way * (first * (1.0 - part) + last * part)
    }

    /// The way out at a corner. A corner sharper than about 30 degrees moves out less than its
    /// sides
    fn corner_out(&self, share: f64) -> V3 {
        let both = self.way_at(share - SAME_SHARE) + self.way_at(share + SAME_SHARE);
        both.cross(self.normal).unit() * (1.0 / (0.5 * both.len()).max(0.25))
    }
}

/// Level ways around a tip, turned a little where needed so that each lies onward from the one
/// before
///
/// Seen from the tip, an outline with a rib runs back beside it, and ways that do the same would
/// cross at the tip
fn fanned(mut ways: Vec<V3>, at: &[f64], normal: V3) -> Vec<V3> {
    let n = ways.len();
    let angle = angles(&ways, normal);
    let whole = angle[n];
    let goes_around = whole > 0.0;
    if !goes_around {
        return ways;
    }
    // begin at a column that has all others onward from it. A tip beside its outline has none
    for s in 0..n {
        let around = |values: &[f64], turn: f64| -> Vec<f64> {
            (0..=n)
                .map(|k| values[(s + k) % n] + if s + k < n { 0.0 } else { turn })
                .collect()
        };
        let stretch = around(&angle, whole);
        let (low, high) = (stretch[0] - 1e-9, stretch[n] + 1e-9);
        if stretch.iter().any(|&a| a < low || a > high) {
            continue;
        }
        let even = ordered(&stretch, &around(at, 1.0));
        for k in 0..n {
            let j = (s + k) % n;
            ways[j] = turned(ways[j], normal, even[k] - stretch[k]);
        }
        break;
    }
    ways
}

/// The angles from the first of level ways to all others, each counted on from the one before, and
/// the whole way around
pub(super) fn angles(ways: &[V3], normal: V3) -> Vec<f64> {
    let mut out = Vec::with_capacity(ways.len() + 1);
    let mut angle = 0.0;
    out.push(angle);
    for (j, &way) in ways.iter().enumerate() {
        let next = ways[(j + 1) % ways.len()];
        angle += atan2(way.cross(next).dot(normal), way.dot(next));
        out.push(angle);
    }
    out
}

pub(super) fn turned(way: V3, normal: V3, angle: f64) -> V3 {
    let (s, c) = sin_cos(angle);
    way * c + normal.cross(way) * s
}

/// The same angles where they rise evenly enough. Otherwise close ones that do, from the first to
/// the last, which has to be the larger one
pub(super) fn ordered(angles: &[f64], at: &[f64]) -> Vec<f64> {
    let last = angles.len() - 1;
    let (from, to) = (angles[0], angles[last]);
    let least = 0.05 * (to - from) / (at[last] - at[0]);
    let (mut stalls, mut jumps) = (false, false);
    let mut before: Option<f64> = None;
    for k in 0..last {
        // the last column of a ring with corners is its first again
        let is_step = at[k + 1] > at[k];
        if !is_step {
            continue;
        }
        let rate = (angles[k + 1] - angles[k]) / (at[k + 1] - at[k]);
        stalls |= rate < least;
        jumps |= before.is_some_and(|b| b.min(rate) < 0.25 * b.max(rate));
        before = Some(rate);
    }
    let mut out = angles.to_vec();
    if !stalls && !jumps {
        return out;
    }
    if stalls {
        let mut high: Vec<f64> = angles.iter().map(|a| a.clamp(from, to)).collect();
        let mut low = high.clone();
        for k in 1..=last {
            high[k] = high[k].max(high[k - 1]);
        }
        for k in (0..last).rev() {
            low[k] = low[k].min(low[k + 1]);
        }
        // the middle between both never runs back but may stand still, so half of an even turn comes
        // with it
        for k in 0..=last {
            let even = from + (to - from) * (at[k] - at[0]) / (at[last] - at[0]);
            out[k] = 0.25 * (high[k] + low[k]) + 0.5 * even;
        }
    }
    // a smooth line through uneven steps swings, so they get closer to each other
    for _ in 0..16 {
        let old = out.clone();
        for k in 1..last {
            let has_room = at[k + 1] > at[k - 1];
            if !has_room {
                continue;
            }
            let share = (at[k] - at[k - 1]) / (at[k + 1] - at[k - 1]);
            out[k] = 0.5 * (old[k] + old[k - 1] * (1.0 - share) + old[k + 1] * share);
        }
    }
    out
}

/// Length of the slope at one end of a chord if nothing is said about the other end
///
/// That is what an arc of a circle has, but by the way that the slope itself goes, so that a tall
/// dome narrows all the way up and does not bulge first. A slope that leads away from the chord
/// keeps a fifth of it
pub(super) fn leg(chord: V3, way: V3) -> f64 {
    let whole = chord.len();
    let ahead = chord.dot(way) / whole;
    if ahead > 0.0 {
        whole * (2.0 * ahead / (1.0 + ahead)).max(0.2)
    } else {
        0.2 * whole
    }
}

/// Lengths of the slopes that lead over a chord like an arc of an ellipse
///
/// That is a circle where both ends lean the same from the chord. The more the ends run side by
/// side, the closer both come to the chord itself, so that nothing jumps from one column to the next
pub(super) fn legs(chord: V3, from: V3, to: V3) -> [f64; 2] {
    let whole = chord.len();
    let e = from.dot(to);
    let size = 1.0 - e * e;
    let is_bent = size > 1e-9;
    if !is_bent {
        return [whole, whole];
    }
    let w = (0.5 * (1.0 + e)).max(0.0).sqrt();
    let k = 4.0 * w / (1.0 + w) / size;
    let t = 1f64.min(2.0 * size);
    let much = t * t * (3.0 - 2.0 * t);
    // no arc of a circle needs more than twice its chord
    let out = [
        chord.dot(from) - e * chord.dot(to),
        chord.dot(to) - e * chord.dot(from),
    ];
    out.map(|reach| whole + much * ((k * reach).clamp(0.5 * whole, 2.0 * whole) - whole))
}

/// The mean distance between the points of two rows
pub(super) fn mean_gap(a: &[V3], b: &[V3]) -> f64 {
    let sum = a
        .iter()
        .zip(b)
        .fold(0.0, |sum, (&p, &q)| sum + (p - q).len());
    sum / a.len() as f64
}

/// Whether a row is a single point
pub(super) fn is_tip(row: &[V3]) -> bool {
    row.iter().all(|&q| (q - row[0]).len() <= 0.0)
}

/// The sum of the turns from each way to the next, as the direction that they turn around
pub(super) fn turn_of(ways: &[V3]) -> V3 {
    let n = ways.len();
    (0..n)
        .fold(ORIGIN, |sum, j| sum + ways[j].cross(ways[(j + 1) % n]))
        .unit()
}
