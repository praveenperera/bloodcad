//! Planetary trains: a sun, planets around it and a ring

mod in_place;
mod layout;

use super::pair::collides;
use super::ring_fit::RingFit;
use super::room::Room;
use super::{
    ExternalGearOptions, Gear, GearError, GearGeometry, GearKind, GearSpec, InternalGearOptions,
    external_gear, internal_gear, mesh_gears, positive,
};
use crate::assembly::{Assembly, AssemblyError};
use crate::motion::{Motion, MotionError, PartMove};
use crate::placement::Placement;
use crate::plane::{Axis, Direction};
use crate::tolerance::Tolerance;
use crate::trig::pow;

pub use in_place::{PlanetaryFault, PlanetarySet, PlanetarySetSpec, print_in_place_planetary};
pub use layout::{
    PlanetPlacement, PlanetaryLayout, PlanetarySpec, planetary_layout, validate_planetary,
};

/// What gives way if teeth of full height would press the tips of a ring on the feet of the gear
/// inside
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GivesWay {
    /// The teeth of the ring get shorter by the [`GearMesh::tip_cut`](crate::GearMesh::tip_cut)
    #[default]
    RingTips,
    /// All teeth keep their height, and the feet of the gear inside are hollowed by the
    /// [`GearMesh::foot_relief`](crate::GearMesh::foot_relief)
    InnerFeet,
}

/// How far out the ring of a planetary train goes
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RingWall {
    /// So many mm outside of the pitch circle
    FromPitch(f64),
    /// So many mm behind the spaces between the teeth
    Rim(f64),
}

/// A planetary train with its thickness, holes and load
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlanetaryGearOptions {
    /// The teeth
    pub train: PlanetarySpec,
    /// Of all gears
    pub thickness: f64,
    /// The extra depth of all roots in modules. Without a shift they lie one module and this much
    /// from the pitch circle
    pub clearance: f64,
    /// Where the tips of the ring would press on the feet of the planets, one of them changes. Choose
    /// [`GivesWay::InnerFeet`] to keep the heights of all teeth as they are given
    pub gives_way: GivesWay,
    /// The gap on either side of a tooth along the pitch circle in millimeters, taken half from each
    /// gear
    pub backlash: f64,
    /// The profile shift of the ring in modules
    pub ring_shift: f64,
    /// The material of the ring, or two modules outside the pitch circle
    pub ring_wall: Option<RingWall>,
    /// The diameter of the hole in the sun
    pub sun_bore: Option<f64>,
    /// The diameter of the hole in each planet
    pub planet_bore: Option<f64>,
    /// The torque on the sun in newton meters, for the stress in the teeth
    pub torque: Option<f64>,
    /// How closely the facets follow the flanks
    pub tolerance: Tolerance,
}

impl PlanetaryGearOptions {
    /// A root clearance of 0.25 modules, no play, no holes and no load
    pub fn new(train: PlanetarySpec, thickness: f64) -> Self {
        Self {
            train,
            thickness,
            clearance: 0.25,
            gives_way: GivesWay::RingTips,
            backlash: 0.0,
            ring_shift: 0.0,
            ring_wall: None,
            sun_bore: None,
            planet_bore: None,
            torque: None,
            tolerance: Tolerance::STANDARD,
        }
    }
}

/// The bending of a loaded tooth
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToothStress {
    /// The stress in megapascals at the root by Lewis, with the concentration. It takes the teeth as
    /// straight
    pub bending: f64,
    /// How much the fillet at the root raises the stress
    pub concentration: f64,
}

/// One value for each gear of a planetary train
#[derive(Clone, Copy, Debug, PartialEq)]
#[expect(missing_docs, reason = "the gears are named")]
pub struct TrainStress {
    pub sun: ToothStress,
    pub planet: ToothStress,
    pub ring: ToothStress,
}

/// Something that a planetary train works with but may not work well with
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GearWarning {
    /// Less than 1.2 teeth of sun and planet touch on average
    LowSunContact {
        /// How many do
        ratio: f64,
    },
    /// Less than 1.2 teeth of planet and ring touch on average
    LowRingContact {
        /// How many do
        ratio: f64,
    },
    /// The sun is undercut and needs this much more shift
    UndercutSun {
        /// In modules
        shortfall: f64,
    },
    /// The planets are undercut and need this much more shift
    UndercutPlanet {
        /// In modules
        shortfall: f64,
    },
    /// The stress takes no account of the shifts, about 5% for each 0.1
    StressIgnoresShift,
    /// The ring shift should be the sun shift and twice the planet shift, and is off by this much
    UnevenShift {
        /// In modules
        by: f64,
    },
}

/// The gears of a planetary train and how they run together
#[derive(Clone, Debug)]
pub struct PlanetaryGear {
    /// The gear in the middle
    pub sun: Gear,
    /// One planet around the origin, for every place in [`PlanetaryLayout::planet_placements`]
    pub planet: Gear,
    /// The ring around them
    pub ring: Gear,
    /// The turn that brings the teeth of the ring between those of the planets
    pub ring_placement: Placement,
    /// Where the planets sit
    pub layout: PlanetaryLayout,
    /// The average number of teeth of sun and planet that touch
    pub sun_contact: f64,
    /// The average number of teeth of planet and ring that touch
    pub ring_contact: f64,
    /// The least way in mm between any two gears that mesh over a whole turn, square to the teeth
    pub gap: f64,
    /// Only for a train with a torque
    pub stress: Option<TrainStress>,
    /// What may not work well
    pub warnings: Vec<GearWarning>,
}

/// Fewer teeth than this on average pass the load on with a jerk
const LEAST_CONTACT: f64 = 1.2;

/// The shift in modules at which the teeth of the ring fit those of the planets, which sit where the
/// sun puts them
fn even_ring_shift(train: PlanetarySpec) -> f64 {
    train.sun_shift + 2.0 * train.planet_shift
}

/// The teeth of a train before it becomes solid
#[derive(Clone, Copy)]
struct TrainTeeth {
    layout: PlanetaryLayout,
    sun: GearSpec,
    planet: GearSpec,
    ring: GearSpec,
}

impl TrainTeeth {
    fn of(options: &PlanetaryGearOptions) -> Result<Self, GearError> {
        let train = options.train;
        let layout = planetary_layout(train)?;
        if !(options.backlash >= 0.0 && options.backlash.is_finite()) {
            return Err(GearError::BadBacklash);
        }
        if let Some(torque) = options.torque {
            positive(torque, GearError::BadTorque)?;
        }
        let sun = GearSpec {
            clearance: options.clearance,
            flank_thinning: options.backlash / 2.0,
            ..train.sun_size()
        };
        let mut planet = GearSpec {
            teeth: train.planet_teeth,
            shift: train.planet_shift,
            lean: train.lean.mirrored(),
            ..sun
        };
        let mut ring = GearSpec {
            teeth: layout.ring_teeth(),
            shift: options.ring_shift,
            ..planet
        };
        let inner = GearGeometry::new(planet, GearKind::External)?;
        let fit = RingFit {
            gear: inner,
            ring: &GearGeometry::new(ring, GearKind::Internal)?,
            distance: layout.center_distance(),
        };
        match options.gives_way {
            GivesWay::RingTips => ring.tip_cut += fit.tip_cut(),
            GivesWay::InnerFeet => {
                planet.foot_relief = fit.foot_relief().ok_or(GearError::RingTooTall)?;
            }
        }
        Ok(Self {
            layout,
            sun,
            planet,
            ring,
        })
    }

    /// The material of the ring outside of its pitch circle
    fn ring_wall(&self, wall: RingWall) -> Result<f64, GearError> {
        match wall {
            RingWall::FromPitch(wall) => Ok(wall),
            RingWall::Rim(rim) => {
                let ring = GearGeometry::new(self.ring, GearKind::Internal)?;
                Ok(ring.root - ring.pitch + positive(rim, GearError::BadWall)?)
            }
        }
    }

    /// How close the gears come to each other over a whole turn
    fn gap(&self) -> Result<f64, GearError> {
        let planet = GearGeometry::new(self.planet, GearKind::External)?;
        let sun = GearGeometry::new(self.sun, GearKind::External)?;
        let ring = GearGeometry::new(self.ring, GearKind::Internal)?;
        let beside = mesh_gears(&sun, &planet, 1.0)?.gap;
        Ok(beside.min(ring_gap(&planet, &ring, &self.layout)?))
    }
}

/// How close a planet comes to the ring over a whole turn. The sun decides where it sits
fn ring_gap(
    planet: &GearGeometry,
    ring: &GearGeometry,
    layout: &PlanetaryLayout,
) -> Result<f64, GearError> {
    let around = Room {
        gear: planet,
        other: ring,
        distance: layout.center_distance(),
    };
    let gap = around.least();
    if !collides(gap, planet) {
        return Ok(gap);
    }
    Err(if collides(around.play(), planet) {
        GearError::RingTooTight {
            // a sum of shifts is off in its last digit, and the flanks have far more room than that
            shift: (even_ring_shift(layout.spec()) * 1e9).round() / 1e9,
        }
    } else {
        GearError::RingTooTall
    })
}

/// Makes a sun, its planets and their ring, and checks how they run
pub fn planetary_gear(options: PlanetaryGearOptions) -> Result<PlanetaryGear, GearError> {
    let train = options.train;
    let teeth = TrainTeeth::of(&options)?;
    let layout = teeth.layout;
    let (thickness, tolerance) = (options.thickness, options.tolerance);
    let external =
        |spec, bore| external_gear(spec, thickness, ExternalGearOptions { bore, tolerance });
    let sun = external(teeth.sun, options.sun_bore)?;
    let planet = external(teeth.planet, options.planet_bore)?;
    // the sun decides where the planets sit, but the shift of the ring must allow some place at all
    planet.geometry.working_angle(
        options.ring_shift - train.planet_shift,
        (train.sun_teeth + train.planet_teeth) as f64,
    )?;
    let ring = internal_gear(
        teeth.ring,
        thickness,
        InternalGearOptions {
            wall: options.ring_wall.map(|w| teeth.ring_wall(w)).transpose()?,
            tolerance,
        },
    )?;
    let sun_mesh = mesh_gears(&sun.geometry, &planet.geometry, thickness)?;
    let sun_contact = sun_mesh.contact;
    let ring_gap = ring_gap(&planet.geometry, &ring.geometry, &layout)?;
    let across = RingFit {
        gear: planet.geometry,
        ring: &ring.geometry,
        distance: layout.center_distance(),
    }
    .across();
    let line = planet.geometry.contact_length(&ring.geometry, across);
    let ring_contact = line / sun.geometry.base_pitch() + sun.geometry.overlap(thickness);
    let stress = options.torque.map(|torque| {
        // the same force acts on the teeth of all three gears
        let force = 1000.0 * torque / sun.geometry.pitch;
        let [sun, planet, ring] =
            [&sun, &planet, &ring].map(|g| ToothStress::of(&g.geometry, force, thickness));
        TrainStress { sun, planet, ring }
    });
    let mut warnings = Vec::new();
    if sun_contact < LEAST_CONTACT {
        warnings.push(GearWarning::LowSunContact { ratio: sun_contact });
    }
    if ring_contact < LEAST_CONTACT {
        warnings.push(GearWarning::LowRingContact {
            ratio: ring_contact,
        });
    }
    let shortfall = sun.geometry.undercut();
    if shortfall > 0.0 {
        warnings.push(GearWarning::UndercutSun { shortfall });
    }
    let shortfall = planet.geometry.undercut();
    if shortfall > 0.0 {
        warnings.push(GearWarning::UndercutPlanet { shortfall });
    }
    let shifts = train.sun_shift.abs() + train.planet_shift.abs() + options.ring_shift.abs();
    if stress.is_some() && shifts > 0.05 {
        warnings.push(GearWarning::StressIgnoresShift);
    }
    let by = options.ring_shift - even_ring_shift(train);
    if by.abs() > 1e-6 {
        warnings.push(GearWarning::UnevenShift { by });
    }
    Ok(PlanetaryGear {
        sun,
        planet,
        ring,
        ring_placement: layout.ring_placement(),
        layout,
        sun_contact,
        ring_contact,
        gap: sun_mesh.gap.min(ring_gap),
        stress,
        warnings,
    })
}

/// What of planetary gears stands still, together with everything that is fixed to it
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanetaryBase {
    /// The carrier. The planets only turn around themselves, and the ring turns against the sun
    Carrier,
    /// The ring. The planets go around the sun with their carrier, which is the usual way to use such
    /// gears
    Ring,
}

impl PlanetaryGear {
    /// The gears in motion while the sun turns from one angle to another, in degrees, with the parts
    /// `sun`, `planet-1` and so on, and `ring`
    ///
    /// What is proven with it holds for that range and no farther, and for parts of your own that
    /// stand on `base` or that you give the move of the gear that they are fixed to. With such parts
    /// it takes all that the gears do in use. The gears alone meet in the same way at every tooth
    pub fn motion(&self, base: PlanetaryBase, from: f64, to: f64) -> Result<Motion, MotionError> {
        let spec = self.layout.spec();
        let sun = spec.sun_teeth as f64;
        let ring = self.layout.ring_teeth() as f64;
        let turn = |around: Axis, ratio: f64| PartMove::Turn { around, ratio };
        // how far the carrier goes for each degree of the sun, and the sun as seen from there
        let carried = match base {
            PlanetaryBase::Carrier => 0.0,
            PlanetaryBase::Ring => sun / (sun + ring),
        };
        let seen = 1.0 - carried;
        let mut m = Motion::new(from, to)?.with_part(
            "sun",
            self.sun.solid.clone(),
            &[turn(Axis::default(), 1.0)],
        )?;
        for (i, p) in self.layout.planet_placements().iter().enumerate() {
            let around = Axis {
                through: p.center,
                direction: Direction::Z,
            };
            let own = turn(around, -sun / spec.planet_teeth as f64 * seen);
            let moves = [own, turn(Axis::default(), carried)];
            let moves = match base {
                PlanetaryBase::Carrier => &moves[..1],
                PlanetaryBase::Ring => &moves,
            };
            let planet = self.planet.solid.moved(p.placement.map())?;
            m = m.with_part(&format!("planet-{}", i + 1), planet, moves)?;
        }
        let own = self.ring.solid.moved(self.ring_placement.map())?;
        let against = [turn(Axis::default(), -sun / ring)];
        m.with_part(
            "ring",
            own,
            match base {
                PlanetaryBase::Carrier => &against,
                PlanetaryBase::Ring => &[],
            },
        )
    }

    /// Proves that the gears keep `gap` mm apart while they turn
    ///
    /// All teeth meet in the same way, so this looks at one tooth of the sun. That says nothing about
    /// parts beside the gears
    pub fn check(&self, gap: f64) -> Result<(), MotionError> {
        self.check_teeth(gap, (gap / 10.0).clamp(0.001, 1.0))
    }

    pub(crate) fn check_teeth(&self, gap: f64, accuracy: f64) -> Result<(), MotionError> {
        let tooth = 360.0 / self.layout.spec().sun_teeth as f64;
        let run = self.motion(PlanetaryBase::Carrier, 0.0, tooth)?;
        run.check_clearance(gap, accuracy)
    }

    /// The train as named parts in their places
    ///
    /// The names of the parts start with that of the train, such as `slow-sun`, `slow-planet-1` and
    /// `slow-ring`, so that several trains go into one assembly
    pub fn assembly(&self, name: &str) -> Result<Assembly, AssemblyError> {
        let part = |own: &str, gear: &Gear, place: Placement| {
            Ok(Assembly::new(&format!("{name}-{own}"))?
                .with_shape(gear.solid.clone())
                .with_placement(place))
        };
        let mut tree =
            Assembly::new(name)?.with_child(part("sun", &self.sun, Placement::default())?)?;
        for (i, p) in self.layout.planet_placements().iter().enumerate() {
            let own = format!("planet-{}", i + 1);
            tree = tree.with_child(part(&own, &self.planet, p.placement)?)?;
        }
        tree.with_child(part("ring", &self.ring, self.ring_placement)?)
    }
}

impl ToothStress {
    /// Lewis bending with the fillet factor of Dolan and Broghamer, 0.85 of it for the hollow fillet
    /// of a ring
    fn of(g: &GearGeometry, force: f64, thickness: f64) -> Self {
        let z = g.spec.count();
        let form = if z < 8.0 { 0.2 } else { 0.485 - 2.88 / z };
        let external = (1.4 + 6.5 / z) * pow(20.0 / g.spec.pressure_angle, 0.15);
        let concentration = match g.kind {
            GearKind::Internal => 0.85 * external,
            GearKind::External => external,
        };
        Self {
            bending: force / (thickness * g.spec.module * form) * concentration,
            concentration,
        }
    }
}
