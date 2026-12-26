//! The exact shape of involute teeth, from the formulas of any textbook and no code of the kernel

use std::f64::consts::PI;

use feruscad_kernel::trig::{acos, asin, atan, atan2, cos, sin, tan};
use feruscad_kernel::{GearHand, GearSpec, Teeth, ToothPlane, V3, WormSpec};

/// A gear or the space inside a ring, in a cut across its axis
pub(super) struct Truth {
    pub(super) pitch: f64,
    pub(super) base: f64,
    pub(super) tip: f64,
    pub(super) root: f64,
    /// The pressure angle across the axis
    pub(super) angle: f64,
    /// Half the angle of a tooth, or of the space of a ring, on the pitch circle
    half: f64,
    /// From tooth to tooth
    step: f64,
    /// The turn of the teeth for each mm of height
    winding: f64,
    turns_back: bool,
}

/// The turn of an involute up to a pressure angle
pub(super) fn inv(angle: f64) -> f64 {
    tan(angle) - angle
}

impl Truth {
    pub(super) fn of(s: &GearSpec, is_ring: bool) -> Self {
        let z = s.teeth as f64;
        let alpha = s.pressure_angle.to_radians();
        let (lean, turns_back) = lean_of(s.lean);
        let (angle, pitch) = match s.plane {
            ToothPlane::Normal => (atan(tan(alpha) / cos(lean)), z * s.module / 2.0 / cos(lean)),
            ToothPlane::Transverse => (alpha, z * s.module / 2.0),
        };
        // a ring has its teeth where the gear inside has its spaces, so everything points the other
        // way
        let out = if is_ring { -1.0 } else { 1.0 };
        let high = 1.0 - s.tip_cut + out * s.shift;
        let deep = 1.0 + s.clearance - out * s.shift;
        Self {
            pitch,
            base: pitch * cos(angle),
            tip: pitch + out * s.module * high,
            root: pitch - out * s.module * deep,
            angle,
            half: PI / 2.0 / z + 2.0 * s.shift * tan(alpha) / z - out * s.flank_thinning / pitch,
            step: 2.0 * PI / z,
            winding: tan(lean) / pitch,
            turns_back,
        }
    }

    /// The threads of a worm, which are teeth that lean by nearly a right angle, and its lead
    pub(super) fn of_worm(s: &WormSpec) -> (Self, f64) {
        let (starts, m, pitch) = (s.starts as f64, s.module, s.worm_diameter / 2.0);
        let given = tan(s.pressure_angle.to_radians());
        let climb = starts * m / 2.0 / pitch;
        let (angle, lead) = match s.plane {
            ToothPlane::Normal => (atan(given / climb), PI * m * starts / cos(asin(climb))),
            ToothPlane::Transverse => (atan(given / climb), PI * m * starts),
        };
        let thick = lead / starts / 2.0 - 2.0 * s.flank_thinning;
        let hand = signed(1.0, s.hand).signum();
        let truth = Self {
            pitch,
            base: pitch * cos(angle),
            tip: pitch + m,
            root: pitch - m * (1.0 + s.clearance),
            angle,
            half: PI * thick / lead,
            step: 2.0 * PI / starts,
            winding: hand * 2.0 * PI / lead,
            turns_back: false,
        };
        (truth, lead)
    }

    /// How far a point is inside the flank of the nearest tooth or space, square to it, in a cut
    /// across the axis. It is negative outside
    pub(super) fn depth(&self, p: V3, thickness: f64) -> f64 {
        let radius = (p.x * p.x + p.y * p.y).sqrt();
        let climb = if self.turns_back && p.z > thickness / 2.0 {
            thickness - p.z
        } else {
            p.z
        };
        let around = (atan2(p.y, p.x) - climb * self.winding) / self.step;
        let beside = (around - around.round()).abs() * self.step;
        let edge = self.half + inv(self.angle) - inv(acos((self.base / radius).min(1.0)));
        // every line beside an involute is the same involute, turned
        self.base * (edge - beside)
    }

    /// Where the flank has to start for a rack without clearance, if that cuts no part of it away
    pub(super) fn needed_start(&self, s: &GearSpec) -> f64 {
        let along = self.pitch * sin(self.angle) - s.module * (1.0 - s.shift) / sin(self.angle);
        (self.base * self.base + along * along).sqrt()
    }
}

/// The lean of teeth in radians, right hands above zero, and whether it turns back half way up
pub(super) fn lean_of(teeth: Teeth) -> (f64, bool) {
    match teeth {
        Teeth::Straight => (0.0, false),
        Teeth::Helical { degrees, hand } => (signed(degrees, hand), false),
        Teeth::Herringbone { degrees, hand } => (signed(degrees, hand), true),
    }
}

fn signed(degrees: f64, hand: GearHand) -> f64 {
    match hand {
        GearHand::Right => degrees.to_radians(),
        GearHand::Left => -degrees.to_radians(),
    }
}
