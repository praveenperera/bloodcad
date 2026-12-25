//! Places that a ball can touch together, with the ways from there to its middle

use super::ROUNDING;
use crate::vector::{ORIGIN, V3};

/// Places that a ball can touch, together with the directions from there to its middle
#[derive(Clone)]
pub(super) struct Patch {
    /// A convex outline in one plane, the two ends of a segment, or a point
    pub(super) at: Vec<V3>,
    /// The directions, each of length one: a single one for a facet, the two ends of an arc for an
    /// edge, and the three corners of a piece of the sphere for a tip
    pub(super) ways: Vec<V3>,
    pub(super) cuts: u32,
}

impl Patch {
    pub(super) fn new(at: Vec<V3>, ways: Vec<V3>) -> Self {
        Self { at, ways, cuts: 0 }
    }

    /// The direction in the middle, and how far any other one is from it
    pub(super) fn way(&self) -> (V3, f64) {
        let mean = self.ways.iter().fold(ORIGIN, |sum, &w| sum + w).unit();
        // along an arc and inside of a piece of the sphere that is smaller than a half of it, the
        // farthest one is at a corner
        let spread = self.ways.iter().map(|&w| (w - mean).len());
        (mean, spread.fold(0.0, f64::max))
    }

    /// Corners of a shape around all of the directions. None when they are too far apart for it
    ///
    /// Balls of one radius that touch one place have their middles on a piece of a sphere, and this
    /// is the flat shape around it. It is thinner than the piece is wide by a square, so directions
    /// need few cuts
    pub(super) fn around_ways(&self) -> Option<Vec<V3>> {
        match self.ways[..] {
            [way] => Some(vec![way]),
            [a, b] => {
                // the third one is where the tangents at both ends meet
                let wide = 1.0 + a.dot(b);
                (wide > 0.1).then(|| vec![a, b, (a + b) * (1.0 / wide)])
            }
            [a, b, c] => {
                // no place of the flat triangle is nearer to the middle of the sphere than this,
                // as the square of it is 1 less a product of shares, which is a third at most, times
                // the square of a side
                let side = (b - a).len().max((c - b).len()).max((a - c).len());
                let near = 1.0 - side * side / 3.0;
                (near > 0.1).then(|| {
                    let more = 1.0 / near.sqrt();
                    vec![a, b, c, a * more, b * more, c * more]
                })
            }
            _ => None,
        }
    }

    pub(super) fn middle(&self) -> V3 {
        let sum = self.at.iter().fold(ORIGIN, |sum, &p| sum + p);
        sum * (1.0 / self.at.len() as f64)
    }

    /// The longest way from one of its corners to another one
    pub(super) fn longest(&self) -> V3 {
        let mut best = ORIGIN;
        for (i, &p) in self.at.iter().enumerate() {
            for &q in &self.at[i + 1..] {
                if (q - p).len() > best.len() {
                    best = q - p;
                }
            }
        }
        best
    }

    /// How far it reaches along a direction, from where to where
    fn span(&self, along: V3) -> (f64, f64) {
        let reach = |(low, high): (f64, f64), &p: &V3| {
            let x = p.dot(along);
            (low.min(x), high.max(x))
        };
        self.at
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), reach)
    }

    /// Both halves across its longest side
    pub(super) fn cut_longest(&self) -> [Self; 2] {
        self.cut_along(self.longest())
    }

    /// Both halves of how far it reaches along a direction, or of its longest side when that is
    /// nothing
    pub(super) fn cut_along(&self, along: V3) -> [Self; 2] {
        let along = along.unit();
        let (low, high) = self.span(along);
        if high - low < ROUNDING {
            let along = self.longest().unit();
            let (low, high) = self.span(along);
            return self.cut_across(along, (low + high) / 2.0);
        }
        self.cut_across(along, (low + high) / 2.0)
    }

    /// Both halves on the two sides of a plane
    fn cut_across(&self, along: V3, middle: f64) -> [Self; 2] {
        let side = |sign: f64| {
            let height = |p: V3| sign * (p.dot(along) - middle);
            let mut at = Vec::with_capacity(self.at.len() + 1);
            for (i, &p) in self.at.iter().enumerate() {
                let q = self.at[(i + 1) % self.at.len()];
                let (x, y) = (height(p), height(q));
                if x >= 0.0 {
                    at.push(p);
                }
                // a segment has one side only
                let is_side = self.at.len() > 2 || i == 0;
                if is_side && (x > 0.0 && y < 0.0 || x < 0.0 && y > 0.0) {
                    at.push(p + (q - p) * (x / (x - y)));
                }
            }
            Self {
                at,
                ways: self.ways.clone(),
                cuts: self.cuts + 1,
            }
        };
        [side(1.0), side(-1.0)]
    }

    /// Both halves of the directions
    pub(super) fn cut_ways(&self) -> [Self; 2] {
        let with = |ways: Vec<V3>| Self {
            at: self.at.clone(),
            ways,
            cuts: self.cuts + 1,
        };
        if let &[a, b, c] = &self.ways[..] {
            let sides = [(b - a).len(), (c - b).len(), (a - c).len()];
            let [a, b, c] = if sides[0] >= sides[1] && sides[0] >= sides[2] {
                [a, b, c]
            } else if sides[1] >= sides[2] {
                [b, c, a]
            } else {
                [c, a, b]
            };
            let half = (a + b).unit();
            return [with(vec![a, half, c]), with(vec![half, b, c])];
        }
        let (first, last) = (self.ways[0], self.ways[self.ways.len() - 1]);
        let half = (first + last).unit();
        [with(vec![first, half]), with(vec![half, last])]
    }
}
