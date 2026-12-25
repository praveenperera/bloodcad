//! Closed rings in one plane, and what two of them have to do with each other

use super::super::along::slide;
use super::super::stations::Station;
use super::{WALL_SLACK, WallSide};
use crate::budget::{Limit, step};
use crate::tolerance::JOIN;
use crate::vector::{V2, V3, v2};

/// The numbers and ends of every side of a ring
pub(super) fn sides(ring: &[V3]) -> impl Iterator<Item = (V3, V3)> {
    let next = ring.iter().cycle().skip(1);
    ring.iter().copied().zip(next.copied())
}

/// A ring and its normal. A mitered one slides back along the piece before the corner until it is
/// square to that
pub(super) fn level_ring(row: &[V3], stop: &Station) -> (Vec<V3>, V3) {
    let mut row = row.to_vec();
    if stop.is_corner() {
        slide(&mut row, stop.at, stop.before, stop.before);
        (row, stop.before)
    } else {
        (row, stop.normal())
    }
}

/// Twice the area inside a ring, seen against its normal
pub(super) fn ring_area(ring: &[V3], normal: V3) -> f64 {
    ring[1..].windows(2).fold(0.0, |sum, w| {
        sum + (w[0] - ring[0]).cross(w[1] - ring[0]).dot(normal)
    })
}

/// Whether a ring has no dents
pub(super) fn is_convex(ring: &[V3], normal: V3) -> bool {
    let ways: Vec<V3> = sides(ring)
        .map(|(a, b)| b - a)
        .filter(|s| s.len() > JOIN)
        .collect();
    let next = ways.iter().cycle().skip(1);
    !ways
        .iter()
        .zip(next)
        .any(|(a, b)| a.cross(*b).dot(normal) < -1e-9 * a.len() * b.len())
}

/// The least distance between two rings in one plane that do not cross
pub(super) fn rings_gap(a: &[V3], b: &[V3]) -> Result<f64, Limit> {
    let mut least = f64::INFINITY;
    for (points, ring) in [(a, b), (b, a)] {
        for (from, to) in sides(ring) {
            step(points.len())?;
            let way = to - from;
            let square = way.dot(way);
            for &p in points {
                let off = p - from;
                let t = if square > 0.0 {
                    (off.dot(way) / square).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let gap = off - way * t;
                least = least.min(gap.dot(gap));
            }
        }
    }
    Ok(least.sqrt())
}

/// A stretch along a line
#[derive(Clone, Copy)]
struct Stretch {
    low: f64,
    high: f64,
}

impl Stretch {
    const EMPTY: Self = Self {
        low: f64::INFINITY,
        high: f64::NEG_INFINITY,
    };
    const WHOLE: Self = Self {
        low: f64::NEG_INFINITY,
        high: f64::INFINITY,
    };

    fn with(self, low: f64, high: f64) -> Self {
        Self {
            low: self.low.min(low),
            high: self.high.max(high),
        }
    }

    /// The part of it between two places
    fn within(self, a: f64, b: f64) -> Self {
        Self {
            low: self.low.max(a.min(b)),
            high: self.high.min(a.max(b)),
        }
    }
}

/// Whether side `i` of a ring can move by `far` and is still that far from all others in some place
pub(super) fn side_has_room(ring: &[V3], i: usize, normal: V3, side: WallSide, far: f64) -> bool {
    let n = ring.len();
    let own = ring[(i + 1) % n] - ring[i];
    let long = own.len();
    if long <= WALL_SLACK {
        return false;
    }
    let way = own * (1.0 / long);
    let left = normal.cross(way) * side.sign();
    let turn = normal * side.sign();
    // from where to where each other side is too close, measured along this one
    let mut taken: Vec<Stretch> = Vec::new();
    for j in (0..n).filter(|&j| j != i) {
        let (a, b) = (ring[j] - ring[i], ring[(j + 1) % n] - ring[i]);
        let beside = close_stretch(a, b, way, left, far);
        if beside.low < beside.high {
            taken.push(beside);
        }
        // a wall goes sharp around a corner, and takes what is beside both of its sides
        let next = ring[(j + 2) % n] - ring[(j + 1) % n];
        if (b - a).cross(next).dot(turn) >= 0.0 {
            continue;
        }
        let around = corner_stretch([b - a, next], b, way, left, turn, far);
        if around.low < around.high {
            taken.push(around);
        }
    }
    taken.sort_by(|a, b| a.low.total_cmp(&b.low));
    let mut free = 0f64;
    for t in taken {
        if t.low >= long {
            break;
        }
        if t.low > free + WALL_SLACK {
            return true;
        }
        free = free.max(t.high);
    }
    free + WALL_SLACK < long
}

/// Where along a side that has moved by `far` to its `left` it is closer than that to the line from
/// `a` to `b`
fn close_stretch(a: V3, b: V3, way: V3, left: V3, far: f64) -> Stretch {
    // the places of both ends, seen from the moved line
    let p = v2(a.dot(way), a.dot(left) - far);
    let q = v2(b.dot(way), b.dot(left) - far);
    let mut out = Stretch::EMPTY;
    for e in [p, q] {
        if e.y.abs() < far {
            let half = (far * far - e.y * e.y).sqrt();
            out = out.with(e.x - half, e.x + half);
        }
    }
    // between its ends, the side is too close to the line from one edge of its band to the other
    let along: V2 = q - p;
    let whole = along.len();
    if whole > 0.0 && along.y != 0.0 {
        for edge in [-far, far] {
            let x = p.x - (edge * whole + p.y * along.x) / along.y;
            let t = (v2(x, 0.0) - p).dot(along) / (whole * whole);
            if t > 0.0 && t < 1.0 {
                out = out.with(x, x);
            }
        }
    }
    out
}

/// Where along the moved side it lies beside both sides of a corner at `b` that the wall goes
/// around
fn corner_stretch(lines: [V3; 2], b: V3, way: V3, left: V3, turn: V3, far: f64) -> Stretch {
    let mut out = Stretch::WHOLE;
    for line in lines {
        if line.len() <= JOIN {
            continue;
        }
        // how far the moved line is from this side, at its start and for each mm
        let across = turn.cross(line).unit();
        let (start, rate) = ((left * far - b).dot(across), way.dot(across));
        if rate.abs() < 1e-9 {
            if start < -WALL_SLACK || start > far {
                out.high = f64::NEG_INFINITY;
            }
            continue;
        }
        out = out.within(-start / rate, (far - start) / rate);
    }
    out
}
