//! The exact curves of edges, and places along them

use std::f64::consts::PI;

use super::edge_spline::EdgeSpline;
use super::error::{TrimmedError, TrimmedErrorKind::BadEdge};
use super::{CornerNumber, TrimmedEdge};
use crate::affine::Affine;
use crate::error::ShapeError;
use crate::error::ShapeErrorKind::{Mismatch, TooFine};
use crate::ids::Table;
use crate::nearest::closest_on_segment;
use crate::tolerance::{LEVEL, MOST_POINTS, SPECK, Tolerance};
use crate::trig::{atan2, cos, cosh, hypot, ln, sin, sinh};
use crate::vector::V3;

/// The exact curve of an edge
///
/// `x` and `y` of the round ones are vectors from the middle or the tip, at a right angle to each
/// other
#[derive(Clone, Debug, PartialEq)]
#[expect(missing_docs, reason = "the variants explain their fields")]
pub enum EdgeCurve {
    /// Straight from corner to corner
    Line,
    /// A circle or an ellipse: `center + x cos t + y sin t`, so it runs from `x` to `y`
    Ellipse { center: V3, x: V3, y: V3 },
    /// `center + x cosh t + y sinh t`
    Hyperbola { center: V3, x: V3, y: V3 },
    /// `tip + x t² + y t`
    Parabola { tip: V3, x: V3, y: V3 },
    /// Any other shape
    Spline(EdgeSpline),
}

/// How far along `way` a place is, in lengths of `way`
fn share_of(p: V3, way: V3) -> f64 {
    p.dot(way) / way.dot(way)
}

/// The number whose hyperbolic sine is `x`
fn area_sine(x: f64) -> f64 {
    if x < 0.0 {
        -area_sine(-x)
    } else {
        ln(x + hypot(x, 1.0))
    }
}

impl EdgeCurve {
    /// The same curve transformed by `m`, or `None` if a shear breaks conic axis orthogonality
    pub(crate) fn moved_if_exact(&self, m: Affine) -> Result<Option<Self>, ShapeError> {
        let orthogonal = |u: V3, v: V3| {
            let (ul, vl) = (u.len(), v.len());
            ul > SPECK && vl > SPECK && u.dot(v).abs() <= 1e-9 * ul * vl
        };
        Ok(match self {
            Self::Line => Some(Self::Line),
            &Self::Ellipse { center, x, y } => {
                let (nx, ny) = (m.vector(x), m.vector(y));
                orthogonal(nx, ny).then(|| Self::Ellipse {
                    center: m.point(center),
                    x: nx,
                    y: ny,
                })
            }
            &Self::Hyperbola { center, x, y } => {
                let (nx, ny) = (m.vector(x), m.vector(y));
                orthogonal(nx, ny).then(|| Self::Hyperbola {
                    center: m.point(center),
                    x: nx,
                    y: ny,
                })
            }
            &Self::Parabola { tip, x, y } => {
                let (nx, ny) = (m.vector(x), m.vector(y));
                orthogonal(nx, ny).then(|| Self::Parabola {
                    tip: m.point(tip),
                    x: nx,
                    y: ny,
                })
            }
            Self::Spline(s) => Some(Self::Spline(s.moved(m)?)),
        })
    }

    /// The place that belongs to a number. None on a line, which only its corners tell
    fn at(&self, t: f64) -> Option<V3> {
        Some(match self {
            Self::Line => return None,
            &Self::Ellipse { center, x, y } => center + x * cos(t) + y * sin(t),
            &Self::Hyperbola { center, x, y } => center + x * cosh(t) + y * sinh(t),
            &Self::Parabola { tip, x, y } => tip + x * (t * t) + y * t,
            Self::Spline(s) => s.at(t),
        })
    }

    /// The number of a place that is nearly on the curve
    fn number_of(&self, p: V3) -> Option<f64> {
        Some(match self {
            Self::Line => return None,
            &Self::Ellipse { center, x, y } => {
                atan2(share_of(p - center, y), share_of(p - center, x))
            }
            &Self::Hyperbola { center, y, .. } => area_sine(share_of(p - center, y)),
            &Self::Parabola { tip, y, .. } => share_of(p - tip, y),
            Self::Spline(s) => s.nearest(&s.stops(), p).0,
        })
    }
}

/// The places at the ends of ever shorter steps between the first and the last stop, without those
/// two. Every step is halved until straight lines follow the curve, but not once there are more
/// than `most` places
pub(super) fn halved(
    at: impl Fn(f64) -> V3,
    stops: &[f64],
    tolerance: Tolerance,
    most: usize,
) -> Vec<V3> {
    let mut out = Vec::new();
    // steps still to do, the next one last
    let mut left: Vec<(f64, f64, u32)> = stops.windows(2).rev().map(|s| (s[0], s[1], 0)).collect();
    // half of a round step turns by half of its angle
    let least = cos(tolerance.step / 2.0);
    while let Some((a, b, depth)) = left.pop() {
        let middle = (a + b) / 2.0;
        let (p, m, q) = (at(a), at(middle), at(b));
        let (u, v) = (m - p, q - m);
        let is_bent = m.distance_to(closest_on_segment(m, p, q)) > tolerance.chord
            || u.dot(v) < least * u.len() * v.len();
        if is_bent && depth < 16 && p.distance_to(q) > SPECK && out.len() <= most {
            left.push((middle, b, depth + 1));
            left.push((a, middle, depth + 1));
        } else {
            out.push(q);
        }
    }
    out.pop();
    out
}

/// The places that a row of straight lines needs
fn slim(from: V3, places: &[V3], to: V3) -> Vec<V3> {
    let mut out = Vec::new();
    let mut last = from;
    let next = places.iter().skip(1).copied().chain([to]);
    for (&p, next) in places.iter().zip(next) {
        let is_end = p.distance_to(last) <= SPECK || p.distance_to(to) <= SPECK;
        if is_end || p.distance_to(closest_on_segment(p, last, next)) <= 1e-9 {
            continue;
        }
        out.push(p);
        last = p;
    }
    out
}

/// Five numbers from one to another
fn quarters(a: f64, b: f64) -> [f64; 5] {
    [0.0, 1.0, 2.0, 3.0, 4.0].map(|i| a + (b - a) * i / 4.0)
}

impl TrimmedEdge {
    /// Whether an edge between two corners at one place goes nowhere, and not all the way around
    pub(super) fn is_short(&self, corners: &Table<CornerNumber, V3>) -> bool {
        // a curve that leads elsewhere is told later
        self.between(corners, Tolerance::STANDARD)
            .is_ok_and(|places| {
                places
                    .iter()
                    .all(|p| p.distance_to(corners[self.from]) <= 2.0 * LEVEL)
            })
    }

    /// Places on an edge from its first corner to its second, as many as `tolerance` asks for
    ///
    /// Fails with `Shape(Mismatch)` when `corners` does not have both, with `BadEdge` when the curve
    /// does not lead from one to the other, and with `Shape(TooFine)` when it takes too many
    pub fn places(
        &self,
        corners: &Table<CornerNumber, V3>,
        tolerance: Tolerance,
    ) -> Result<Vec<V3>, TrimmedError> {
        let (Some(&from), Some(&to)) = (corners.get(self.from), corners.get(self.to)) else {
            return Err(Mismatch.into());
        };
        let mut out = vec![from];
        out.extend(self.between(corners, tolerance)?);
        out.push(to);
        Ok(out)
    }

    /// Places along an edge between its two corners, as close as the tolerance asks for
    pub(super) fn between(
        &self,
        corners: &Table<CornerNumber, V3>,
        t: Tolerance,
    ) -> Result<Vec<V3>, TrimmedError> {
        let (mut from, mut to) = (corners[self.from], corners[self.to]);
        if self.reversed {
            std::mem::swap(&mut from, &mut to);
        }
        let mut out = match &self.curve {
            EdgeCurve::Line => Vec::new(),
            EdgeCurve::Ellipse { x, y, .. } => self.around(from, to, t, x.len().max(y.len()))?,
            EdgeCurve::Hyperbola { .. } | EdgeCurve::Parabola { .. } => {
                let ends = self.curve.number_of(from).zip(self.curve.number_of(to));
                let (a, b) = ends
                    .filter(|(a, b)| b > a)
                    .ok_or_else(|| BadEdge.at(corners[self.from]))?;
                self.along(&quarters(a, b), t)
            }
            EdgeCurve::Spline(s) => {
                let bad = BadEdge.at(corners[self.from]);
                self.over(s, from, to, t).ok_or(bad)?
            }
        };
        if out.len() > MOST_POINTS {
            return Err(TooFine.into());
        }
        if self.reversed {
            out.reverse();
        }
        Ok(out)
    }

    /// Places along an ellipse whose longer half axis is `long`
    fn around(&self, from: V3, to: V3, t: Tolerance, long: f64) -> Result<Vec<V3>, TrimmedError> {
        let number = |p| self.curve.number_of(p).unwrap_or(0.0);
        let start = number(from);
        let mut sweep = number(to) - start;
        let turn = 2.0 * PI;
        if sweep <= 0.0 {
            sweep += turn;
        }
        // rounding can turn the way back to the start into nearly nothing
        if self.from == self.to || (sweep < 1e-3 && from.distance_to(to) < 1e-6) {
            sweep = turn;
        }
        let mut count = t.facets(long, sweep);
        // two sides of an outline between the same corners must not lie on each other
        if count < 2 && sweep > 1e-3 {
            count = 2;
        }
        if count > MOST_POINTS {
            return Err(TooFine.into());
        }
        Ok((1..count)
            .filter_map(|i| self.curve.at(start + sweep * i as f64 / count as f64))
            .collect())
    }

    /// Places along a spline, or none when it does not lead from one place to the other
    fn over(&self, s: &EdgeSpline, from: V3, to: V3, t: Tolerance) -> Option<Vec<V3>> {
        let stops = s.stops();
        let (first, last) = (stops[0], stops[stops.len() - 1]);
        // most edges use all of their curve
        let end = |end: f64, p: V3| {
            let (number, off) = s.nearest(&stops, p);
            if s.at(end).distance_to(p) <= off + 1e-6 {
                end
            } else {
                number
            }
        };
        let (a, b) = (end(first, from), end(last, to));
        if b > a {
            let mut own = vec![a];
            own.extend(stops.iter().filter(|&&s| s > a && s < b));
            own.push(b);
            return Some(self.along(&own, t));
        }
        // around a closed curve and over the place where it starts
        if s.at(first).distance_to(s.at(last)) > 1e-4 {
            return None;
        }
        let mut one = vec![a];
        one.extend(stops.iter().filter(|&&s| s > a));
        let mut two: Vec<f64> = stops.iter().copied().filter(|&s| s < b).collect();
        two.push(b);
        let mut row = self.along(&one, t);
        row.push(s.at(first));
        row.extend(self.along(&two, t));
        Some(row)
    }

    /// The places between the first and the last stop that straight lines need to follow the curve
    fn along(&self, stops: &[f64], tolerance: Tolerance) -> Vec<V3> {
        let at = |t: f64| self.curve.at(t).unwrap_or_default();
        let places = halved(at, stops, tolerance, MOST_POINTS);
        // straight pieces need no places between them
        slim(at(stops[0]), &places, at(stops[stops.len() - 1]))
    }

    /// A place on the curve close to one that is nearly on it
    pub(super) fn beside(&self, p: V3) -> V3 {
        self.curve
            .number_of(p)
            .and_then(|t| self.curve.at(t))
            .unwrap_or(p)
    }
}
