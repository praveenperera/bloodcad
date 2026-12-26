//! Any curve as lines and arcs of circles

use super::meet::Bow;
use super::{Curve, CurveKind};
use crate::budget::{CURVES, step};
use crate::error::{ShapeError, ShapeErrorKind::TooFine};
use crate::path::circle_arc;
use crate::tolerance::MOST_POINTS;
use crate::vector::V2;

impl Curve {
    /// Lines and circular arcs that follow the curve within `fit`, each leaving in the direction of
    /// the last
    pub(crate) fn as_arcs(self, fit: f64) -> Result<Vec<Self>, ShapeError> {
        if matches!(self.kind(), CurveKind::Line | CurveKind::Circle) {
            return Ok(vec![self]);
        }
        let mut out: Vec<Self> = Vec::new();
        let mut stack = self.bows(0.0, 1.0);
        stack.sort_by(|a, b| super::by_place(&b.t0, &a.t0));
        while let Some(b) = stack.pop() {
            step(CURVES)?;
            let pair = two_arcs(b);
            let far = (1..12).fold(0.0, |far: f64, k| {
                let p = self.at(b.t0 + (b.t1 - b.t0) * f64::from(k) / 12.0);
                let gaps = pair.iter().map(|a| a.nearest(p).distance);
                far.max(gaps.fold(f64::INFINITY, f64::min))
            });
            if far > fit * 0.8 && b.t1 - b.t0 > 1e-9 {
                let [first, second] = b.halves(self);
                stack.extend([second, first]);
            } else {
                out.extend(pair);
            }
            if out.len() > MOST_POINTS {
                return Err(TooFine.into());
            }
        }
        // the pieces lie on the curve itself, and its stored ends may be up to `MEET` away
        if let Some(first) = out.first_mut() {
            *first = first.pinned(self.from_point(), first.to_point());
        }
        match out.last_mut() {
            Some(last) => *last = last.pinned(last.from_point(), self.to_point()),
            None => out.push(Self::Line {
                from: self.from_point(),
                to: self.to_point(),
            }),
        }
        Ok(out)
    }
}

/// Two arcs that run into each other, with the ends and end directions of the piece. Nothing for a
/// piece without length
fn two_arcs(b: Bow) -> Vec<Curve> {
    let v = b.p1 - b.p0;
    if v.len() <= 1e-9 {
        return Vec::new();
    }
    let t = b.h0 + b.h1;
    let k = 2.0 * (1.0 - b.h0.dot(b.h1));
    let vt = v.dot(t);
    // the tangents to the joint are equally long on both sides. This form also works when k is zero
    let d = v.dot(v) / (vt + (vt * vt + k * v.dot(v)).sqrt());
    let middle = (b.p0 + b.p1 + (b.h0 - b.h1) * d) * 0.5;
    let first = tangent_arc(b.p0, b.h0, middle);
    // the second arc is found backwards from the end
    let second = tangent_arc(b.p1, b.h1 * -1.0, middle).reversed();
    vec![first, second]
}

/// The arc from a point in a direction to another point, or a line if that lies straight ahead or
/// the center would be out of reach
fn tangent_arc(from: V2, heading: V2, to: V2) -> Curve {
    let chord = to - from;
    let side = 2.0 * heading.left().dot(chord);
    if side.abs() <= 1e-9 * chord.len() {
        return Curve::Line { from, to };
    }
    let center = from + heading.left() * (chord.dot(chord) / side);
    // the line can be too far from the curve, and then the caller takes shorter pieces of it
    circle_arc(from, to, center, side < 0.0)
        .if_in_reach()
        .unwrap_or(Curve::Line { from, to })
}
