//! Gears of random sizes, and pairs of them

mod cut;
mod digest;
mod drives;
mod judge;
mod truth;
mod turning;

use bloodcad_kernel::{
    ExternalGearOptions, Gear, GearError, GearGeometry, GearHand, GearKind, GearSpec,
    InternalGearOptions, Teeth, Tolerance, ToothPlane, external_gear, internal_gear,
};

use crate::dice::Dice;

pub(super) use digest::{
    digest_bevel, digest_gear, digest_mesh, digest_rack, digest_set, digest_steps, digest_train,
    digest_worm, hash_of, moves_text,
};
pub(super) use judge::{judge_gear, judge_mesh};
pub(super) use turning::{
    Move, Placed, judge_bevel, judge_rack, judge_set, judge_steps, judge_train, judge_worm,
};

impl Dice {
    /// Straight teeth for half of all, and leaning ones for the others
    fn lean(&mut self) -> Teeth {
        let kind = self.pick(4);
        let degrees = self.between(4.0, 55.0);
        let hand = if self.one_in(2) {
            GearHand::Right
        } else {
            GearHand::Left
        };
        match kind {
            0 => Teeth::Helical { degrees, hand },
            1 => Teeth::Herringbone { degrees, hand },
            _ => Teeth::Straight,
        }
    }

    /// Zero, or for one in `n` a number from `low` to `high`
    fn seldom(&mut self, n: u64, low: f64, high: f64) -> f64 {
        let x = self.between(low, high);
        if self.one_in(n) { x } else { 0.0 }
    }

    /// Any teeth, of which some cannot exist
    fn gear(&mut self) -> GearSpec {
        let (few, many) = (4 + self.row(20), 4 + self.row(90));
        let teeth = if self.one_in(2) { few } else { many };
        let module = self.tiny(-0.7, 0.8);
        let plane = if self.one_in(3) {
            ToothPlane::Transverse
        } else {
            ToothPlane::Normal
        };
        let steep = self.between(12.0, 32.0);
        let pressure_angle = if self.one_in(3) { steep } else { 20.0 };
        let shift = self.seldom(2, -0.6, 1.0);
        let deep = self.between(0.0, 0.5);
        let clearance = if self.one_in(3) { deep } else { 0.25 };
        GearSpec {
            teeth,
            module,
            plane,
            pressure_angle,
            shift,
            clearance,
            flank_thinning: self.seldom(2, 0.0, 0.15) * module,
            tip_cut: self.seldom(4, 0.0, 0.4),
            foot_relief: self.seldom(5, 0.0, 0.35),
            lean: self.lean(),
        }
    }
}

/// How far facets that suit teeth of this module may be off
fn chord_for(module: f64) -> f64 {
    (module / 100.0).min(0.05)
}

fn facets_for(module: f64) -> Tolerance {
    Tolerance::new(chord_for(module), 12.0).expect("a chord and a turn in range")
}

/// A gear or a ring with all of its sizes
struct GearCase {
    spec: GearSpec,
    is_ring: bool,
    thickness: f64,
    /// The radius of the hole, or the material of a ring outside of its pitch circle
    wall: Option<f64>,
}

impl GearCase {
    fn new(seed: u64) -> Self {
        let mut d = Dice::new(seed);
        let is_ring = d.one_in(3);
        let mut spec = d.gear();
        if is_ring {
            spec.foot_relief = 0.0;
        }
        let thickness = spec.module * d.between(0.3, 9.0);
        let share = d.between(0.05, 1.02);
        let is_bored = d.one_in(2);
        let wide = d.between(1.2, 5.0);
        let wall = if is_ring {
            Some(wide * spec.module)
        } else if is_bored {
            GearGeometry::new(spec, GearKind::External)
                .ok()
                .map(|g| share * g.root_radius())
        } else {
            None
        };
        Self {
            spec,
            is_ring,
            thickness,
            wall,
        }
    }

    fn kind(&self) -> GearKind {
        if self.is_ring {
            GearKind::Internal
        } else {
            GearKind::External
        }
    }

    fn chord(&self) -> f64 {
        chord_for(self.spec.module)
    }

    fn make(&self) -> Result<Gear, GearError> {
        let tolerance = facets_for(self.spec.module);
        if self.is_ring {
            let wall = self.wall;
            internal_gear(
                self.spec,
                self.thickness,
                InternalGearOptions { wall, tolerance },
            )
        } else {
            let bore = self.wall.map(|radius| 2.0 * radius);
            external_gear(
                self.spec,
                self.thickness,
                ExternalGearOptions { bore, tolerance },
            )
        }
    }
}

/// Two gears that fit each other but for one in twenty, whose hands are wrong
struct Pair {
    first: GearSpec,
    second: GearSpec,
    is_ring: bool,
    thickness: f64,
}

impl Pair {
    fn chord(&self) -> f64 {
        chord_for(self.first.module)
    }

    fn new(seed: u64) -> Self {
        let mut d = Dice::new(seed);
        let is_ring = d.one_in(2);
        let first = d.gear();
        let teeth = if is_ring {
            first.teeth + 2 + d.row(50)
        } else {
            4 + d.row(70)
        };
        let shift = d.seldom(2, -0.5, 0.8);
        let flank_thinning = d.seldom(2, 0.0, 0.15) * first.module;
        let tip_cut = d.seldom(4, 0.0, 0.3);
        let is_wrong = d.one_in(20);
        let thickness = first.module * d.between(0.3, 9.0);
        let lean = if is_ring == is_wrong {
            first.lean.mirrored()
        } else {
            first.lean
        };
        Self {
            first,
            second: GearSpec {
                teeth,
                shift,
                flank_thinning,
                tip_cut,
                lean,
                foot_relief: 0.0,
                ..first
            },
            is_ring,
            thickness,
        }
    }
}
