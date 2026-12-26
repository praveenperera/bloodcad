//! How well two outlines lie on each other, and how far one is turned against the other

use super::{WayAround, best_start};
use crate::budget::Limit;
use crate::trig::atan2;
use crate::vector::{ORIGIN, V3};

/// Two outlines with their points brought together, by sums over the way around
#[derive(Clone, Copy)]
pub(crate) struct Match {
    /// The mean product of points that meet
    along: f64,
    /// The same with the second outline turned back by a quarter
    across: f64,
    /// The mean squares of the points of both
    sizes: (f64, f64),
}

impl Match {
    /// 1 for outlines that differ only in size, less the more they turn or differ
    pub(crate) fn worth(self) -> f64 {
        self.along / (self.sizes.0 * self.sizes.1).sqrt()
    }

    /// How far the second outline turns against the first, counterclockwise around the way up, in
    /// radians
    pub(crate) fn turn(self) -> f64 {
        atan2(self.across, self.along)
    }
}

/// The match of outlines whose points meet by their numbers
pub(crate) fn edges_match(a: &[V3], b: &[V3], up: V3) -> Match {
    let n = a.len();
    let steps = |ring: &[V3]| -> Vec<f64> {
        (0..n)
            .map(|i| (ring[(i + 1) % n] - ring[i]).len())
            .collect()
    };
    let (steps, others) = (steps(a), steps(b));
    let round: f64 = steps.iter().fold(0.0, |sum, s| sum + s);
    let other_round: f64 = others.iter().fold(0.0, |sum, s| sum + s);
    // each edge counts by its mean share of both ways
    let weights: Vec<f64> = steps
        .iter()
        .zip(&others)
        .map(|(s, o)| 0.5 * (s / round + o / other_round))
        .collect();
    let (from, to) = (around_mean(a, &weights), around_mean(b, &weights));
    let mut m = Match {
        along: 0.0,
        across: 0.0,
        sizes: (0.0, 0.0),
    };
    for (i, weight) in weights.iter().enumerate() {
        let j = (i + 1) % n;
        let (p, q, r, s) = (from[i], from[j], to[i], to[j]);
        let w = weight / 6.0;
        m.along += w * (2.0 * (p.dot(r) + q.dot(s)) + p.dot(s) + q.dot(r));
        m.across += w * up.dot((p.cross(r) + q.cross(s)) * 2.0 + p.cross(s) + q.cross(r));
        m.sizes.0 += 2.0 * w * (p.dot(p) + q.dot(q) + p.dot(q));
        m.sizes.1 += 2.0 * w * (r.dot(r) + s.dot(s) + r.dot(s));
    }
    m
}

/// The corners of a polygon seen from the mean of its edges
fn around_mean(corners: &[V3], weights: &[f64]) -> Vec<V3> {
    let n = corners.len();
    let mean = weights.iter().enumerate().fold(ORIGIN, |sum, (i, w)| {
        sum + (corners[i] + corners[(i + 1) % n]) * (0.5 * w)
    });
    corners.iter().map(|&p| p - mean).collect()
}

/// The match of outlines that join by the share of the way around, from the start that fits best
pub(crate) fn shares_match(a: &[V3], b: &[V3], up: V3) -> Result<Match, Limit> {
    let start = best_start(a, b, up)?;
    let (first, second) = (WayAround::new(a), WayAround::new(b));
    // the product with these is the one across
    let turned: Vec<V3> = b.iter().map(|p| p.cross(up)).collect();
    let back = WayAround::new(&turned);
    Ok(Match {
        along: first.fit(&second, start)?.0,
        across: first.fit(&back, start)?.0,
        sizes: (first.fit(&first, 0.0)?.0, second.fit(&second, 0.0)?.0),
    })
}
