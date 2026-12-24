//! How much room a turned surface leaves for what stands on it or goes into it

use std::f64::consts::TAU;

use super::error::{DetailError, DetailErrorKind, Room};
use super::{LEAST_GAP, most_turn};
use crate::skin::turned::Turned;
use crate::skin::{LEAST_RADIUS, Span};
use crate::tolerance::{JOIN, Tolerance};
use crate::trig::acos;
use crate::vector::{V2, V3};

/// The least share of a curve radius that has to be left at a height over the surface
pub(super) const LEAST_BEND: f64 = 0.02;

/// The share of the way to the axis or the center that a hole may go
pub(super) const MOST_OF_RADIUS: f64 = 0.98;

/// The most that a drawing may stretch unless the caller allows more. A surface leans by 37 degrees
/// there
pub const MOST_STRETCH: f64 = 1.25;

/// The part of a turned surface below a detail
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Stretch {
    /// The least bend of the curve towards the material and the largest, in 1 / mm. The least is
    /// below zero in a hollow
    pub(super) bends: Span,
    /// The distances from the axis over all heights
    pub(super) radii: Span,
    /// The distances of the surface itself from the axis
    pub(super) surface: Span,
}

/// Which ends of a stretch lie at the tip of a dome, where everything gets narrower
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Tips {
    pub(super) low: bool,
    pub(super) high: bool,
}

impl Stretch {
    /// The longest way along the curve that stays within `chord` of it, up to a height over it
    pub(super) fn row_step(&self, height: f64, chord: f64, step: f64) -> f64 {
        let bend = self.bends.high.max(-self.bends.low);
        let is_bent = bend > 1e-9;
        if !is_bent {
            return f64::INFINITY;
        }
        (2.0 * acos((1.0 - chord / (1.0 / bend + height.abs())).max(-1.0))).min(step) / bend
    }
}

/// The longest chord of a circle within a distance of it, as an angle
pub(super) fn chord_turn(radius: f64, gap: f64, step: f64) -> f64 {
    (2.0 * acos((1.0 - gap / radius).max(-1.0))).min(step)
}

impl Turned {
    /// The stretch between two places on the curve at some heights
    ///
    /// Fails where the axis is closer than the detail is deep, or where the surface at a height
    /// would fold
    pub(super) fn stretch(&self, reach: Span, heights: Span) -> Result<Stretch, DetailError> {
        let spots = self.between(reach.low, reach.high);
        let mut out = Stretch {
            bends: Span::at(0.0),
            radii: Span {
                low: f64::INFINITY,
                high: 0.0,
            },
            surface: Span {
                low: f64::INFINITY,
                high: 0.0,
            },
        };
        let mut thin_at = reach.low;
        for (i, p) in spots.iter().enumerate() {
            out.surface = out.surface.with(p.at.x);
            for h in heights.ends() {
                let r = p.at.x + h * p.way.y;
                if r < out.radii.low {
                    thin_at = p.s;
                }
                out.radii = out.radii.with(r);
            }
            let Some(bend) = i.checked_sub(1).and_then(|k| spots[k].bend_to(*p)) else {
                continue;
            };
            out.bends = out.bends.with(bend);
            for h in heights.ends() {
                let stays_open = 1.0 + bend * h > LEAST_BEND;
                if !stays_open {
                    return Err(DetailErrorKind::TooDeep.at(self.place(0.0, p.s, 0.0)));
                }
            }
        }
        let has_room = out.radii.low > LEAST_RADIUS;
        if !has_room {
            return Err(DetailErrorKind::TooDeep.at(self.place(0.0, thin_at, 0.0)));
        }
        Ok(out)
    }

    /// How deep a detail between two places on the curve can go before its sides meet
    pub(super) fn room_below(&self, reach: Span) -> f64 {
        let spots = self.between(reach.low, reach.high);
        let mut room = f64::INFINITY;
        for (i, p) in spots.iter().enumerate() {
            if p.way.y > 0.0 {
                room = room.min(p.at.x / p.way.y);
            }
            let bend = i.checked_sub(1).and_then(|k| spots[k].bend_to(*p));
            if let Some(bend) = bend.filter(|&b| b > 0.0) {
                room = room.min(1.0 / bend);
            }
        }
        MOST_OF_RADIUS * room
    }

    /// Refuses a drawing where circles around the axis are much longer or shorter than the one
    /// through the place
    pub(crate) fn check_reach(&self, points: &[V2]) -> Result<(), DetailError> {
        let is_even = |r: f64| r <= MOST_STRETCH * self.radius && r * MOST_STRETCH >= self.radius;
        let too_steep = |place: V3, r: f64| {
            DetailErrorKind::TooSteep
                .at(place)
                .with_room(Room::Stretch {
                    found: (r / self.radius).max(self.radius / r),
                    most: MOST_STRETCH,
                })
        };
        for p in points {
            let r = self.radius_at(p.y, 0.0);
            if !is_even(r) {
                let place = self.place(p.x / self.radius, p.y, 0.0);
                return Err(too_steep(place, r));
            }
        }
        let reach = Span::of(points.iter().map(|p| p.y));
        for p in self.between(reach.low, reach.high) {
            if !is_even(p.at.x) {
                let place = self.place(points[0].x / self.radius, p.s, 0.0);
                return Err(too_steep(place, p.at.x));
            }
        }
        Ok(())
    }

    /// Refuses a drawing between two turns that meets itself around the axis or along the curve
    pub(super) fn check_ends(
        &self,
        left: V2,
        right: V2,
        along: Span,
        thinnest: f64,
    ) -> Result<(), DetailError> {
        let turn = (right.x - left.x) / self.radius;
        let leaves_gap = (TAU - turn) * thinnest > LEAST_GAP;
        if !leaves_gap {
            let end = if left.x + right.x > 0.0 { right } else { left };
            let place = self.place(end.x / self.radius, end.y, 0.0);
            let room = Room::Length {
                found: right.x - left.x,
                most: most_turn(thinnest) * self.radius,
            };
            return Err(DetailErrorKind::OverlapsItself.at(place).with_room(room));
        }
        if let Some(lap) = self.lap {
            let stays_open = lap - along.length() > LEAST_GAP;
            if !stays_open {
                let end = self.place(0.0, along.high, 0.0);
                let room = Room::Length {
                    found: along.length(),
                    most: lap - LEAST_GAP,
                };
                return Err(DetailErrorKind::OverlapsItself.at(end).with_room(room));
            }
        }
        Ok(())
    }

    /// Whether the face itself holds everything between two places. What goes on onto the next one
    /// has no single surface
    pub(super) fn holds(&self, reach: Span) -> bool {
        use crate::tolerance::LEVEL;
        reach.low >= self.own.low - LEVEL && reach.high <= self.own.high + LEVEL
    }
}

/// Half of the chord, for a surface that bends in both directions, where the chords of both add up
pub(super) fn half_chord(tolerance: Tolerance) -> f64 {
    tolerance.chord / 2.0
}

/// Whether two places on a curve are more than one
pub(super) fn is_apart(a: f64, b: f64) -> bool {
    b - a > JOIN
}
