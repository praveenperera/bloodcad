//! How far a gear and the ring around it stay apart, in a cut across their axes

use super::foot::{Foot, polar};
use super::{GearGeometry, GearSpec};
use crate::region::segment_way;
use crate::tolerance::JOIN;
use crate::trig::{acos, atan, atan2, cos, hypot, sin, tan};
use crate::vector::{V2, v2};

/// The gear sits at the origin with a tooth on x, and the axis of the ring lies `distance` behind it
#[derive(Clone, Copy)]
pub(super) struct RingFit<'a> {
    pub(super) gear: GearGeometry,
    pub(super) ring: &'a GearGeometry,
    pub(super) distance: f64,
}

/// Points on a foot, and on the way of a tip past it. Both errors stay below `SLIP`
const FOOT_POINTS: usize = 128;
pub(super) const WAY_POINTS: usize = 512;

/// The part of a module that a tip may come closer to a foot than to a flank, for the points above
pub(super) const SLIP: f64 = 1e-4;

/// The most thousandths of a module that a foot gives way. No rack reaches that deep
const MOST_RELIEF: usize = 1500;
const STRIDE: usize = 50;

/// Thousandths in modules
pub(super) fn thousandths(k: usize) -> f64 {
    k as f64 / 1000.0
}

impl RingFit<'_> {
    /// How far apart the line of contact leaves the two base circles
    pub(super) fn across(&self) -> f64 {
        let apart = self.ring.base - self.gear.base;
        (self.distance * self.distance - apart * apart)
            .max(0.0)
            .sqrt()
    }

    /// Half the room between the flanks on both sides of a tooth, square to them
    pub(super) fn flank_gap(&self) -> f64 {
        let (g, r) = (&self.gear, self.ring);
        // both flanks unwind along the line that touches the base circles
        let lean = acos(((r.base - g.base) / self.distance).min(1.0));
        let across = r.base * (r.half_angle(0.0) + lean)
            - g.base * (g.half_angle(0.0) + lean)
            - self.distance * sin(lean);
        g.square_gap(across, g.base)
    }

    /// Whether the corners of the ring teeth pass the feet of the gear with as much room as the
    /// flanks have, or as the tips have above the root circle if that is less
    pub(super) fn clears(&self) -> bool {
        let (g, r) = (&self.gear, self.ring);
        let slip = SLIP * g.spec.module;
        let above_core = r.tip - self.distance - g.root;
        // no foot helps tips that reach into the core
        if above_core < -slip {
            return false;
        }
        let wanted = self.flank_gap().min(above_core) - slip;
        let foot = g.foot_line();
        // a corner lies at this angle from the middle of the space, and meets the gear while it is
        // inside its tip circle
        let corner = r.half_angle(r.flank_start);
        let reach = ((r.tip * r.tip + self.distance * self.distance - g.tip * g.tip)
            / (2.0 * r.tip * self.distance))
            .max(-1.0);
        if reach >= 1.0 {
            return true;
        }
        let most = acos(reach);
        let ratio = r.spec.count() / g.spec.count();
        (0..=WAY_POINTS).all(|i| {
            let at = most * (2.0 * i as f64 / WAY_POINTS as f64 - 1.0);
            let p = polar(r.tip, at) - v2(self.distance, 0.0);
            // the gear has turned further than the ring, and seen from it the corner has turned
            // back
            let angle = atan2(p.y, p.x) - (at - corner) * ratio;
            let is_near = g.side_gap(&foot, p.len(), angle) < wanted;
            !is_near
        })
    }

    /// How many modules shorter the teeth of the ring must be, or 0 if they pass the feet as they
    /// are
    ///
    /// Teeth that end where the involute of the gear starts still touch all of it. The foot below
    /// is not as steep as the flank, which costs a wide gap about 2% there
    pub(super) fn tip_cut(&self) -> f64 {
        let needed = hypot(
            self.ring.base,
            self.across() + self.gear.base * tan(self.gear.flank_start),
        );
        let missing = needed - self.ring.tip;
        // a ring that got this cut already may miss it by a rounding
        if missing <= JOIN || self.clears() {
            0.0
        } else {
            missing / self.gear.spec.module
        }
    }

    /// The least `foot_relief` that the gear needs beside its own, if there is one that makes
    /// enough room
    pub(super) fn foot_relief(&self) -> Option<f64> {
        if self.clears() {
            return Some(0.0);
        }
        let mut k = STRIDE;
        while k < MOST_RELIEF && self.clears_with(k) == Some(false) {
            k += STRIDE;
        }
        // deeper feet always leave more room, up to where the teeth fall off, which may be just
        // past the first that clears
        (k - STRIDE + 1..=k)
            .find(|&less| self.clears_with(less) == Some(true))
            .map(thousandths)
    }

    /// Whether a gear with a relief of this many steps clears the ring, or none if there is no such
    /// gear
    fn clears_with(&self, relief: usize) -> Option<bool> {
        let spec = self.gear.spec;
        let hollowed = GearSpec {
            foot_relief: spec.foot_relief + thousandths(relief),
            ..spec
        };
        let gear = GearGeometry::new(hollowed, self.gear.kind).ok()?;
        Some(Self { gear, ..*self }.clears())
    }
}

impl GearGeometry {
    /// How long a short way across the axis from the side of a tooth is if it runs square to the
    /// winding tooth instead
    ///
    /// `arm` is how far the line of that way passes from the axis. The farther it does, the more
    /// the winding shortens it
    pub(super) fn square_gap(&self, gap: f64, arm: f64) -> f64 {
        gap / hypot(1.0, arm * tan(self.helix) / self.pitch)
    }

    /// The same for a way that ends at `p`
    pub(super) fn way_gap(&self, p: V2, way: V2) -> f64 {
        let long = way.len();
        if long == 0.0 {
            0.0
        } else {
            self.square_gap(long, p.cross(way).abs() / long)
        }
    }

    /// Points on the foot of the tooth on x from the inside out, where its flank begins
    pub(super) fn foot_line(&self) -> Vec<V2> {
        match self.foot {
            Foot::Cut(c) => (0..=FOOT_POINTS)
                .map(|k| {
                    let around = c.first + (c.last - c.first) * k as f64 / FOOT_POINTS as f64;
                    let p = c.seen(c.mark(around).at);
                    polar(p.radius, p.angle)
                })
                .collect(),
            Foot::Rounded { .. } | Foot::Bare => vec![polar(
                self.base / cos(self.flank_start),
                self.half_angle(self.flank_start),
            )],
        }
    }

    /// How far a place lies from the side of the tooth on x, or minus how deep it is inside.
    /// Infinite beyond the tip
    ///
    /// It measures square to the tooth, along which the place winds too
    pub(super) fn side_gap(&self, foot: &[V2], radius: f64, angle: f64) -> f64 {
        let (start, end) = (tan(self.flank_start), tan(self.flank_end));
        if radius >= self.base {
            // the shortest way to an involute runs along the string that unwinds from the base
            // circle
            let string = (radius * radius / (self.base * self.base) - 1.0)
                .max(0.0)
                .sqrt();
            let turned = angle + string - atan(string) - self.half_angle(0.0);
            if string - turned > end {
                return f64::INFINITY;
            }
            if string - turned >= start {
                return self.square_gap(self.base * turned, self.base);
            }
        }
        let p = polar(radius, angle);
        let mut nearest = self.way_gap(p, p - foot[0]);
        // on the root circle only the angle tells, as rounding puts a tip that just reaches it on
        // either side
        let core = foot[0].len();
        let slip = SLIP * self.spec.module;
        let mut is_inside =
            radius < core - slip || radius <= core && angle < atan2(foot[0].y, foot[0].x);
        for w in foot.windows(2) {
            let (a, b) = (w[0], w[1]);
            nearest = nearest.min(self.way_gap(p, segment_way(p, a, b)));
            // the foot turns from the tooth towards the space on its way in
            if b.len() >= radius && a.len() < radius {
                is_inside = (b - a).cross(p - a) < 0.0;
            }
        }
        if is_inside { -nearest } else { nearest }
    }
}
