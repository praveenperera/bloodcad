//! Circles and ellipses among the outlines of a loft
//!
//! They have no corners of their own, so they start where they go with the outline beside them

use std::f64::consts::TAU;

use super::shares::fraction;
use crate::affine::Affine;
use crate::curve::Curve;
use crate::path::Loop;
use crate::tolerance::SPECK;
use crate::trig::{atan2, sin_cos};
use crate::vector::{V2, v2};

/// A whole circle or ellipse: the points `center + u cos t + v sin t`, counterclockwise as `t` grows
#[derive(Clone, Copy)]
pub(super) struct Round {
    center: V2,
    u: V2,
    v: V2,
}

impl Round {
    /// The circle or ellipse that the loop goes around once, however many arcs it was drawn with
    pub(super) fn of(l: &Loop) -> Option<Self> {
        let Curve::Arc { center, u, v, .. } = *l.curves().first()? else {
            return None;
        };
        let size = u.dot(u) + v.dot(v);
        // the same for every pair of half axes of one ellipse
        let form = |u: V2, v: V2| {
            [
                u.x * u.x + v.x * v.x,
                u.x * u.y + v.x * v.y,
                u.y * u.y + v.y * v.y,
            ]
        };
        let first = form(u, v);
        let mut around = 0.0;
        for &c in l.curves() {
            let Curve::Arc {
                center: own,
                u: a,
                v: b,
                sweep,
                ..
            } = c
            else {
                return None;
            };
            let off = form(a, b)
                .iter()
                .zip(first)
                .fold(0f64, |most, (x, y)| most.max((x - y).abs()));
            // arcs through given points find the same circle only up to rounding
            if (own - center).len() > SPECK || off > SPECK * size.sqrt() {
                return None;
            }
            around += if a.cross(b) > 0.0 { sweep } else { -sweep };
        }
        (around.abs() - TAU).abs().le(&1e-6).then_some(Self {
            center,
            u,
            v: if u.cross(v) > 0.0 { v } else { v * -1.0 },
        })
    }

    fn at(self, t: f64) -> V2 {
        let (s, c) = sin_cos(t);
        self.center + self.u * c + self.v * s
    }

    /// The angle `t` of the point that lies in this direction from the center
    fn toward(self, way: V2) -> f64 {
        atan2(self.u.cross(way), way.cross(self.v))
    }

    /// How much must be added to the angles of this one for the points of `b` that go with them
    /// best, by the sum of the squared distances
    ///
    /// A circle drawn from elsewhere or an ellipse that has turned gives the shortest walls this way
    fn shift(self, place: Affine, b: Self, carry: Affine) -> f64 {
        let (u, v) = (place.along(self.u), place.along(self.v));
        let (s, t) = (carry.along(b.u), carry.along(b.v));
        atan2(u.dot(t) - v.dot(s), u.dot(s) + v.dot(t))
    }

    /// `next`, which goes around this circle or ellipse, cut into arcs that go with the edges of
    /// the loop beside it
    pub(super) fn beside(
        self,
        next: &Loop,
        carry: Affine,
        beside: &Loop,
        place: Affine,
    ) -> Option<Loop> {
        let corners = beside.curves().iter().map(|c| c.from_point());
        let n = beside.curves().len();
        let turns: Vec<f64> = if let Some(b) = Self::of(beside) {
            let shift = b.shift(place, self, carry);
            corners.map(|p| b.toward(p - b.center) + shift).collect()
        } else {
            let share = 1.0 / n as f64;
            let hub = corners.clone().fold(v2(0.0, 0.0), |sum, p| sum + p * share);
            let toward = |p: V2| {
                let w = place.along(v2(p.x - hub.x, p.y - hub.y));
                self.toward(v2(w.dot(carry.x), w.dot(carry.y)))
            };
            corners.map(toward).collect()
        };
        let ends: Vec<V2> = turns.iter().map(|&t| self.at(t)).collect();
        let way = if next.area() > 0.0 { 1.0 } else { -1.0 };
        let mut around = 0.0;
        let mut curves = Vec::with_capacity(n);
        for i in 0..n {
            let j = (i + 1) % n;
            // onward around the loop to the next corner
            let sweep = if n == 1 {
                way * TAU
            } else {
                way * TAU * fraction(way * (turns[j] - turns[i]) / TAU)
            };
            around += sweep;
            curves.push(Curve::Arc {
                from: ends[i],
                to: ends[j],
                center: self.center,
                u: self.u,
                v: self.v,
                start: turns[i],
                sweep,
            });
        }
        // corners that go back and forth around their middle fit nothing round
        ((around.abs() - TAU).abs() < 1e-9).then(|| Loop::of_curves(curves))
    }
}
