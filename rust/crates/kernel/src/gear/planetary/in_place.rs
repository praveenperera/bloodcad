//! Planetary sets that print in one piece, already together

use std::f64::consts::PI;
use std::fmt;

use super::{
    GivesWay, PlanetaryGear, PlanetaryGearOptions, PlanetarySpec, RingWall, TrainTeeth,
    planetary_gear, planetary_layout,
};
use crate::assembly::{Assembly, AssemblyError};
use crate::error::ShapeError;
use crate::gear::ring_fit::SLIP;
use crate::gear::{GearError, GearGeometry, GearKind, Teeth, positive, radians};
use crate::joint::JOINT_OPEN;
use crate::motion::{Motion, MotionError, MotionReport, PartMove};
use crate::plane::Direction;
use crate::tolerance::{REACH, Tolerance};
use crate::trig::{cos, sin, tan};

/// How often the play of a set grows until its corners keep the gap too
const MOST_WIDENINGS: usize = 16;

/// A planetary set that prints in one piece, already together
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlanetarySetSpec {
    /// The sizes of the teeth. They have to be [`Teeth::Herringbone`], up to 45 degrees. Only such
    /// teeth keep the gears from falling out, and they hang over by no more than their lean
    pub train: PlanetarySpec,
    /// Of all gears
    pub thickness: f64,
    /// The gap between teeth that must not fuse, in mm. Most printers need 0.2 to 0.4
    pub gap: f64,
    /// The extra depth of all roots in modules, as in [`PlanetaryGearOptions`]. Without it, the
    /// roots are as deep as the gap needs, and at least 0.25. A given one fails with
    /// [`GearError::ShallowRoot`] if the gap does not fit
    pub clearance: Option<f64>,
    /// What changes where the tips of the ring would press on the feet of the planets. Choose
    /// [`GivesWay::InnerFeet`] to keep the heights of all teeth as they are given
    pub gives_way: GivesWay,
    /// The material of the ring, or two modules outside its pitch circle
    pub ring_wall: Option<RingWall>,
    /// The diameter of the hole in the sun
    pub sun_bore: Option<f64>,
    /// The diameter of the hole in each planet
    pub planet_bore: Option<f64>,
    /// How closely the facets follow the flanks
    pub tolerance: Tolerance,
}

impl PlanetarySetSpec {
    /// Roots as deep as the gap needs, and no holes
    pub fn new(train: PlanetarySpec, thickness: f64, gap: f64) -> Self {
        Self {
            train,
            thickness,
            gap,
            clearance: None,
            gives_way: GivesWay::RingTips,
            ring_wall: None,
            sun_bore: None,
            planet_bore: None,
            tolerance: Tolerance::STANDARD,
        }
    }
}

/// A planetary set that prints in place, with all gears flat on the bed
#[derive(Clone, Debug)]
pub struct PlanetarySet {
    /// The gears
    pub train: PlanetaryGear,
    /// The smallest gap between two gears in mm
    pub gap: f64,
    /// How far a planet or the sun can move along its axis until the teeth stop it, in mm
    pub play: f64,
}

/// A sun, its planets and a ring with room to print side by side
///
/// Print it flat, with the axes upright. The first layer must not spread into the gaps, so turn on
/// the correction for that in the slicer if the gears stick
pub fn print_in_place_planetary(spec: PlanetarySetSpec) -> Result<PlanetarySet, GearError> {
    let train = spec.train;
    let Teeth::Herringbone { degrees, .. } = train.lean else {
        return Err(GearError::FallsOut);
    };
    if !(degrees > 0.0 && degrees <= 45.0) {
        return Err(GearError::BadHelix);
    }
    let m = positive(train.module, GearError::BadModule)?;
    if !(JOINT_OPEN..=REACH).contains(&spec.gap) {
        return Err(GearError::BadBacklash);
    }
    let layout = planetary_layout(train)?;
    // facets of winding teeth may stand out from both flanks by the tolerance. The gap is square to
    // the flanks, and the backlash runs along the pitch circle
    let square = GearGeometry::new(train.sun_size(), GearKind::External)?.square;
    let room = spec.gap + 2.0 * spec.tolerance.chord;
    let along = cos(square) * cos(radians(degrees));
    // shifted gears sit closer than their shifts ask for, and facets of a tip and of the root that
    // it passes may both stand out
    let deep = (room + layout.closer()?) / m - train.tip_cut;
    if spec.clearance.is_some_and(|given| given < deep) {
        return Err(GearError::ShallowRoot { clearance: deep });
    }
    let mut options = PlanetaryGearOptions {
        train,
        thickness: spec.thickness,
        clearance: spec.clearance.unwrap_or(deep.max(0.25)),
        backlash: room / along,
        gives_way: spec.gives_way,
        ring_shift: super::even_ring_shift(train),
        ring_wall: spec.ring_wall,
        sun_bore: spec.sun_bore,
        planet_bore: spec.planet_bore,
        torque: None,
        tolerance: spec.tolerance,
    };
    // flanks keep the room now, but a corner of a tip may pass a foot closer than that
    let wanted = room - 2.0 * SLIP * m;
    options = widened(options, wanted, along)?;
    if spec
        .clearance
        .is_some_and(|given| given < options.clearance)
    {
        return Err(GearError::ShallowRoot {
            clearance: options.clearance,
        });
    }
    let made = planetary_gear(options)?;
    let between = 2.0 * made.layout.center_distance() * sin(PI / train.planets as f64);
    if between < 2.0 * made.planet.geometry.tip_radius() + spec.gap {
        return Err(GearError::PlanetsCollide);
    }
    Ok(PlanetarySet {
        train: made,
        gap: spec.gap,
        play: options.backlash / tan(radians(degrees)),
    })
}

/// Adds play or deeper roots, whichever helps more, until the gears keep this gap over a whole turn
///
/// `along` is how much of a gap along the pitch circle is left square to the flanks
fn widened(
    mut options: PlanetaryGearOptions,
    wanted: f64,
    along: f64,
) -> Result<PlanetaryGearOptions, GearError> {
    let gap = |o: &PlanetaryGearOptions| TrainTeeth::of(o)?.gap();
    let mut now = gap(&options)?;
    for _ in 0..MOST_WIDENINGS {
        if now >= wanted {
            return Ok(options);
        }
        // a little more than what is missing, as a step only comes close
        let step = wanted - now + SLIP * options.train.module;
        let wider = PlanetaryGearOptions {
            backlash: options.backlash + step / along,
            ..options
        };
        let deeper = PlanetaryGearOptions {
            clearance: options.clearance + step / options.train.module,
            ..options
        };
        // teeth may get pointed on one of both ways
        (options, now) = match (gap(&wider), gap(&deeper)) {
            (Ok(a), Ok(b)) if b > a => (deeper, b),
            (Ok(a), _) => (wider, a),
            (Err(_), Ok(b)) => (deeper, b),
            (Err(e), Err(_)) => return Err(e),
        };
    }
    Err(GearError::BadBacklash)
}

/// What is wrong with a planetary set that was made
#[derive(Clone, Debug, PartialEq)]
pub enum PlanetaryFault {
    /// The teeth do not keep the sun between the planets
    SunSlips,
    /// The teeth do not keep the planets in the ring
    PlanetsSlip,
    /// The gears meet or come too close as they turn, or that could not be checked
    Motion(MotionError),
}

impl From<MotionError> for PlanetaryFault {
    fn from(e: MotionError) -> Self {
        Self::Motion(e)
    }
}

impl From<ShapeError> for PlanetaryFault {
    fn from(e: ShapeError) -> Self {
        Self::Motion(e.into())
    }
}

impl fmt::Display for PlanetaryFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SunSlips => write!(f, "the sun slides out of the planets"),
            Self::PlanetsSlip => write!(f, "the planets slide out of the ring"),
            Self::Motion(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for PlanetaryFault {}

impl PlanetarySet {
    /// Proves that the gears keep their gap while they turn, and that the teeth hold the sun and
    /// the planets in the ring
    pub fn check(&self) -> Result<(), PlanetaryFault> {
        self.check_gap()?;
        self.check_hold()
    }

    fn check_gap(&self) -> Result<(), MotionError> {
        // rounding may take a little off
        let least = self.gap - 1e-6;
        self.train.motion()?.check_clearance(least, self.gap / 10.0)
    }

    fn check_hold(&self) -> Result<(), PlanetaryFault> {
        let train = &self.train;
        let place = train.layout.planet_placements()[0].placement;
        let planet = train.planet.solid.moved(place.map())?;
        let ring = train.ring.solid.moved(train.ring_placement.map())?;
        let pull = PartMove::Slide {
            along: Direction::Z,
            ratio: 1.0,
        };
        let holds = [
            (&train.sun.solid, &planet, PlanetaryFault::SunSlips),
            (&planet, &ring, PlanetaryFault::PlanetsSlip),
        ];
        for (inner, outer, slips) in holds {
            // a little more than the play, as teeth that only touch are not held yet
            let m = Motion::new(0.0, 1.1 * self.play)?
                .with_part("inner", inner.clone(), &[pull])?
                .with_part("outer", outer.clone(), &[])?;
            if !matches!(m.check(0.01)?, MotionReport::Collides(_)) {
                return Err(slips);
            }
        }
        Ok(())
    }

    /// The train as named parts in their places, which the parts for the printer keep too
    pub fn assembly(&self, name: &str) -> Result<Assembly, AssemblyError> {
        Ok(self.train.assembly(name)?.printed_together())
    }
}
