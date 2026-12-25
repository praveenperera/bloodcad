//! Racks, bevel gears, worms, planetary trains and step drives of random sizes

use feruscad_kernel::{
    BevelGears, BevelSpec, ExternalGearOptions, GearDrive, GearError, GearHand, GearSpec,
    GenevaDrive, GenevaSpec, GivesWay, JointError, PlanetaryGear, PlanetaryGearOptions,
    PlanetarySet, PlanetarySetSpec, PlanetarySpec, Rack, RackSpec, Teeth, ToothPlane, WormDrive,
    WormSizes, WormSpec, bevel_gears, external_gear, gear_rack, geneva_drive, mesh_rack,
    planetary_gear, print_in_place_planetary, worm_drive,
};

use super::facets_for;
use crate::dice::Dice;

impl Dice {
    /// The size of a hole, or for two in three none
    fn hole(&mut self, low: f64, high: f64) -> Option<f64> {
        let x = self.between(low, high);
        self.one_in(3).then_some(x)
    }

    fn plane(&mut self) -> ToothPlane {
        if self.one_in(3) {
            ToothPlane::Transverse
        } else {
            ToothPlane::Normal
        }
    }

    fn hand(&mut self) -> GearHand {
        if self.one_in(2) {
            GearHand::Right
        } else {
            GearHand::Left
        }
    }

    fn gives_way(&mut self) -> GivesWay {
        if self.one_in(2) {
            GivesWay::RingTips
        } else {
            GivesWay::InnerFeet
        }
    }

    fn train(&mut self) -> PlanetarySpec {
        let planets = 2 + self.row(4);
        let sun_teeth = 6 + self.row(24);
        let mut planet_teeth = 6 + self.row(24);
        // mostly a number of teeth that works for this many planets
        if !self.one_in(10) {
            while !(2 * (sun_teeth + planet_teeth)).is_multiple_of(planets) {
                planet_teeth += 1;
            }
        }
        let module = self.tiny(-0.4, 0.7);
        PlanetarySpec {
            plane: self.plane(),
            sun_shift: self.seldom(3, -0.2, 0.5),
            planet_shift: self.seldom(3, -0.2, 0.4),
            tip_cut: self.seldom(3, 0.0, 0.2),
            lean: self.lean(),
            ..PlanetarySpec::new(module, sun_teeth, planet_teeth, planets)
        }
    }
}

/// A rack and the gear that it should run with, but for one in twenty, whose hands are wrong
pub(super) struct RackCase {
    pub(super) gear: GearSpec,
    pub(super) rack: RackSpec,
    pub(super) thickness: f64,
}

/// What came of a rack
pub(super) enum RackMade {
    Refused(GearError),
    /// The gear beside it cannot exist
    Alone(Rack),
    /// They do not fit each other
    Apart(Rack, GearError),
    Drive(Box<GearDrive>),
}

impl RackCase {
    pub(super) fn new(seed: u64) -> Self {
        let mut d = Dice::new(seed);
        let gear = GearSpec {
            foot_relief: 0.0,
            ..d.gear()
        };
        let m = gear.module;
        let teeth = 2 + d.row(30);
        let shallow = d.between(0.0, 0.5);
        let clearance = if d.one_in(3) { shallow } else { 0.25 };
        let flank_thinning = d.seldom(2, 0.0, 0.15) * m;
        let body = d.hole(0.3 * m, 4.0 * m);
        let thickness = m * d.between(0.3, 9.0);
        let lean = if d.one_in(20) {
            gear.lean.mirrored()
        } else {
            gear.lean
        };
        Self {
            gear,
            rack: RackSpec {
                plane: gear.plane,
                pressure_angle: gear.pressure_angle,
                lean,
                clearance,
                flank_thinning,
                body,
                ..RackSpec::new(teeth, m)
            },
            thickness,
        }
    }

    pub(super) fn make(&self) -> RackMade {
        let rack = match gear_rack(self.rack, self.thickness) {
            Ok(rack) => rack,
            Err(e) => return RackMade::Refused(e),
        };
        let options = ExternalGearOptions {
            bore: None,
            tolerance: facets_for(self.gear.module),
        };
        let Ok(gear) = external_gear(self.gear, self.thickness, options) else {
            return RackMade::Alone(rack);
        };
        match mesh_rack(&gear, &rack) {
            Ok(drive) => RackMade::Drive(Box::new(drive)),
            Err(e) => RackMade::Apart(rack, e),
        }
    }
}

pub(super) fn bevel_case(seed: u64) -> BevelSpec {
    let mut d = Dice::new(seed);
    let m = d.tiny(-0.7, 0.8);
    let (teeth, mate_teeth) = (5 + d.row(25), 5 + d.row(35));
    let wide = d.between(25.0, 140.0);
    let shaft_angle = if d.one_in(2) { wide } else { 90.0 };
    let steep = d.between(14.0, 28.0);
    let pressure_angle = if d.one_in(3) { steep } else { 20.0 };
    let shift = d.seldom(2, -0.3, 0.6);
    let flank_thinning = d.seldom(2, 0.0, 0.1) * m;
    let face = m * teeth.min(mate_teeth) as f64 * d.between(0.05, 0.3);
    BevelSpec {
        shaft_angle,
        pressure_angle,
        shift,
        flank_thinning,
        base: d.hole(0.0, 4.0 * m),
        bore: d.hole(0.5 * m, 0.7 * m * teeth as f64),
        mate_bore: d.hole(0.5 * m, 0.7 * m * mate_teeth as f64),
        tolerance: facets_for(m),
        ..BevelSpec::new(teeth, mate_teeth, m, face)
    }
}

pub(super) fn make_bevel(seed: u64) -> Result<BevelGears, GearError> {
    bevel_gears(bevel_case(seed))
}

pub(super) fn worm_case(seed: u64) -> WormSpec {
    let mut d = Dice::new(seed);
    let m = d.tiny(-0.7, 0.8);
    let wheel_teeth = 8 + d.row(40);
    let starts = 1 + d.row(4);
    let plane = d.plane();
    let sizes = WormSizes {
        worm_diameter: m * d.between(5.0, 18.0),
        worm_length: m * d.between(3.0, 25.0),
        wheel_thickness: m * d.between(1.0, 9.0),
    };
    WormSpec {
        starts,
        plane,
        hand: d.hand(),
        flank_thinning: d.seldom(2, 0.0, 0.1) * m,
        worm_bore: d.hole(0.5 * m, sizes.worm_diameter - 2.0 * m),
        wheel_bore: d.hole(m, 0.8 * m * wheel_teeth as f64),
        tolerance: facets_for(m),
        ..WormSpec::new(wheel_teeth, m, sizes)
    }
}

pub(super) fn make_worm(seed: u64) -> Result<WormDrive, GearError> {
    worm_drive(worm_case(seed))
}

pub(super) fn train_case(seed: u64) -> PlanetaryGearOptions {
    let mut d = Dice::new(seed);
    let train = d.train();
    let m = train.module;
    let thickness = m * d.between(0.5, 8.0);
    PlanetaryGearOptions {
        gives_way: d.gives_way(),
        backlash: d.seldom(2, 0.0, 0.2) * m,
        ring_shift: train.sun_shift + 2.0 * train.planet_shift + d.seldom(4, -0.2, 0.3),
        sun_bore: d.hole(m, 0.7 * m * train.sun_teeth as f64),
        planet_bore: d.hole(m, 0.7 * m * train.planet_teeth as f64),
        torque: d.hole(0.1, 50.0),
        tolerance: facets_for(m),
        ..PlanetaryGearOptions::new(train, thickness)
    }
}

pub(super) fn make_train(seed: u64) -> Result<PlanetaryGear, GearError> {
    planetary_gear(train_case(seed))
}

pub(super) fn set_case(seed: u64) -> PlanetarySetSpec {
    let mut d = Dice::new(seed);
    let degrees = d.between(8.0, 46.0);
    let hand = d.hand();
    let train = PlanetarySpec {
        lean: Teeth::Herringbone { degrees, hand },
        ..d.train()
    };
    let thickness = train.module * d.between(1.0, 8.0);
    let gap = d.between(0.19, 0.5);
    PlanetarySetSpec {
        gives_way: d.gives_way(),
        tolerance: facets_for(train.module),
        ..PlanetarySetSpec::new(train, thickness, gap)
    }
}

pub(super) fn make_set(seed: u64) -> Result<PlanetarySet, GearError> {
    print_in_place_planetary(set_case(seed))
}

/// A step drive, and turns of its crank
pub(super) struct StepCase {
    pub(super) spec: GenevaSpec,
    pub(super) turns: [f64; 8],
}

impl StepCase {
    pub(super) fn new(seed: u64) -> Self {
        let mut d = Dice::new(seed);
        let (many, few) = (3 + d.row(22), 3 + d.row(6));
        let steps = if d.one_in(3) { many } else { few };
        let distance = d.tiny(1.3, 2.4);
        let pin = distance * d.between(0.05, 0.22);
        let spec = GenevaSpec {
            thickness: d.between(1.5, 12.0),
            clearance: d.between(0.05, 0.4),
            gap: d.between(0.05, 0.5),
            wall: d.between(0.8, 3.0),
            arm_thickness: d.between(1.0, 6.0),
            arm_width: d.hole(pin, 3.0 * pin),
            crank_bore: d.hole(1.0, 0.2 * distance),
            wheel_bore: d.hole(1.0, 0.2 * distance),
            ..GenevaSpec::new(steps, distance, pin)
        };
        Self {
            spec,
            turns: [(); 8].map(|()| d.between(-800.0, 800.0)),
        }
    }

    pub(super) fn make(&self) -> Result<GenevaDrive, JointError> {
        geneva_drive(self.spec)
    }
}
