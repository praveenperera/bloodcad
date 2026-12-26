//! A path that carries a profile along

use super::PathEnds;
use super::node::nearest_on;
use crate::bounds::Bounds;
use crate::field::error::{FieldError, FieldErrorKind::BadSpine};
use crate::tolerance::{JOIN, MOST_POINTS};
use crate::trig::{atan2, sin_cos};
use crate::vector::{V3, v3};

/// A path of straight parts, each with a frame that turns no more than the path itself
#[derive(Debug)]
pub(super) struct SweepPath {
    points: Vec<V3>,
    legs: Vec<Leg>,
    ends: PathEnds,
    /// Angle in radians that the profile turns on the way around a closed path, so that its ends
    /// meet
    twist: f64,
}

/// One straight part of a path
#[derive(Clone, Copy, Debug)]
struct Leg {
    /// The way it goes
    lead: V3,
    /// The direction of sketch x, at a right angle to it
    across: V3,
    /// The length of the path up to where it starts and ends
    start: f64,
    end: f64,
}

/// Some direction at a right angle to `d`
fn square_to(d: V3) -> V3 {
    let (x, y, z) = (d.x.abs(), d.y.abs(), d.z.abs());
    let far = if x <= y && x <= z {
        v3(1.0, 0.0, 0.0)
    } else if y <= z {
        v3(0.0, 1.0, 0.0)
    } else {
        v3(0.0, 0.0, 1.0)
    };
    d.cross(far).unit()
}

/// Carries a direction at a right angle to `from` along the shortest turn from there to `to`
fn turned_with(v: V3, from: V3, to: V3) -> V3 {
    let both = 1.0 + from.dot(to);
    // a path that turns straight back has no shortest turn, and the direction is at a right angle
    // already
    let next = if both > 1e-12 {
        v - (from + to) * (v.dot(to) / both)
    } else {
        v
    };
    (next - to * next.dot(to)).unit()
}

impl SweepPath {
    pub(super) fn new(path: &[V3], ends: PathEnds) -> Result<Self, FieldError> {
        let mut points: Vec<V3> = Vec::with_capacity(path.len());
        for &p in path {
            if !p.is_in_reach() {
                return Err(BadSpine.into());
            }
            // two equal points in a row have no direction between them
            if points.last().is_none_or(|&last| (p - last).len() > JOIN) {
                points.push(p);
            }
        }
        let is_closed = ends == PathEnds::Closed;
        if let [first, .., last] = points[..]
            && is_closed
            && (first - last).len() <= JOIN
        {
            points.pop();
        }
        let n = points.len();
        let least = if is_closed { 3 } else { 2 };
        if !(least..=MOST_POINTS).contains(&n) {
            return Err(BadSpine.into());
        }
        let steps = if is_closed { n } else { n - 1 };
        let mut legs: Vec<Leg> = Vec::with_capacity(steps);
        for i in 0..steps {
            let d = points[(i + 1) % n] - points[i];
            let lead = d.unit();
            let (across, start) = match legs.last() {
                None => (square_to(lead), 0.0),
                Some(before) => (turned_with(before.across, before.lead, lead), before.end),
            };
            legs.push(Leg {
                lead,
                across,
                start,
                end: start + d.len(),
            });
        }
        let (first, last) = (legs[0], legs[steps - 1]);
        let twist = if is_closed {
            // what one round leaves over is spread over the whole path
            let home = turned_with(last.across, last.lead, first.lead);
            atan2(
                home.cross(first.across).dot(first.lead),
                home.dot(first.across),
            )
        } else {
            0.0
        };
        Ok(Self {
            points,
            legs,
            ends,
            twist,
        })
    }

    /// The length of all parts together
    fn length(&self) -> f64 {
        self.legs[self.legs.len() - 1].end
    }

    /// The box around the points of the path
    pub(super) fn bounds(&self) -> Bounds {
        Bounds::of(&self.points)
    }

    /// The nearest place on the path, by the leg that it is on and how far along that one
    fn nearest(&self, p: V3) -> (usize, f64, V3) {
        let mut best = f64::INFINITY;
        let mut found = (0, 0.0, self.points[0]);
        for i in 0..self.legs.len() {
            let next = self.points[(i + 1) % self.points.len()];
            let (foot, share) = nearest_on(p, self.points[i], next);
            let d = p - foot;
            if d.dot(d) < best {
                best = d.dot(d);
                found = (i, share, foot);
            }
        }
        found
    }

    /// The place in the plane of the profile, and the distance past the nearer end, below zero
    /// before it
    pub(super) fn local(&self, p: V3) -> (V3, f64) {
        let steps = self.legs.len();
        let is_closed = self.ends == PathEnds::Closed;
        let (found, share, foot) = self.nearest(p);
        let w = p - foot;
        let leg = self.legs[found];
        // which corner is nearest, as the part before it and the part after it
        let bend = if share == 1.0 && (is_closed || found + 1 < steps) {
            Some((leg, self.legs[(found + 1) % steps]))
        } else if share == 0.0 && (is_closed || found > 0) {
            Some((self.legs[(found + steps - 1) % steps], leg))
        } else {
            None
        };
        let (mut ahead, mut across) = (leg.lead, leg.across);
        if let Some((last, next)) = bend {
            // the frame turns with the path until its plane holds the place
            let mix = last.lead * -w.dot(next.lead) + next.lead * w.dot(last.lead);
            across = last.across;
            ahead = last.lead;
            if mix.len() > 1e-9 * w.len() && w.dot(next.lead) <= 0.0 && w.dot(last.lead) >= 0.0 {
                ahead = mix.unit();
                across = turned_with(across, last.lead, ahead);
            }
        }
        let mut at = v3(w.dot(across), w.dot(ahead.cross(across)), 0.0);
        if bend.is_some() {
            // rounding, or a path that turns straight back, may leave the place outside of the
            // plane
            let size = at.len();
            at = if size > 1e-9 * w.len() {
                at * (w.len() / size)
            } else {
                v3(w.len(), 0.0, 0.0)
            };
        }
        let here = leg.start + share * (leg.end - leg.start);
        if self.twist != 0.0 {
            let (sine, cosine) = sin_cos(self.twist * here / self.length());
            at = v3(
                at.x * cosine + at.y * sine,
                at.y * cosine - at.x * sine,
                0.0,
            );
        }
        let end = if is_closed {
            f64::NEG_INFINITY
        } else if found == 0 && share == 0.0 {
            -w.dot(ahead)
        } else if found == steps - 1 && share == 1.0 {
            w.dot(ahead)
        } else {
            (-here).max(here - self.length())
        };
        (at, end)
    }
}
