//! Long Beziers along a smooth curve

use super::{NoisyRow, SmoothFit};
use crate::budget::step;
use crate::error::ShapeError;
use crate::vector::V3;

/// One place on the smooth curve, and the way along the curve to it
#[derive(Clone, Copy)]
struct Spot {
    at: V3,
    way: f64,
}

/// A Bezier for the curve from one place to another
pub(super) struct Piece {
    poles: [V3; 4],
    from: usize,
    to: usize,
}

/// The place on a cubic, and how fast it moves there
fn cubic_at([p, a, b, q]: [V3; 4], t: f64) -> (V3, V3) {
    let mix = |a: V3, b: V3| a * (1.0 - t) + b * t;
    let (first, second, third) = (mix(p, a), mix(a, b), mix(b, q));
    let (low, high) = (mix(first, second), mix(second, third));
    (mix(low, high), (high - low) * 3.0)
}

impl Piece {
    pub(super) fn poles(self) -> [V3; 4] {
        self.poles
    }

    /// The square of the distance from a point to a place on the piece that is as close as steps get
    /// from `start`
    fn strays(&self, p: V3, start: f64) -> f64 {
        let mut best = f64::INFINITY;
        let mut t = start;
        for _ in 0..8 {
            let (place, velocity) = cubic_at(self.poles, t);
            let off = p - place;
            best = best.min(off.dot(off));
            t = (t + off.dot(velocity) / velocity.dot(velocity).max(1e-300)).clamp(0.0, 1.0);
        }
        best
    }
}

/// Like the spread of a fit, but measured on the finished curve. It never says less than there is
pub(super) fn spread_of(
    row: &NoisyRow,
    f: &SmoothFit,
    pieces: &[Piece],
) -> Result<f64, ShapeError> {
    let n = row.points.len();
    // which piece starts at or runs over each place
    let over: Vec<&Piece> = pieces
        .iter()
        .flat_map(|piece| std::iter::repeat_n(piece, piece.to - piece.from))
        .collect();
    let mut sum = 0.0;
    for (i, &p) in row.points.iter().enumerate() {
        step(16)?;
        let k = row.beside(f, i)?;
        let strays = |piece: &Piece, at: usize| {
            piece.strays(p, (at - piece.from) as f64 / (piece.to - piece.from) as f64)
        };
        // a place between two pieces belongs to both
        let after = over.get(k).map(|&piece| strays(piece, k));
        let before = if k > 0 {
            Some(strays(over[k - 1], k))
        } else {
            row.is_closed().then(|| strays(over[n - 1], n))
        };
        sum += after
            .into_iter()
            .chain(before)
            .fold(f64::INFINITY, f64::min);
    }
    Ok((sum / n as f64).sqrt())
}

impl NoisyRow {
    /// Beziers that follow the smooth curve within `fit`, each as long as it can be
    ///
    /// Neighbors share the direction where they join
    pub(super) fn beziers(&self, f: &SmoothFit, fit: f64) -> Result<Vec<Piece>, ShapeError> {
        let n = self.points.len();
        let last = if self.is_closed() { n } else { n - 1 };
        let spots = self.spots(f, last);
        let mut out = Vec::new();
        let mut from = 0;
        while from < last {
            let third = self.step[from] / 3.0;
            let (p, q) = (f.places[from], f.places[self.after(from)]);
            // the curve itself is a cubic from each place to the next
            let mut poles = [
                p,
                p + self.slope(f, from) * third,
                q - self.slope(f, from + 1) * third,
                q,
            ];
            let leave = self.slope(f, from).unit();
            let mut to = from + 1;
            let mut reach = 2;
            while reach > 0 && to < last {
                let far = (to + reach).min(last);
                let arrive = self.slope(f, far).unit();
                let spots = &spots[2 * from..=2 * far];
                step(4 * spots.len())?;
                match one_bezier(spots, leave, arrive, fit) {
                    Some(longer) => {
                        poles = longer;
                        to = far;
                        reach *= 2;
                    }
                    None => reach /= 2,
                }
            }
            out.push(Piece { poles, from, to });
            from = to;
        }
        Ok(out)
    }

    /// Every place, and one halfway to the next
    fn spots(&self, f: &SmoothFit, last: usize) -> Vec<Spot> {
        let mut spots = Vec::with_capacity(2 * last + 1);
        let mut way = 0.0;
        for i in 0..last {
            let j = self.after(i);
            let (p, q) = (f.places[i], f.places[j]);
            let h = self.step[i];
            spots.push(Spot { at: p, way });
            spots.push(Spot {
                at: (p + q) * 0.5 - (f.bends[i] + f.bends[j]) * (h * h / 16.0),
                way: way + h / 2.0,
            });
            way += h;
        }
        spots.push(Spot {
            at: f.places[last % self.points.len()],
            way,
        });
        spots
    }
}

/// The Bezier with these end directions that comes closest to the spots, if all of them are within
/// `fit`
fn one_bezier(spots: &[Spot], leave: V3, arrive: V3, fit: f64) -> Option<[V3; 4]> {
    let (first, last) = (spots.first()?, spots.last()?);
    let (p, q) = (first.at, last.at);
    let whole = last.way - first.way;
    let mut at: Vec<f64> = spots.iter().map(|s| (s.way - first.way) / whole).collect();
    for _ in 0..4 {
        // least squares for how far both control points are from their ends
        let (mut aa, mut ab, mut bb, mut ay, mut by) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for (&t, spot) in at.iter().zip(spots) {
            let s = 1.0 - t;
            let a = leave * (3.0 * s * s * t);
            let b = arrive * (-3.0 * s * t * t);
            let rest = spot.at - p * (s * s * (s + 3.0 * t)) - q * (t * t * (t + 3.0 * s));
            aa += a.dot(a);
            ab += a.dot(b);
            bb += b.dot(b);
            ay += a.dot(rest);
            by += b.dot(rest);
        }
        let k = aa * bb - ab * ab;
        if k <= 1e-9 * aa * bb {
            return None;
        }
        let x = (ay * bb - by * ab) / k;
        let y = (by * aa - ay * ab) / k;
        // control points that lie behind their ends or far past them make loops
        let is_sane = |far: f64| far > 0.05 * whole && far < whole;
        if !is_sane(x) || !is_sane(y) {
            return None;
        }
        let made = [p, p + leave * x, q - arrive * y, q];
        let mut far = 0f64;
        let end = at.len() - 1;
        for (k, (t, spot)) in at.iter_mut().zip(spots).enumerate() {
            let (place, velocity) = cubic_at(made, *t);
            let off = place - spot.at;
            far = far.max(off.len());
            // a step toward the nearest place
            if k > 0 && k < end {
                *t = (*t - off.dot(velocity) / velocity.dot(velocity)).clamp(0.0, 1.0);
            }
        }
        if far <= fit {
            return Some(made);
        }
    }
    None
}
