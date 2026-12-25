//! How close two gears come to each other while they turn, in a cut across their axes
//!
//! Flanks of involutes keep their play wherever they face each other. Only a corner between flank
//! and tip can come closer, where it passes a foot, or the tips of a ring with a few more teeth

use super::foot::{Foot, polar};
use super::ring_fit::{RingFit, WAY_POINTS};
use super::{GearGeometry, GearKind};
use crate::tolerance::SPECK;
use crate::trig::{acos, atan, atan2, cos, tan};
use crate::vector::{V2, v2};

/// A gear at the origin and one beside or around it. Gears side by side sit where their teeth fit
/// without play if nothing is taken off, and a ring may have any place
#[derive(Clone, Copy)]
pub(super) struct Room<'a> {
    pub(super) gear: &'a GearGeometry,
    pub(super) other: &'a GearGeometry,
    pub(super) distance: f64,
}

impl Room<'_> {
    /// The least way in mm between both gears over a whole turn, square to the teeth, or minus how
    /// deep a corner gets into the other gear
    pub(super) fn least(&self) -> f64 {
        let (gear, other, distance) = (self.gear, self.other, self.distance);
        let own = match other.kind {
            GearKind::Internal => self.corner_in_ring(),
            GearKind::External => Room {
                gear: other,
                other: gear,
                distance,
            }
            .corner_of_other(),
        };
        // tips and roots pass each other on the line between both axes
        let below = match other.kind {
            GearKind::Internal => {
                (other.tip - distance - gear.root).min(other.root - distance - gear.tip)
            }
            GearKind::External => {
                (distance - other.tip - gear.root).min(distance - other.root - gear.tip)
            }
        };
        own.min(self.corner_of_other()).min(below).min(self.play())
    }

    /// How far apart flanks keep, square to them
    pub(super) fn play(&self) -> f64 {
        match self.other.kind {
            GearKind::Internal => RingFit {
                gear: *self.gear,
                ring: self.other,
                distance: self.distance,
            }
            .flank_gap(),
            GearKind::External => {
                let taken = self.gear.spec.flank_thinning + self.other.spec.flank_thinning;
                self.gear
                    .square_gap(taken * cos(self.gear.angle), self.gear.base)
            }
        }
    }

    /// How close the corners of the other gear come to this one
    fn corner_of_other(&self) -> f64 {
        let (g, other, d) = (self.gear, self.other, self.distance);
        let is_ring = other.kind == GearKind::Internal;
        // a corner lies at this angle from the middle of the space that the tooth of the gear is in
        let corner = if is_ring {
            other.half_angle(other.flank_start)
        } else {
            other.tooth_pitch() / 2.0 - other.half_angle(other.flank_end)
        };
        // corners that are farther out than this are farther away than the flanks
        let far = g.tip + self.play().max(0.0);
        let reach = (other.tip * other.tip + d * d - far * far) / (2.0 * other.tip * d);
        if reach >= 1.0 {
            return f64::INFINITY;
        }
        let ratio = other.spec.count() / g.spec.count();
        let foot = g.foot_line();
        on_way(acos(reach.max(-1.0)), |at| {
            let p = polar(other.tip, at);
            let p = if is_ring {
                p - v2(d, 0.0)
            } else {
                v2(d - p.x, p.y)
            };
            // seen from the gear, which has turned by the ratio
            g.beside_gap(&foot, p.len(), atan2(p.y, p.x) - (at - corner) * ratio)
        })
    }

    /// How close the corners of the gear come to the ring around it
    fn corner_in_ring(&self) -> f64 {
        let (g, ring, d) = (self.gear, self.other, self.distance);
        let near = ring.tip - self.play().max(0.0);
        let reach = (near * near - d * d - g.tip * g.tip) / (2.0 * d * g.tip);
        if reach >= 1.0 {
            return f64::INFINITY;
        }
        let (corner, ratio) = (
            g.half_angle(g.flank_end),
            g.spec.count() / ring.spec.count(),
        );
        on_way(acos(reach.max(-1.0)), |at| {
            let p = polar(g.tip, at) + v2(d, 0.0);
            ring.space_gap(polar(p.len(), atan2(p.y, p.x) - (at - corner) * ratio))
        })
    }
}

/// The least of `gap` between minus and plus `most`
fn on_way(most: f64, gap: impl Fn(f64) -> f64) -> f64 {
    (0..=WAY_POINTS)
        .map(|i| gap(most * (2.0 * i as f64 / WAY_POINTS as f64 - 1.0)))
        .fold(f64::INFINITY, f64::min)
}

impl GearGeometry {
    /// The end of the side of the tooth on x, or of the space on x for a ring
    fn tip_corner(&self) -> V2 {
        let roll = match self.kind {
            GearKind::External => self.flank_end,
            GearKind::Internal => self.flank_start,
        };
        polar(self.tip, self.half_angle(roll))
    }

    /// How far a place lies from the side of the tooth on x, or minus how deep it is inside of the
    /// tooth, also right below its tip
    fn beside_gap(&self, foot: &[V2], radius: f64, angle: f64) -> f64 {
        let far = radius / self.base;
        if far > 1.0 {
            let string = (far * far - 1.0).sqrt();
            let turned = angle + string - atan(string) - self.half_angle(0.0);
            // the flank ends below the place that is nearest to this one
            if string - turned.max(0.0) > tan(self.flank_end) {
                let (p, corner) = (polar(radius, angle), self.tip_corner());
                return if angle < atan2(corner.y, corner.x) {
                    radius - self.tip
                } else {
                    self.way_gap(p, p - corner)
                };
            }
            if turned < 0.0 && string >= tan(self.flank_start) {
                return self.square_gap(self.base * turned, self.base);
            }
        }
        // below the space between two teeth, the way out leads up
        let core = foot[0].len();
        if radius < core && angle > atan2(foot[0].y, foot[0].x) {
            return radius - core;
        }
        self.side_gap(foot, radius, angle)
    }

    /// How far a place in the tooth space of a ring on x lies from its side above x, or minus how
    /// deep it is in the ring
    fn space_gap(&self, p: V2) -> f64 {
        let (radius, around) = (p.len(), atan2(p.y, p.x));
        // below its base circle, a ring tooth goes straight to the center
        let far = radius / self.base;
        let string = (far * far - 1.0).max(0.0).sqrt();
        let turned = self.half_angle(0.0) - string + atan(string) - around;
        if radius < self.tip || string + turned.max(0.0) < tan(self.flank_start) {
            let corner = self.tip_corner();
            return if around > atan2(corner.y, corner.x) {
                self.tip - radius
            } else {
                self.way_gap(p, p - corner)
            };
        }
        // a place may lie beside the flank and still be nearer to the round corner behind its end
        if string + turned.max(0.0) <= tan(self.flank_end) {
            return self.square_gap(self.base * turned, self.base);
        }
        match self.foot {
            Foot::Rounded {
                radius: round,
                angle,
            } => {
                let middle = polar(self.root - round, angle);
                let flank = polar(self.flank_radius(), self.half_angle(self.flank_end));
                let (way, last) = (p - middle, polar(self.root, angle));
                // a corner without a rounding has no arc, and the errors of these places no direction
                let is_beside_arc = round > SPECK
                    && (last - middle).cross(way) >= 0.0
                    && way.cross(flank - middle) >= 0.0;
                let corner = if is_beside_arc {
                    round - way.len()
                } else {
                    self.way_gap(p, p - flank)
                };
                if around > angle {
                    corner
                } else {
                    corner.min(self.root - radius)
                }
            }
            _ => self.root - radius,
        }
    }
}
