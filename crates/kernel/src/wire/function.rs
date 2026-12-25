//! Curves through the places that a function gives

use super::{SpaceCurve, Wire};
use crate::error::ShapeError;
use crate::error::ShapeErrorKind::{Degenerate, OutOfReach, TooFine};
use crate::tolerance::{MOST_POINTS, SPECK, Tolerance};
use crate::vector::V3;

/// Pieces that a function is cut into before the first look at it
const PIECES: u32 = 8;

/// How often one of them is halved. After that the function jumps there
const HALVINGS: u32 = 40;

/// The step that shows which way a function goes, as a share of the whole way
const STEP: f64 = 1e-7;

/// Where a piece is compared with the function. Uneven, so that no wave hides between them
const LOOKS: [f64; 7] = [0.11, 0.23, 0.37, 0.5, 0.64, 0.79, 0.9];

/// A function of the share of the way, from 0 to 1
struct Course<F> {
    from: f64,
    whole: f64,
    place: F,
}

/// A stretch of it that waits for its curve
struct Stretch {
    low: f64,
    high: f64,
    halvings: u32,
}

impl<F: Fn(f64) -> V3> Course<F> {
    /// The place at a share of the way, if it is a number within reach
    fn at(&self, share: f64) -> Result<V3, ShapeError> {
        let p = (self.place)(self.from + self.whole * share);
        if p.is_in_reach() {
            Ok(p)
        } else {
            Err(OutOfReach.into())
        }
    }

    /// How the place changes there, for the whole way. The same for both pieces that meet there
    fn slope(&self, share: f64) -> Result<V3, ShapeError> {
        // at the ends all three looks lie on one side
        let first = (share - STEP).clamp(0.0, 1.0 - 2.0 * STEP);
        let a = self.at(first)?;
        let b = self.at(first + STEP)?;
        let c = self.at(first + 2.0 * STEP)?;
        let (low, high) = (b - a, c - b);
        let sum = if share < STEP {
            low * 3.0 - high
        } else if share > 1.0 - STEP {
            high * 3.0 - low
        } else {
            low + high
        };
        Ok(sum * (0.5 / STEP))
    }
}

impl Wire {
    /// Curve through the places that a function gives for the numbers from `from` to `to`, such as
    /// the turns of a spring whose radius and climb change
    ///
    /// It stays within a tenth of the tolerance of the function, so that a sweep along it keeps its
    /// own tolerance, but no closer than 0.00002 mm, below which two places count as the same. The
    /// function has to be smooth, but it may start slowly or rest on its way. At a corner the wire
    /// bends very tightly, so make a wire for each side and use [`Wire::joined`]
    ///
    /// Fails with `TooFine` where the function jumps or needs more pieces than a wire may have, with
    /// `Degenerate` if it never moves, and with `OutOfReach` where it gives no number or one that is
    /// too large
    pub fn along(
        from: f64,
        to: f64,
        tolerance: Tolerance,
        place: impl Fn(f64) -> V3,
    ) -> Result<Self, ShapeError> {
        let whole = to - from;
        if whole == 0.0 || !whole.is_finite() {
            return Err(Degenerate.into());
        }
        let course = Course { from, whole, place };
        let near = tolerance.chord / 10.0;
        // the next stretch is the last one
        let mut open: Vec<Stretch> = (0..PIECES)
            .rev()
            .map(|k| Stretch {
                low: f64::from(k) / f64::from(PIECES),
                high: f64::from(k + 1) / f64::from(PIECES),
                halvings: 0,
            })
            .collect();
        let mut curves: Vec<SpaceCurve> = Vec::new();
        let mut start = course.at(0.0)?;
        while let Some(Stretch {
            low,
            high,
            halvings,
        }) = open.pop()
        {
            let (a, b) = (course.at(low)?, course.at(high)?);
            let reach = (high - low) / 3.0;
            let leave = course.slope(low)? * reach;
            let arrive = course.slope(high)? * reach;
            let c = SpaceCurve::Bezier {
                from: a,
                a: a + leave,
                b: b - arrive,
                to: b,
            };
            let (mut off, mut way) = (0.0f64, (b - start).len());
            for k in LOOKS {
                let p = course.at(low + (high - low) * k)?;
                off = off.max((c.at(k) - p).len());
                way = way.max((p - start).len());
            }
            if off <= near {
                // a wire has no curve for a rest. The next one starts where the last one ends, a speck
                // away at most
                if way > SPECK {
                    curves.push(SpaceCurve::Bezier {
                        from: start,
                        a: start + leave,
                        b: b - arrive,
                        to: b,
                    });
                    start = b;
                }
                continue;
            }
            if halvings == HALVINGS || curves.len() + open.len() >= MOST_POINTS {
                return Err(TooFine.at(a));
            }
            let middle = 0.5 * (low + high);
            let halvings = halvings + 1;
            open.push(Stretch {
                low: middle,
                high,
                halvings,
            });
            open.push(Stretch {
                low,
                high: middle,
                halvings,
            });
        }
        // a rest at the end leaves the last curve short of it by as little
        let end = course.at(1.0)?;
        match curves.last_mut() {
            Some(SpaceCurve::Bezier { b, to, .. }) => {
                *b = *b + (end - *to);
                *to = end;
            }
            _ => return Err(Degenerate.at(end)),
        }
        Self::checked(curves)
    }
}
