//! Racks, which are straight gears

use std::f64::consts::PI;

use super::{
    Gear, GearDrive, GearError, GearKind, Teeth, ToothPlane, check_teeth, positive, radians,
    refuse_thicker,
};
use crate::affine::Affine;
use crate::error::ShapeErrorKind::{OutOfReach, TooFine};
use crate::motion::PartMove;
use crate::path::Loop;
use crate::placement::Placement;
use crate::plane::Direction;
use crate::primitive::{BoxPosition, block};
use crate::profile::Profile;
use crate::solid::Solid;
use crate::sweep::{Section, extrude, loft};
use crate::tolerance::{MOST_POINTS, REACH, SPECK, Tolerance};
use crate::trig::{cos, sin, tan};
use crate::vector::{v2, v3};

/// The teeth of a rack, a gear that is straight
///
/// It runs with every gear of the same module, pressure angle and lean, whatever its number of
/// teeth and shift
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RackSpec {
    /// Their number, 2 or more
    pub teeth: usize,
    /// The same as that of the gear, as are the next three
    pub module: f64,
    /// How the module and the pressure angle are measured if the teeth lean
    pub plane: ToothPlane,
    /// In degrees
    pub pressure_angle: f64,
    /// How they run along the axis of the gear
    pub lean: Teeth,
    /// The extra depth of the root in modules
    pub clearance: f64,
    /// The millimeters taken off each flank along the rack. Below 0, only a gear that is
    /// thinner by as much meshes with it
    pub flank_thinning: f64,
    /// The material behind the root in mm, or two modules
    pub body: Option<f64>,
}

impl RackSpec {
    /// Straight teeth at 20 degrees with a root clearance of 0.25 modules and no play
    pub fn new(teeth: usize, module: f64) -> Self {
        Self {
            teeth,
            module,
            plane: ToothPlane::Normal,
            pressure_angle: 20.0,
            lean: Teeth::Straight,
            clearance: 0.25,
            flank_thinning: 0.0,
            body: None,
        }
    }

    /// The distance from one tooth to the next in mm
    pub fn tooth_pitch(&self) -> Result<f64, GearError> {
        let flat = PI * positive(self.module, GearError::BadModule)?;
        let helix = self.lean.helix()?;
        Ok(match self.plane {
            ToothPlane::Normal => flat / cos(helix),
            ToothPlane::Transverse => flat,
        })
    }
}

/// A rack along the y axis from y = 0 that stands on z = 0, with teeth that point to -x
///
/// It ends in the middle of a space between two teeth, so racks set end to end go on without a gap.
/// The tips of its teeth are at `x = -module`, and the line at x = 0 rolls on the pitch circle of a
/// gear without shift
#[derive(Clone, Debug)]
pub struct Rack {
    /// The rack
    pub solid: Solid,
    spec: RackSpec,
    helix: f64,
    thickness: f64,
}

impl Rack {
    /// The size that the rack was made from
    pub fn spec(&self) -> RackSpec {
        self.spec
    }
}

/// A rack for gears of this thickness. Up to a lean of 45 degrees, it prints without support
pub fn gear_rack(spec: RackSpec, thickness: f64) -> Result<Rack, GearError> {
    if spec.teeth < 2 {
        return Err(GearError::TooFewTeeth);
    }
    let pitch = spec.tooth_pitch()?;
    let length = pitch * spec.teeth as f64;
    let is_in_reach = length <= REACH;
    if !is_in_reach {
        return Err(OutOfReach.into());
    }
    if spec.teeth > MOST_POINTS / 4 {
        return Err(TooFine.into());
    }
    check_teeth(
        spec.pressure_angle,
        spec.clearance,
        spec.flank_thinning,
        || Ok(()),
    )?;
    positive(thickness, GearError::BadThickness)?;
    let m = spec.module;
    let body = positive(spec.body.unwrap_or(2.0 * m), GearError::BadWall)?;
    let helix = spec.lean.helix()?;
    // leaning teeth are wider in a level cut
    let flat = tan(radians(spec.pressure_angle));
    let slope = match spec.plane {
        ToothPlane::Normal => flat / cos(helix),
        ToothPlane::Transverse => flat,
    };
    let root = m * (1.0 + spec.clearance);
    let half = pitch / 4.0 - spec.flank_thinning;
    let has_tip = half - m * slope > SPECK;
    if !has_tip {
        return Err(GearError::PointedTooth);
    }
    let has_space = half + root * slope < pitch / 2.0 - SPECK;
    if !has_space {
        return Err(GearError::ClosedRoot);
    }

    let turns_back = spec.lean.turns_back();
    let rise = if turns_back {
        thickness / 2.0
    } else {
        thickness
    };
    let drift = rise * tan(helix);
    // leaning teeth move along the rack with the height, so it is made longer and cut to its length
    let more = |drift: f64| {
        if drift > 0.0 {
            (drift / pitch).ceil() + 1.0
        } else {
            0.0
        }
    };
    let (before, after) = (more(drift), more(-drift));
    let is_short = (before + after) * 4.0 <= MOST_POINTS as f64;
    if !is_short {
        return Err(TooFine.into());
    }
    let (from, to) = (-before * pitch, length + after * pitch);
    let mut corners = vec![v2(root + body, from), v2(root + body, to), v2(root, to)];
    for i in 0..spec.teeth + (before + after) as usize {
        let middle = to - (i as f64 + 0.5) * pitch;
        corners.push(v2(root, middle + half + root * slope));
        corners.push(v2(-m, middle + half - m * slope));
        corners.push(v2(-m, middle - half + m * slope));
        corners.push(v2(root, middle - half - root * slope));
    }
    corners.push(v2(root, from));
    let profile = Profile::new(Loop::polygon(&corners)?)?;
    let rack = |solid| Rack {
        solid,
        spec,
        helix,
        thickness,
    };
    if helix == 0.0 {
        return Ok(rack(extrude(&profile, thickness, Tolerance::STANDARD)?));
    }

    let drifted = |along: f64, z: f64| Section {
        profile: profile.clone(),
        place: Affine::shift(v3(0.0, along, z)),
    };
    let sections = if turns_back {
        vec![
            drifted(0.0, 0.0),
            drifted(drift, thickness / 2.0),
            drifted(0.0, thickness),
        ]
    } else {
        vec![drifted(0.0, 0.0), drifted(drift, thickness)]
    };
    let keep = block(
        v3(2.0 * m + root + body, length, thickness + 2.0),
        BoxPosition::Corner(v3(-1.5 * m, 0.0, -1.0)),
    )?;
    Ok(rack(
        loft(&sections, Tolerance::STANDARD)?.intersect(&keep)?,
    ))
}

/// Puts a rack beside a gear, with a space near the middle of the rack around the tooth on the x
/// axis
///
/// The play between the teeth is what both sizes take off with `flank_thinning`. The rack slides
/// along y
pub fn mesh_rack(gear: &Gear, rack: &Rack) -> Result<GearDrive, GearError> {
    let g = &gear.geometry;
    let (a, b) = (g.spec, rack.spec);
    if g.kind == GearKind::Internal {
        return Err(GearError::NoMesh);
    }
    let turns_back = a.lean.turns_back();
    if !g.has_teeth_like(b.module, b.pressure_angle, b.plane)
        || g.helix != rack.helix
        || turns_back != b.lean.turns_back()
    {
        return Err(GearError::Mismatch);
    }
    refuse_thicker(a.flank_thinning + b.flank_thinning)?;
    let thickness = gear.solid.bounds().high.z;
    // the teeth of both turn back at half their height
    if turns_back && (thickness - rack.thickness).abs() > SPECK {
        return Err(GearError::Mismatch);
    }
    let pitch = b.tooth_pitch()?;
    let (sine, tangent) = (sin(g.angle), tan(g.angle));
    let approach = ((1.0 - a.shift) * a.module / sine).min(g.base * (tangent - tan(g.flank_start)));
    let recess = g.base * (tan(g.flank_end) - tangent);
    let middle = (b.teeth / 2) as f64 * pitch;
    Ok(GearDrive {
        first: gear.solid.clone(),
        second: rack.solid.clone(),
        place: Placement::of_rigid(Affine::shift(v3(
            g.pitch + a.shift * a.module,
            -middle,
            0.0,
        ))),
        follow: PartMove::Slide {
            along: Direction::Y,
            ratio: radians(g.pitch),
        },
        tooth: 360.0 / a.count(),
        contact: (approach + recess).max(0.0) / g.base_pitch()
            + g.overlap(rack.thickness.min(thickness)),
    })
}
