//! Worms, which turn a wheel slowly and with force

mod screw;

use std::f64::consts::PI;

use super::{
    ExternalGearOptions, GearDrive, GearError, GearGeometry, GearHand, GearSpec, Teeth, ToothPlane,
    external_gear, positive, refuse_thicker,
};
use crate::affine::Affine;
use crate::joint::{JOINT_EIGHTH, JOINT_FACET, JOINT_SLANT, lathe};
use crate::motion::PartMove;
use crate::path::Loop;
use crate::placement::Placement;
use crate::plane::{Axis, Direction};
use crate::primitive::{BoxPosition, RingOptions, block, torus};
use crate::profile::Profile;
use crate::solid::Solid;
use crate::sweep::extrude;
use crate::tolerance::{SPECK, Tolerance};
use crate::trig::{asin, cos, hypot, sin, tan};
use crate::vector::{v2, v3};

/// The least width of a tooth of a throated wheel at its tip, in modules
const LEAST_LAND: f64 = 0.25;

/// A worm and the wheel that it turns, with axes at a right angle
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WormSpec {
    /// The teeth of the wheel
    pub wheel_teeth: usize,
    /// The threads of the worm. The wheel moves on by so many teeth for each turn
    pub starts: usize,
    /// In mm
    pub module: f64,
    /// How the module and the pressure angle are measured. Tables of worm drives give both in the
    /// plane of the wheel, which is [`ToothPlane::Transverse`]. The heights of the teeth count in
    /// the same module
    pub plane: ToothPlane,
    /// The diameter of the worm where it rolls on the wheel. A wider worm has flatter threads, turns
    /// the wheel with less force, and is harder to turn from the wheel
    pub worm_diameter: f64,
    /// The length of the threads
    pub worm_length: f64,
    /// The thickness of the wheel
    pub wheel_thickness: f64,
    /// In degrees
    pub pressure_angle: f64,
    /// The way in which the threads and the teeth wind, the same for both
    pub hand: GearHand,
    /// The extra depth of both roots in modules
    pub clearance: f64,
    /// The millimeters taken off each flank of both parts, along the worm. The gap on either side of
    /// a tooth is twice that. Not below 0
    pub flank_thinning: f64,
    /// The diameter of the hole in the worm
    pub worm_bore: Option<f64>,
    /// The diameter of the hole in the wheel
    pub wheel_bore: Option<f64>,
    /// Whether the teeth of the wheel grow toward its faces and wrap around the worm, with a round
    /// throat as wide as the worm there
    pub throated: bool,
    /// How closely the facets follow the flanks
    pub tolerance: Tolerance,
}

/// The three lengths of a worm drive
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WormSizes {
    /// The diameter of the worm where it rolls on the wheel
    pub worm_diameter: f64,
    /// The length of the threads
    pub worm_length: f64,
    /// The thickness of the wheel
    pub wheel_thickness: f64,
}

impl WormSpec {
    /// One right-handed thread at 20 degrees with a root clearance of 0.25 modules and no play
    pub fn new(wheel_teeth: usize, module: f64, sizes: WormSizes) -> Self {
        Self {
            wheel_teeth,
            starts: 1,
            module,
            plane: ToothPlane::Normal,
            worm_diameter: sizes.worm_diameter,
            worm_length: sizes.worm_length,
            wheel_thickness: sizes.wheel_thickness,
            pressure_angle: 20.0,
            hand: GearHand::Right,
            clearance: 0.25,
            flank_thinning: 0.0,
            worm_bore: None,
            wheel_bore: None,
            throated: false,
            tolerance: Tolerance::STANDARD,
        }
    }
}

/// A worm with its wheel
///
/// The wheel is a helical gear, whose tips have a hollow around the worm if it is throated. It prints lying down, and is the first part of `drive`. The worm is
/// the second. Its threads hang over, so whole it needs support. The halves of
/// [`worm_halves`](Self::worm_halves) do not
#[derive(Clone, Debug)]
pub struct WormDrive {
    /// The wheel and the worm
    pub drive: GearDrive,
    /// The circles and angles of the wheel, for a throated one those at half its thickness
    pub wheel: GearGeometry,
    /// How far a thread goes along the worm in one turn, in mm
    pub lead: f64,
    /// The angle of the threads against a plane across the worm, in degrees. Below about 5 degrees,
    /// the wheel can hardly turn the worm
    pub lead_angle: f64,
    /// The radius of the hole through the worm, or 0
    hole: f64,
    /// Where the worm rolls
    radius: f64,
}

/// A worm with involute flanks and a helical gear as its wheel
///
/// Such a pair rolls exactly, and also when the wheel is not quite in the middle. The teeth touch in
/// points instead of lines, so it is made for light loads. A throat adds flank beside the worm, which
/// keeps more of the tooth in reach, but the teeth still touch in points
pub fn worm_drive(spec: WormSpec) -> Result<WormDrive, GearError> {
    if spec.starts < 1 {
        return Err(GearError::TooFewTeeth);
    }
    let m = positive(spec.module, GearError::BadModule)?;
    refuse_thicker(spec.flank_thinning)?;
    let radius = positive(spec.worm_diameter, GearError::BadWorm)? / 2.0;
    let length = positive(spec.worm_length, GearError::BadWorm)?;
    let starts = spec.starts as f64;
    let slope = starts * m / (2.0 * radius);
    let sine = match spec.plane {
        ToothPlane::Normal => slope,
        ToothPlane::Transverse => slope / hypot(1.0, slope),
    };
    let is_slim = sine < 0.7;
    if !is_slim {
        return Err(GearError::BadWorm);
    }
    let lead_angle = asin(sine);
    let degrees = lead_angle * 180.0 / PI;
    let wheel = external_gear(
        GearSpec {
            plane: spec.plane,
            pressure_angle: spec.pressure_angle,
            clearance: spec.clearance,
            flank_thinning: spec.flank_thinning,
            lean: Teeth::Helical {
                degrees,
                hand: spec.hand,
            },
            ..GearSpec::new(spec.wheel_teeth, m)
        },
        spec.wheel_thickness,
        ExternalGearOptions {
            bore: spec.wheel_bore,
            tolerance: spec.tolerance,
        },
    )?;
    let g = wheel.geometry;

    // from one thread to the next along the worm, which is also from tooth to tooth around the wheel
    let pitch = match spec.plane {
        ToothPlane::Normal => PI * m / cos(lead_angle),
        ToothPlane::Transverse => PI * m,
    };
    let lead = pitch * starts;
    let thread = spec.thread(lead_angle, radius, pitch)?;
    let (inner, outer) = (radius - m * (1.0 + spec.clearance), radius + m);
    let hole = match spec.worm_bore {
        Some(diameter) => positive(diameter, GearError::BadBore)? / 2.0,
        None => 0.0,
    };
    if hole > 0.0 && hole >= inner - SPECK {
        return Err(GearError::BoreTooLarge { most: 2.0 * inner });
    }
    let long = spec.screw(&thread, pitch, length)?;
    let slab = lathe(&[
        v2(hole, 0.0),
        v2(outer + m, 0.0),
        v2(outer + m, length),
        v2(hole, length),
    ])?;
    let worm = long.intersect(&slab)?;

    let distance = g.pitch + radius;
    let wheel_solid = if spec.throated {
        spec.throat(&g, distance)?
    } else {
        wheel.solid
    };
    let hand = match spec.hand {
        GearHand::Right => 1.0,
        GearHand::Left => -1.0,
    };
    // half way up the wheel, the space beside the tooth on x is here, and a thread has to be there
    // on this side
    let space = spec.wheel_thickness / 2.0 * tan(g.helix) + pitch / 2.0;
    let phase = 180.0 - hand * 360.0 * (space + length / 2.0) / lead;
    let center = v3(distance, 0.0, spec.wheel_thickness / 2.0);
    let place = Affine::turn_z(phase)
        .then(Affine::shift(v3(0.0, 0.0, -length / 2.0)))
        .then(Affine::turn_x(-90.0))
        .then(Affine::shift(center));
    let [approach, recess] = g.rolls();
    let approach = (m / sin(g.angle)).min(approach);
    Ok(WormDrive {
        drive: GearDrive {
            first: wheel_solid,
            second: worm,
            place: Placement::of_rigid(place),
            follow: PartMove::Turn {
                around: Axis {
                    through: center,
                    direction: Direction::Y,
                },
                ratio: -hand * spec.wheel_teeth as f64 / starts,
            },
            tooth: 360.0 / spec.wheel_teeth as f64,
            contact: (approach + recess).max(0.0) / g.base_pitch(),
        },
        wheel: g,
        lead,
        lead_angle: degrees,
        hole,
        radius,
    })
}

impl WormSpec {
    /// The wheel with taller teeth, less a ring around the threads of the worm. The tips are where
    /// they were at half the thickness, and rise with the worm to both faces
    fn throat(&self, g: &GearGeometry, distance: f64) -> Result<Solid, GearError> {
        let m = self.module;
        // the tips of the teeth end where the root of the worm leaves the clearance
        let tube = self.worm_diameter / 2.0 - m;
        if tube <= SPECK {
            return Err(GearError::BadWorm);
        }
        let half = self.wheel_thickness / 2.0;
        let rise = (tube * tube - half * half).max(0.0).sqrt();
        let tall = g.reaching(distance - rise, LEAST_LAND * m)?;
        let blank = tall.wound(
            self.wheel_thickness,
            self.wheel_bore.map(|d| d / 2.0),
            self.tolerance,
        )?;
        let around = torus(
            distance,
            tube,
            RingOptions {
                at: v3(0.0, 0.0, half),
                axis: Direction::Z,
                tolerance: self.tolerance,
            },
        )?;
        Ok(blank.cut(&around)?)
    }
}

impl WormDrive {
    /// The turns of the worm for one turn of the wheel
    pub fn reduction(&self) -> f64 {
        self.drive.follow.ratio().abs()
    }

    /// The worm in two halves that lie on the cut through its axis, and print without support
    ///
    /// Glue or clamp them on a shaft. The hole gets slopes and a narrow flat above the shaft, which
    /// only has to bridge
    pub fn worm_halves(&self) -> Result<[Solid; 2], GearError> {
        let size = self.drive.second.bounds();
        let (reach, length) = (size.high.x.max(size.high.y) + 1.0, size.high.z);
        let mut body = self.drive.second.clone();
        if self.hole > 0.0 {
            let top = self.hole + JOINT_FACET;
            let (corner, flat) = (top / JOINT_SLANT, top * JOINT_EIGHTH);
            // the root circle, which is lower in the middle of a facet
            let wheel = self.wheel.spec();
            let root = self.radius - wheel.module * (1.0 + wheel.clearance);
            if hypot(top, flat) > root - 0.1 {
                let most = 2.0 * ((root - 0.1) / hypot(1.0, JOINT_EIGHTH) - JOINT_FACET);
                return Err(GearError::BoreTooLarge { most });
            }
            for k in [1.0, -1.0] {
                let roof = Loop::polygon(&[
                    v2(-corner, k * corner),
                    v2(-flat, k * top),
                    v2(flat, k * top),
                    v2(corner, k * corner),
                ])?;
                let roof = extrude(&Profile::new(roof)?, length + 2.0, Tolerance::STANDARD)?;
                body = body.cut(&roof.moved(Affine::shift(v3(0.0, 0.0, -1.0)))?)?;
            }
        }
        let keep = block(
            v3(2.0 * reach, reach, length + 2.0),
            BoxPosition::Corner(v3(-reach, 0.0, -1.0)),
        )?;
        let half = |turn: f64| {
            body.moved(Affine::turn_z(turn))?
                .intersect(&keep)?
                .moved(Affine::turn_x(90.0))
        };
        Ok([half(0.0)?, half(180.0)?])
    }
}
