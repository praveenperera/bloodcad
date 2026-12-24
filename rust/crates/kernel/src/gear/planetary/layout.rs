//! Where the planets of a train sit

use std::f64::consts::PI;

use crate::affine::Affine;
use crate::gear::{
    GearError, GearGeometry, GearKind, GearSpec, Teeth, ToothPlane, pair::place_gears,
};
use crate::placement::Placement;
use crate::trig::{sin, sin_cos_degrees};
use crate::vector::{V3, v3};

/// The teeth and shifts of a planetary train
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlanetarySpec {
    /// In mm
    pub module: f64,
    /// How the module and the pressure angle are measured if the teeth lean
    pub plane: ToothPlane,
    /// The teeth of the gear in the middle
    pub sun_teeth: usize,
    /// The teeth of each planet
    pub planet_teeth: usize,
    /// How many planets there are
    pub planets: usize,
    /// In degrees
    pub pressure_angle: f64,
    /// The profile shift of the sun in modules
    pub sun_shift: f64,
    /// The profile shift of the planets in modules
    pub planet_shift: f64,
    /// How far the tips of all gears stay below one module from the pitch circle, in modules
    pub tip_cut: f64,
    /// The lean of the sun. The planets and the ring lean the other way
    pub lean: Teeth,
}

impl PlanetarySpec {
    /// Straight teeth at 20 degrees without shifts
    pub fn new(module: f64, sun_teeth: usize, planet_teeth: usize, planets: usize) -> Self {
        Self {
            module,
            plane: ToothPlane::Normal,
            sun_teeth,
            planet_teeth,
            planets,
            pressure_angle: 20.0,
            sun_shift: 0.0,
            planet_shift: 0.0,
            tip_cut: 0.0,
            lean: Teeth::Straight,
        }
    }

    pub(super) fn sun_size(&self) -> GearSpec {
        GearSpec {
            plane: self.plane,
            pressure_angle: self.pressure_angle,
            shift: self.sun_shift,
            tip_cut: self.tip_cut,
            lean: self.lean,
            // the places depend on the tips only, and the gears of a train get roots of their own
            clearance: 0.0,
            ..GearSpec::new(self.sun_teeth, self.module)
        }
    }

    fn planet_size(&self) -> GearSpec {
        GearSpec {
            teeth: self.planet_teeth,
            shift: self.planet_shift,
            lean: self.lean.mirrored(),
            ..self.sun_size()
        }
    }
}

/// Checks that planets fit evenly between a sun and its ring without touching each other
///
/// This is a quick check for straight teeth, with the planets where they sit without any shift. A
/// lean or a shift of the sun can make more room, and [`planetary_layout`] checks the real sizes
pub fn validate_planetary(
    sun_teeth: usize,
    planet_teeth: usize,
    planets: usize,
    planet_shift: f64,
) -> Result<(), GearError> {
    teeth_fit(sun_teeth, planet_teeth, planets)?;
    if !planet_shift.is_finite() {
        return Err(GearError::BadShift);
    }
    let between = (sun_teeth as f64 + planet_teeth as f64) * sin(PI / planets as f64);
    if between <= planet_teeth as f64 + 2.0 + 2.0 * planet_shift {
        return Err(GearError::PlanetsCollide);
    }
    Ok(())
}

/// Whether the teeth of sun and ring let every planet mesh at its place
fn teeth_fit(sun_teeth: usize, planet_teeth: usize, planets: usize) -> Result<(), GearError> {
    if sun_teeth < 4 || planet_teeth < 4 {
        return Err(GearError::TooFewTeeth);
    }
    if planets < 2 {
        return Err(GearError::TooFewPlanets);
    }
    // sun and ring together have 2 (sun + planet) teeth. Remainders keep far too many of them from
    // running over
    let rest = |n: usize| (n % planets) as u128;
    if 2 * (rest(sun_teeth) + rest(planet_teeth)) % planets as u128 != 0 {
        return Err(GearError::UnevenPlanets);
    }
    Ok(())
}

/// A planetary train that can be assembled
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlanetaryLayout {
    spec: PlanetarySpec,
    center_distance: f64,
    working_angle: f64,
}

/// Finds where the planets sit
pub fn planetary_layout(spec: PlanetarySpec) -> Result<PlanetaryLayout, GearError> {
    teeth_fit(spec.sun_teeth, spec.planet_teeth, spec.planets)?;
    let planet = GearGeometry::new(spec.planet_size(), GearKind::External)?;
    let sun = GearGeometry::new(spec.sun_size(), GearKind::External)?;
    let mesh = place_gears(&sun, &planet, 1.0)?;
    if mesh.center_distance * sin(PI / spec.planets as f64) <= planet.tip {
        return Err(GearError::PlanetsCollide);
    }
    Ok(PlanetaryLayout {
        spec,
        center_distance: mesh.center_distance,
        working_angle: mesh.working_angle,
    })
}

/// Where one planet sits
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlanetPlacement {
    /// The turn of the planet around its own axis
    pub degrees: f64,
    /// The place of its axis
    pub center: V3,
    /// The turn and the move together, for a planet made at the origin
    pub placement: Placement,
}

impl PlanetaryLayout {
    /// The teeth and shifts that the layout was made from
    pub fn spec(&self) -> PlanetarySpec {
        self.spec
    }

    /// The pressure angle in radians at which sun and planets run
    pub fn working_angle(&self) -> f64 {
        self.working_angle
    }

    /// The distance in millimeters from the axis of the sun to that of a planet
    pub fn center_distance(&self) -> f64 {
        self.center_distance
    }

    /// How much closer in mm the planets sit to the sun than both shifts together would put them
    pub(super) fn closer(&self) -> Result<f64, GearError> {
        let sun = GearGeometry::new(self.spec.sun_size(), GearKind::External)?;
        let planet = GearGeometry::new(self.spec.planet_size(), GearKind::External)?;
        let shifts = self.spec.sun_shift + self.spec.planet_shift;
        Ok(sun.pitch + planet.pitch + shifts * self.spec.module - self.center_distance)
    }

    /// The turn that brings the teeth of the ring between those of the planets. The ring stays
    /// around the origin
    pub fn ring_placement(&self) -> Placement {
        // an even planet shows a space to the ring too, so the ring needs a tooth there instead of a
        // space
        let turn = if self.spec.planet_teeth.is_multiple_of(2) {
            180.0 / self.ring_teeth() as f64
        } else {
            0.0
        };
        Placement::of_rigid(Affine::turn_z(turn))
    }

    /// The number of teeth of the ring
    pub fn ring_teeth(&self) -> usize {
        self.spec.sun_teeth + 2 * self.spec.planet_teeth
    }

    /// The turns of the sun for one turn of the planet carrier while the ring stands still
    pub fn reduction(&self) -> f64 {
        1.0 + self.ring_teeth() as f64 / self.spec.sun_teeth as f64
    }

    /// The place of every planet, with the first one on the x axis
    ///
    /// The sun has a tooth on the x axis, and every planet meets it with a space
    pub fn planet_placements(&self) -> Vec<PlanetPlacement> {
        let planet_teeth = self.spec.planet_teeth as f64;
        let ratio = self.spec.sun_teeth as f64 / planet_teeth;
        // an odd planet has a space opposite to the tooth on its x axis, an even one needs half a
        // tooth more
        let phase = if self.spec.planet_teeth.is_multiple_of(2) {
            180.0 / planet_teeth
        } else {
            0.0
        };
        (0..self.spec.planets)
            .map(|i| {
                let around = 360.0 * i as f64 / self.spec.planets as f64;
                let (s, c) = sin_cos_degrees(around);
                let center = v3(self.center_distance * c, self.center_distance * s, 0.0);
                let degrees = around * (1.0 + ratio) + phase;
                PlanetPlacement {
                    degrees,
                    center,
                    placement: Placement::of_rigid(
                        Affine::turn_z(degrees).then(Affine::shift(center)),
                    ),
                }
            })
            .collect()
    }
}
