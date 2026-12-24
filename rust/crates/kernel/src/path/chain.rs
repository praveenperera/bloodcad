//! Chains of curves as other programs write them, with rounded numbers and any scale

use std::f64::consts::{PI, TAU};

use super::{Loop, Path};
use crate::affine::Affine2;
use crate::curve::Curve;
use crate::error::{
    ShapeError,
    ShapeErrorKind::{Degenerate, Nothing, OutOfReach, Singular},
};
use crate::tolerance::SPECK;
use crate::trig::sin_cos;
use crate::vector::V2;

/// Ends closer than this belong together, in mm. Files round their numbers, and Booleans would drop
/// a shorter edge anyway
const CLOSE: f64 = SPECK;
/// How far the lines that stand in for an arc whose center is out of reach may be from it, in mm
const FAR_CHORD: f64 = 0.001;
/// Most lines that stand in for one arc whose center is out of reach
const FAR_STEPS: u32 = 1000;

/// A chain of curves from a file
#[derive(Clone, Debug, PartialEq)]
pub enum Chain {
    /// The ends meet
    Closed(Loop),
    /// The ends are apart. [`Path::close`] joins them with a line
    Open(Path),
}

impl Chain {
    /// The curves in order
    pub fn curves(&self) -> &[Curve] {
        match self {
            Self::Closed(l) => l.curves(),
            Self::Open(p) => p.curves(),
        }
    }

    /// One chain out of several paths, each with whether it runs backward in the chain
    ///
    /// The start of each path moves to the end of the one before, as files round both ends. With
    /// `is_ring` the last end moves to the first start in the same way. A lone curve stays open.
    /// Fails with `Nothing` without a curve
    pub fn of_paths<'a>(
        paths: impl IntoIterator<Item = (&'a Path, bool)>,
        is_ring: bool,
    ) -> Result<Self, ShapeError> {
        let mut curves: Vec<Curve> = Vec::new();
        for (path, is_reversed) in paths {
            let end = curves.last().map(|c| c.to_point());
            let first = curves.len();
            if is_reversed {
                curves.extend(path.curves.iter().rev().map(|c| c.reversed()));
            } else {
                curves.extend(&path.curves);
            }
            if let (Some(end), Some(next)) = (end, curves.get_mut(first)) {
                *next = next.pinned(end, next.to_point());
            }
        }
        let (Some(&head), Some(&tail)) = (curves.first(), curves.last()) else {
            return Err(Nothing.into());
        };
        let first = head.from_point();
        if is_ring && curves.len() > 1 {
            let last = curves.len() - 1;
            curves[last] = tail.pinned(tail.from_point(), first);
            return Ok(Self::Closed(Loop { curves }));
        }
        Ok(Self::Open(Path {
            first,
            last: tail.to_point(),
            curves,
        }))
    }
}

/// Collects the curves of one chain, places them and drops the ones without length
///
/// The numbers that it takes are those of a file. A step shorter than 0.00002 mm waits for the next
/// curve, which then starts where the last one ended
#[derive(Clone, Debug)]
pub struct ChainPen {
    place: Affine2,
    /// The last point, in the numbers of the file
    from: V2,
    chain: Path,
}

impl ChainPen {
    /// Starts a chain at a point of the file. `place` takes points of the file to millimeters
    pub fn new(place: Affine2, start: V2) -> Result<Self, ShapeError> {
        let spread = place.x.cross(place.y).abs();
        if spread.is_nan() || spread <= 1e-9 * place.x.len() * place.y.len() {
            return Err(Singular.into());
        }
        Ok(Self {
            place,
            from: start,
            chain: Path::start(place.point(start))?,
        })
    }

    /// The last point, in the numbers of the file
    pub fn at(&self) -> V2 {
        self.from
    }

    /// Number of curves so far
    pub fn curve_count(&self) -> usize {
        self.chain.curves.len()
    }

    /// Adds a placed curve that starts at the last point
    fn add(&mut self, c: Curve) -> Result<(), ShapeError> {
        self.chain.last = in_reach(c.to_point())?;
        self.chain.curves.push(c);
        Ok(())
    }

    /// A line to a placed point, unless that is next to the last one
    fn line_on(&mut self, end: V2) -> Result<(), ShapeError> {
        let end = in_reach(end)?;
        let from = self.chain.last;
        if (end - from).len() > CLOSE {
            self.add(Curve::Line { from, to: end })?;
        }
        Ok(())
    }

    /// A straight line
    pub fn line_to(&mut self, to: V2) -> Result<(), ShapeError> {
        self.from = to;
        self.line_on(self.place.point(to))
    }

    /// Part of an ellipse: `center + u cos t + v sin t`, from `start` through `sweep` radians, which
    /// ends at `to`
    ///
    /// An arc around a center that is out of reach becomes lines within 0.001 mm of it
    pub fn arc_to(
        &mut self,
        to: V2,
        center: V2,
        [u, v]: [V2; 2],
        start: f64,
        sweep: f64,
    ) -> Result<(), ShapeError> {
        // the longest a file can mean is a whole turn, and anything else would not end
        if sweep.is_nan() || sweep.abs() > TAU + 1e-9 || !start.is_finite() {
            return Err(OutOfReach.into());
        }
        let on = |angle: f64| {
            let (s, k) = sin_cos(angle);
            center + u * k + v * s
        };
        if sweep.abs() > PI {
            // a closed loop needs two curves, so a full circle comes as two halves
            let (middle, half) = (start + sweep / 2.0, sweep / 2.0);
            self.arc_to(on(middle), center, [u, v], start, half)?;
            return self.arc_to(to, center, [u, v], middle, half);
        }
        self.from = to;
        let m = self.place;
        let (middle, a, b) = (m.point(center), m.vector(u), m.vector(v));
        let long = a.len().max(b.len());
        if !(a.is_in_reach() && b.is_in_reach() && middle.is_in_reach()) {
            // programs write nearly straight sides as arcs around a center far away. Core arcs do
            // not reach that far, but a few lines follow such a side: over an angle s they leave it
            // by r s² / 8
            let steps = (sweep.abs() * (long / (8.0 * FAR_CHORD)).sqrt()).ceil();
            if steps.is_nan() || steps > f64::from(FAR_STEPS) {
                return Err(OutOfReach.into());
            }
            let count = steps as u32;
            for i in 1..=count {
                let end = if i == count {
                    to
                } else {
                    on(start + sweep * f64::from(i) / f64::from(count))
                };
                self.line_on(m.point(end))?;
            }
            return Ok(());
        }
        // an arc shorter than the shortest edge has nothing to show
        if long * sweep.abs() <= CLOSE {
            return Ok(());
        }
        self.add(Curve::Arc {
            from: self.chain.last,
            to: m.point(to),
            center: middle,
            u: a,
            v: b,
            start,
            sweep,
        })
    }

    /// A cubic Bezier curve with two control points
    pub fn cubic_to(&mut self, a: V2, b: V2, to: V2) -> Result<(), ShapeError> {
        let from = self.chain.last;
        let [a, b, end] = [a, b, to].map(|p| self.place.point(p));
        self.from = to;
        for p in [a, b, end] {
            in_reach(p)?;
        }
        // the curve stays within the hull of its points, and one this short waits for the next
        // curve
        if [a, b, end].iter().all(|&p| (p - from).len() <= CLOSE) {
            return Ok(());
        }
        if is_straight([from, a, b, end]) {
            return self.add(Curve::Line { from, to: end });
        }
        let curve = Curve::Bezier {
            from,
            a,
            b,
            to: end,
        };
        if (end - from).len() > CLOSE {
            return self.add(curve);
        }
        // a closed loop needs two curves
        curve
            .split(&[0.5])
            .into_iter()
            .try_for_each(|c| self.add(c))
    }

    /// A quadratic Bezier curve, which is a cubic one with its control points on the way to `a`
    pub fn quadratic_to(&mut self, a: V2, to: V2) -> Result<(), ShapeError> {
        let from = self.from;
        let toward = |p: V2| p + (a - p) * (2.0 / 3.0);
        self.cubic_to(toward(from), toward(to), to)
    }

    /// Ends the chain, with a line back to the start if `is_closed` says so. Nothing remains of a
    /// lone point
    ///
    /// Ends that meet close the chain either way
    pub fn finish(self, is_closed: bool) -> Result<Option<Chain>, ShapeError> {
        let mut chain = self.chain;
        let Some(&tail) = chain.curves.last() else {
            return Ok(None);
        };
        if (chain.first - chain.last).len() > CLOSE {
            return Ok(Some(if is_closed {
                Chain::Closed(chain.close()?)
            } else {
                Chain::Open(chain)
            }));
        }
        // one curve that ends where it starts is a cusp or a line there and back
        if chain.curves.len() == 1 {
            return Err(Degenerate.in_sketch(chain.first));
        }
        let last = chain.curves.len() - 1;
        chain.curves[last] = tail.pinned(tail.from_point(), chain.first);
        Ok(Some(Chain::Closed(Loop {
            curves: chain.curves,
        })))
    }
}

fn in_reach(p: V2) -> Result<V2, ShapeError> {
    if p.is_in_reach() {
        Ok(p)
    } else {
        Err(OutOfReach.into())
    }
}

/// Whether a line from end to end follows a cubic curve, going forward all the way
fn is_straight(c: [V2; 4]) -> bool {
    let along = c[3] - c[0];
    let length = along.len();
    if length <= CLOSE {
        return false;
    }
    let mut last = 0.0;
    c[1..].iter().all(|&p| {
        let from = p - c[0];
        let reached = along.dot(from);
        let goes_on = (along.cross(from) / length).abs() <= CLOSE && reached >= last;
        last = reached;
        goes_on
    })
}
