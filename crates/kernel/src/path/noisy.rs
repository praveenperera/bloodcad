//! Smooth curves close by points that are a little off, such as those of a scanner

mod band;
mod beziers;

use super::{Loop, Path};
use crate::bounds::Bounds;
use crate::budget::step;
use crate::curve::Curve;
use crate::error::{
    ShapeError,
    ShapeErrorKind::{BadTolerance, Degenerate, OutOfReach, TooFine},
};
use crate::tolerance::SPECK;
use crate::trig::{exp, ln, pow};
use crate::vector::{ORIGIN, V2, V3, v2};
use crate::wire::{SpaceCurve, Wire};

use super::spline::Ends;
use band::Band;
use beziers::{Piece, spread_of};

/// Most points that one curve may smooth out
const MOST_NOISY: usize = 10_000;

/// Points that a curve has to pass close by, with the way along the curve from each to the next
///
/// The ends of an open row stay where they are
struct NoisyRow {
    points: Vec<V3>,
    step: Vec<f64>,
    ends: Ends,
}

/// A smooth curve as a cubic between each two places. `bends` are the second derivatives
struct SmoothFit {
    places: Vec<V3>,
    bends: Vec<V3>,
}

/// How much the bends of three neighbors change the place of the point in the middle
struct Pulls {
    before: f64,
    own: f64,
    after: f64,
}

impl NoisyRow {
    fn new(points: &[V3], ends: Ends) -> Result<Self, ShapeError> {
        if !points.iter().all(|p| p.is_in_reach()) {
            return Err(OutOfReach.into());
        }
        let is_same = |p: V3, q: V3| (p - q).len() <= SPECK;
        let mut kept: Vec<V3> = Vec::with_capacity(points.len());
        for &p in points {
            if kept.last().is_none_or(|&last| !is_same(p, last)) {
                kept.push(p);
            }
        }
        let least = match ends {
            Ends::Closed => {
                while kept.len() > 1 && is_same(kept[0], kept[kept.len() - 1]) {
                    kept.pop();
                }
                6
            }
            Ends::Open => {
                // the curve ends exactly at the last point, so the ones just before it go instead
                let end = *points.last().ok_or(Degenerate)?;
                while kept.last().is_some_and(|&last| is_same(end, last)) {
                    kept.pop();
                }
                if kept.is_empty() {
                    return Err(Degenerate.at(end));
                }
                kept.push(end);
                2
            }
        };
        if kept.len() < least {
            return Err(Degenerate.into());
        }
        if kept.len() > MOST_NOISY {
            return Err(TooFine.into());
        }
        Ok(Self {
            step: ways_between(&kept, ends),
            points: kept,
            ends,
        })
    }

    fn is_closed(&self) -> bool {
        self.ends == Ends::Closed
    }

    /// The row number before one, around the end of a closed row
    fn before(&self, i: usize) -> usize {
        let n = self.points.len();
        (i + n - 1) % n
    }

    fn after(&self, i: usize) -> usize {
        (i + 1) % self.points.len()
    }

    fn pulls(&self, i: usize) -> Pulls {
        let n = self.points.len();
        let (before, after) = (1.0 / self.step[self.before(i)], 1.0 / self.step[i % n]);
        Pulls {
            before,
            own: -before - after,
            after,
        }
    }

    /// Whether point `i` may move, as 1 or 0
    fn gives(&self, i: usize) -> f64 {
        let n = self.points.len();
        let is_end = i.is_multiple_of(n) || i % n == n - 1;
        if !self.is_closed() && is_end {
            0.0
        } else {
            1.0
        }
    }

    /// The curve with the least bend, where `soft` says how little the distance to the points counts
    ///
    /// This is the smoothing spline of Reinsch. It minimizes the sum of the squared distances plus
    /// `soft` times the integral of the squared second derivative
    fn fit(&self, soft: f64) -> Result<SmoothFit, ShapeError> {
        let n = self.points.len();
        step(4 * n)?;
        // an open curve has no bend at its ends, so unknown k belongs to point k + 1
        let (first, count) = match self.ends {
            Ends::Closed => (0, n),
            Ends::Open => (1, n - 2),
        };
        let mut band = Band::default();
        for k in 0..count {
            let i = k + first;
            let p = self.pulls(i);
            let (a, b, c) = (p.before, p.own, p.after);
            let (before, here) = (self.step[self.before(i)], self.step[i]);
            let give = [self.gives(i + n - 1), self.gives(i), self.gives(i + 1)];
            let own = give[0] * a * a + give[1] * b * b + give[2] * c * c;
            band.own.push((before + here) / 3.0 + soft * own);
            // an open row has no unknowns beyond its end, and these numbers go unused there
            let (b1, c1) = if self.is_closed() || i + 1 < n - 1 {
                let next = self.pulls(i + 1);
                (next.own, next.after)
            } else {
                (0.0, 0.0)
            };
            band.next
                .push(here / 6.0 + soft * (give[1] * b * c + give[2] * c * b1));
            band.after.push(soft * give[2] * c * c1);
            band.right.push(
                self.points[self.before(i)] * a
                    + self.points[i] * b
                    + self.points[self.after(i)] * c,
            );
        }
        let found = band.solved(self.ends);
        let mut bends = vec![ORIGIN; n];
        bends[first..first + count].copy_from_slice(&found);
        let places = (0..n).map(|i| {
            if self.gives(i) == 0.0 {
                return self.points[i];
            }
            let p = self.pulls(i);
            let pull = bends[self.before(i)] * p.before
                + bends[i] * p.own
                + bends[self.after(i)] * p.after;
            self.points[i] - pull * soft
        });
        Ok(SmoothFit {
            places: places.collect(),
            bends,
        })
    }

    /// The way that the curve goes at place `i`, per mm of `step`
    fn slope(&self, f: &SmoothFit, i: usize) -> V3 {
        let n = self.points.len();
        if !self.is_closed() && i == n - 1 {
            let h = self.step[i - 1];
            return (f.places[i] - f.places[i - 1]) * (1.0 / h)
                + (f.bends[i - 1] + f.bends[i] * 2.0) * (h / 6.0);
        }
        let (k, j) = (i % n, self.after(i));
        let h = self.step[k];
        (f.places[j] - f.places[k]) * (1.0 / h) - (f.bends[k] * 2.0 + f.bends[j]) * (h / 6.0)
    }

    /// The place on the curve beside point `i`, which can be another one than its own
    ///
    /// Errors along the curve can put a point beside another place. Every step gets closer, so this
    /// ends
    fn beside(&self, f: &SmoothFit, i: usize) -> Result<usize, ShapeError> {
        let last = self.points.len() - 1;
        let p = self.points[i];
        let far = |k: usize| {
            let off = p - f.places[k];
            off.dot(off)
        };
        let is_around_the_end = |k: usize, j: usize| k == 0 && j == last || k == last && j == 0;
        let mut k = i;
        loop {
            step(1)?;
            let neighbors = [self.after(k), self.before(k)].into_iter();
            let mut open = neighbors.filter(|&j| self.is_closed() || !is_around_the_end(k, j));
            match open.find(|&j| far(j) < far(k)) {
                Some(closer) => k = closer,
                None => return Ok(k),
            }
        }
    }

    /// The square of the distance from point `i` to the curve, taken as straight near a place
    fn strays(&self, f: &SmoothFit, i: usize) -> Result<f64, ShapeError> {
        let last = self.points.len() - 1;
        let k = self.beside(f, i)?;
        let off = self.points[i] - f.places[k];
        let way = self.slope(f, k).unit();
        // the curve goes on in both directions, but not beyond its ends or back from where it turns
        // around
        let back = if !self.is_closed() && k == 0 {
            0.0
        } else {
            way.dot(f.places[k] - f.places[self.before(k)]).max(0.0)
        };
        let ahead = if !self.is_closed() && k == last {
            0.0
        } else {
            way.dot(f.places[self.after(k)] - f.places[k]).max(0.0)
        };
        let rest = off - way * off.dot(way).clamp(-back, ahead);
        Ok(rest.dot(rest))
    }

    /// The typical distance of the points from the curve: the root of the mean square
    fn spread(&self, f: &SmoothFit) -> Result<f64, ShapeError> {
        let mut sum = 0.0;
        for i in 0..self.points.len() {
            sum += self.strays(f, i)?;
        }
        Ok((sum / self.points.len() as f64).sqrt())
    }

    /// The smoothest curve whose typical distance from the points is `noise`
    fn smoothed(&mut self, noise: f64) -> Result<SmoothFit, ShapeError> {
        let mut f = SmoothFit {
            places: self.points.clone(),
            bends: Vec::new(),
        };
        // the way along rough points is longer than along the curve, so it is measured again on the
        // result
        for _ in 0..4 {
            self.step = ways_between(&f.places, self.ends);
            let whole = self.step.iter().fold(0.0, |sum, h| sum + h);
            let mean = whole / self.step.len() as f64;
            // `soft` over the step is about the fourth power of the length below which details
            // vanish
            let mut low = ln(pow(0.1 * mean, 4.0) / mean);
            let mut high = ln(pow(whole, 4.0) / mean);
            // few points far apart move a lot even then. Without any smoothing they would not move at
            // all
            while self.spread(&self.fit(exp(low))?)? >= noise {
                low -= 3.0;
            }
            for _ in 0..25 {
                let middle = 0.5 * (low + high);
                if self.spread(&self.fit(exp(middle))?)? < noise {
                    low = middle;
                } else {
                    high = middle;
                }
            }
            f = self.fit(exp(low))?;
        }
        Ok(f)
    }
}

/// The way along the curve from each place on it to the next
fn ways_between(places: &[V3], ends: Ends) -> Vec<f64> {
    let n = places.len();
    let count = if ends == Ends::Closed { n } else { n - 1 };
    let ways: Vec<f64> = (0..count)
        .map(|i| (places[(i + 1) % n] - places[i]).len())
        .collect();
    let sum = ways.iter().fold(0.0, |sum, w| sum + w);
    // points that are close together may not end up in one place
    let least = 0.01 * sum / count as f64;
    ways.into_iter().map(|w| w.max(least)).collect()
}

/// The Beziers of a smooth curve near the points
fn smooth_curves(points: &[V3], noise: f64, ends: Ends) -> Result<Vec<[V3; 4]>, ShapeError> {
    let is_usable = noise >= SPECK;
    if !is_usable {
        return Err(BadTolerance.into());
    }
    let mut row = NoisyRow::new(points, ends)?;
    let around = Bounds::of(&row.points);
    // more than that would leave nothing of the shape
    if noise > 0.1 * around.size().len() {
        return Err(BadTolerance.into());
    }
    if let [from, to] = row.points[..] {
        let way = (to - from) * (1.0 / 3.0);
        return Ok(vec![[from, from + way, to - way, to]]);
    }
    let mut aim = noise;
    for _ in 0..12 {
        let f = row.smoothed(aim)?;
        let pieces = row.beziers(&f, aim / 10.0)?;
        if spread_of(&row, &f, &pieces)? <= 1.1 * noise {
            return Ok(pieces.into_iter().map(Piece::poles).collect());
        }
        // where the curve bends sharply, it is farther away than its direction there says
        aim *= 0.8;
    }
    Err(BadTolerance.into())
}

fn lifted(p: V2) -> V3 {
    p.at_height(0.0)
}

fn dropped(p: V3) -> V2 {
    v2(p.x, p.y)
}

impl Loop {
    /// Smooth closed curve that passes close by the points in their order, for scanned or measured
    /// outlines
    ///
    /// `noise` is how far a point typically lies from the true outline, in mm. The curve is the
    /// smoothest one whose distance from the points has that root mean square. So it keeps details
    /// that are larger than the noise and drops the rest, and too much noise rounds off more than it
    /// has to. Corners become round. A point that repeats the one before it counts once, as a scanner
    /// that stands still says nothing new. Needs at least 6 points. Fails with `BadTolerance` when the
    /// noise is below 0.00002 mm or over a tenth of the size, or when no curve comes out whose
    /// distance is below 1.1 times the noise
    pub fn near_points(points: &[V2], noise: f64) -> Result<Self, ShapeError> {
        let all: Vec<V3> = points.iter().copied().map(lifted).collect();
        let curves = smooth_curves(&all, noise, Ends::Closed)?;
        let curves = curves.into_iter().map(|b| {
            let [from, a, b, to] = b.map(dropped);
            Curve::Bezier { from, a, b, to }
        });
        Ok(Self::of_curves(curves.collect()))
    }
}

impl Path {
    /// Smooth curve from the pen close by the points, which ends exactly at the last one
    ///
    /// `noise` works as in [`Loop::near_points`]. Draw one such curve per side to keep the corners of
    /// an outline
    pub fn near_points(&mut self, points: &[V2], noise: f64) -> Result<&mut Self, ShapeError> {
        if points.is_empty() {
            return Err(Degenerate.in_sketch(self.place()));
        }
        let all: Vec<V3> = std::iter::once(self.place())
            .chain(points.iter().copied())
            .map(lifted)
            .collect();
        for b in smooth_curves(&all, noise, Ends::Open)? {
            let [_, a, b, to] = b.map(dropped);
            let from = self.place();
            self.follow(Curve::Bezier { from, a, b, to })?;
        }
        Ok(self)
    }
}

impl Wire {
    /// Smooth curve in space close by the points, from the first one to the last
    ///
    /// `noise` works as in [`Loop::near_points`]. Both ends stay exactly at their points
    pub fn near_points(points: &[V3], noise: f64) -> Result<Self, ShapeError> {
        Self::of_cubics(smooth_curves(points, noise, Ends::Open)?)
    }

    /// Smooth closed curve in space close by the points, as [`Loop::near_points`] draws it
    pub fn ring_near_points(points: &[V3], noise: f64) -> Result<Self, ShapeError> {
        Self::of_cubics(smooth_curves(points, noise, Ends::Closed)?)
    }

    fn of_cubics(cubics: Vec<[V3; 4]>) -> Result<Self, ShapeError> {
        Self::chained(
            cubics
                .into_iter()
                .map(|[from, a, b, to]| SpaceCurve::Bezier { from, a, b, to }),
        )
    }
}
