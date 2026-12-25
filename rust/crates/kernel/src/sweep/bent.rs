//! Paths with a round at every corner, as a tube is bent

use super::error::{SweepError, in_hundredths};
use crate::curve::MEET;
use crate::plane::Direction;
use crate::tolerance::{REACH, SPECK};
use crate::vector::V3;
use crate::wire::{SpaceCurve, Wire};

impl Wire {
    /// A path through corner points, with an arc of `radius` at every corner, as a tube or a handle
    /// is bent
    ///
    /// A path that ends where it starts is rounded there too. Fails with `ShortPiece` where a leg
    /// has no room for the arcs at its ends. It names how long the leg would have to be
    pub fn bent(points: &[V3], radius: f64) -> Result<Self, SweepError> {
        let is_radius = radius > SPECK && radius <= REACH;
        if !is_radius || !points.iter().all(|p| p.is_in_reach()) {
            return Err(SweepError::BadSize);
        }
        let legs: Vec<V3> = points.windows(2).map(|w| w[1] - w[0]).collect();
        if legs.is_empty() || legs.iter().any(|l| l.len() <= MEET) {
            return Err(SweepError::BadPath);
        }
        let n = legs.len();
        let is_closed = n > 2 && (points[n] - points[0]).len() <= MEET;
        // how much of the legs before and after each point its arc takes
        let mut taken = vec![0.0; n + 1];
        let first = usize::from(!is_closed);
        let mut along = if is_closed { 0.0 } else { legs[0].len() };
        for i in first..n {
            let [a, b] = [legs[(i + n - 1) % n], legs[i]].map(V3::unit);
            let cos = a.dot(b);
            // a leg that turns right back has no arc
            if cos < -1.0 + 1e-9 {
                return Err(SweepError::TurnsBack {
                    along: in_hundredths(along),
                });
            }
            taken[i] = radius * a.cross(b).len() / (1.0 + cos);
            along += legs[i].len();
        }
        taken[n] = taken[0];
        let mut along = 0.0;
        // of the legs that are too short the one that needs most, as that is enough for the others
        let mut short: Option<(f64, SweepError)> = None;
        for (i, leg) in legs.iter().enumerate() {
            let (length, least) = (leg.len(), taken[i] + taken[i + 1]);
            if least > length + MEET && short.is_none_or(|(most, _)| least > most) {
                let e = SweepError::ShortPiece {
                    along: in_hundredths(along + length / 2.0),
                    length,
                    least,
                };
                short = Some((least, e));
            }
            along += length;
        }
        if let Some((_, e)) = short {
            return Err(e);
        }
        let mut curves = Vec::with_capacity(2 * n);
        for (i, leg) in legs.iter().enumerate() {
            let way = leg.unit();
            let from = points[i] + way * taken[i];
            let to = points[i + 1] - way * taken[i + 1];
            if (to - from).dot(way) > MEET {
                curves.push(SpaceCurve::Line { from, to });
            }
            let is_open_end = i + 1 == n && !is_closed;
            if is_open_end || taken[i + 1] <= MEET {
                continue;
            }
            let next = legs[(i + 1) % n].unit();
            let arc = Self::tangent_arc(
                to,
                Direction::new(way)?,
                points[i + 1] + next * taken[i + 1],
            )?;
            curves.extend_from_slice(arc.curves());
        }
        Ok(Self::chained(curves)?)
    }
}
