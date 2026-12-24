//! Bevel gears, whose axes meet

mod side;

use std::f64::consts::PI;

use super::{GearDrive, GearError, check_teeth, positive, radians, refuse_thicker};
use crate::affine::Affine;
use crate::joint::lathe;
use crate::motion::PartMove;
use crate::placement::Placement;
use crate::plane::{Axis, Direction};
use crate::profile::Profile;
use crate::solid::Solid;
use crate::sweep::{Section, loft};
use crate::tolerance::{REACH, SPECK, Tolerance};
use crate::trig::{atan2, cos, sin, sin_cos, tan};
use crate::vector::{v2, v3};
use side::Side;

/// Two bevel gears, whose axes meet
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BevelSpec {
    /// The teeth of the first gear, which turns the second
    pub teeth: usize,
    /// The teeth of the second
    pub mate_teeth: usize,
    /// The pitch diameter in mm for each tooth, at the wide end of the teeth
    pub module: f64,
    /// The length of the teeth in mm along the cone. A third of the way to its tip or less is usual
    pub face: f64,
    /// The angle between the axes in degrees
    pub shaft_angle: f64,
    /// In degrees
    pub pressure_angle: f64,
    /// Makes the teeth of the first gear longer and thicker by this many modules, and those of the
    /// second shorter and thinner. A small first gear loses less of its teeth at the root then
    pub shift: f64,
    /// The extra depth of both roots in modules
    pub clearance: f64,
    /// The millimeters taken off each flank along the pitch circle at the wide end, and less
    /// towards the tip of the cone. The gap on either side of a tooth is twice that. Not below 0
    pub flank_thinning: f64,
    /// The body below the teeth in mm, or two modules. A gear that is less than 45 degrees wide has
    /// none, as it stands on its teeth
    pub base: Option<f64>,
    /// The diameter of the hole in the first gear
    pub bore: Option<f64>,
    /// The diameter of the hole in the second
    pub mate_bore: Option<f64>,
    /// How closely the facets follow the flanks
    pub tolerance: Tolerance,
}

impl BevelSpec {
    /// Axes at a right angle, and teeth at 20 degrees with a root clearance of 0.25 modules and no
    /// play
    pub fn new(teeth: usize, mate_teeth: usize, module: f64, face: f64) -> Self {
        Self {
            teeth,
            mate_teeth,
            module,
            face,
            shaft_angle: 90.0,
            pressure_angle: 20.0,
            shift: 0.0,
            clearance: 0.25,
            flank_thinning: 0.0,
            base: None,
            bore: None,
            mate_bore: None,
            tolerance: Tolerance::STANDARD,
        }
    }
}

/// Two bevel gears with straight teeth that point to the place where the axes meet
///
/// Both stand on their wide end, and all sides lean inwards or hang over by no more than 45 degrees
#[derive(Clone, Debug)]
pub struct BevelGears {
    /// The gears and how they run together
    pub drive: GearDrive,
    /// The angle between axis and pitch cone in degrees, for the first gear and the second
    pub cone_angles: [f64; 2],
    /// Where the axes meet, above the first gear and above the second before it goes to its place,
    /// in mm
    pub apex: [f64; 2],
    /// The diameters in mm at which a hole through the first gear and one through the second would
    /// reach the teeth
    pub widest_bores: [f64; 2],
}

/// Makes two bevel gears that run together
///
/// The flanks are involutes on a sphere, so the gears turn evenly at any ratio. The corners of each
/// gear shape the roots of the other, which leaves room for them without thinner teeth. Few teeth
/// get undercut for that, and `shift` helps
pub fn bevel_gears(spec: BevelSpec) -> Result<BevelGears, GearError> {
    if spec.teeth < 4 || spec.mate_teeth < 4 {
        return Err(GearError::TooFewTeeth);
    }
    let m = positive(spec.module, GearError::BadModule)?;
    check_teeth(
        spec.pressure_angle,
        spec.clearance,
        spec.flank_thinning,
        || {
            if spec.shift.is_finite() {
                Ok(())
            } else {
                Err(GearError::BadShift)
            }
        },
    )?;
    refuse_thicker(spec.flank_thinning)?;
    if !(10.0..=170.0).contains(&spec.shaft_angle) {
        return Err(GearError::BadShaftAngle);
    }
    let (z1, z2) = (spec.teeth as f64, spec.mate_teeth as f64);
    let shaft = radians(spec.shaft_angle);
    let first = atan2(sin(shaft), z2 / z1 + cos(shaft));
    let second = shaft - first;
    // the way along the pitch cone from the wide end to its tip
    let reach = z1 * m / (2.0 * sin(first));
    let face = positive(spec.face, GearError::BadFace)?;
    if face > reach / 2.0 {
        return Err(GearError::BadFace);
    }
    let base = spec.base.unwrap_or(2.0 * m);
    if !(0.0..=REACH).contains(&base) {
        return Err(GearError::BadThickness);
    }

    let a = Side::new(&spec, [z1, z2], first, shaft, reach, 1.0)?;
    let b = Side::new(&spec, [z2, z1], second, shaft, reach, -1.0)?;
    let low = bevel_solid(&spec, &a, spec.teeth, reach, base, spec.bore)?;
    let high = bevel_solid(&spec, &b, spec.mate_teeth, reach, base, spec.mate_bore)?;

    // an even gear has teeth on both sides, so it needs half a tooth to show a space
    let phase = if spec.mate_teeth.is_multiple_of(2) {
        180.0 / z2
    } else {
        0.0
    };
    let turn = Affine::turn_y(-spec.shaft_angle);
    let place = Affine::turn_z(phase)
        .then(Affine::shift(v3(0.0, 0.0, -high.apex)))
        .then(turn)
        .then(Affine::shift(v3(0.0, 0.0, low.apex)));
    let around = Axis {
        through: v3(0.0, 0.0, low.apex),
        direction: Direction::new(turn.vector(v3(0.0, 0.0, 1.0)))?,
    };
    let contact = a.beyond(&b) + b.beyond(&a);
    let degrees = 180.0 / PI;
    Ok(BevelGears {
        drive: GearDrive {
            first: low.solid,
            second: high.solid,
            place: Placement::of_rigid(place),
            follow: PartMove::Turn {
                around,
                ratio: -z1 / z2,
            },
            tooth: 360.0 / z1,
            contact: contact * z1 / (2.0 * PI * sin(a.base)),
        },
        cone_angles: [first * degrees, second * degrees],
        apex: [low.apex, high.apex],
        widest_bores: [low.widest_bore, high.widest_bore],
    })
}

/// A gear that stands on its wide end, and the height of the tip of its cone
struct OnBed {
    solid: Solid,
    apex: f64,
    widest_bore: f64,
}

fn bevel_solid(
    spec: &BevelSpec,
    g: &Side,
    teeth: usize,
    reach: f64,
    base: f64,
    bore: Option<f64>,
) -> Result<OnBed, GearError> {
    let m = spec.module;
    let (s, c) = sin_cos(g.pitch);
    let near = reach - spec.face;
    let (rise, fall) = (tan(g.tip - g.pitch), tan(g.pitch - g.root));
    let is_wide = g.pitch >= PI / 4.0 - 1e-9;
    // the ends of the teeth, a bit beyond the root and the tip, as the way along the pitch cone from
    // its tip and the way out from it. They become radius and depth
    let below = if is_wide { m / 2.0 } else { 0.0 };
    let at = [
        (reach, -reach * fall - below),
        (reach, reach * rise + m),
        (near, near * rise + m),
        (near, -near * fall),
    ]
    .map(|(along, out)| v2(along * s + out * c, along * c - out * s));
    let apex = if is_wide { base + at[0].y } else { at[0].y };
    let hole = match bore {
        Some(diameter) => positive(diameter, GearError::BadBore)? / 2.0,
        None => 0.0,
    };
    // a slim gear has flat ends, which lets it stand on all of its teeth
    let lid = if is_wide {
        at[3].y
    } else {
        (near * c - near * rise * s).min(at[3].y)
    };
    let room = if is_wide {
        at[0].x.min(at[3].x)
    } else {
        lid * tan(g.root)
    };
    if hole > 0.0 && hole >= room - SPECK {
        return Err(GearError::BoreTooLarge { most: 2.0 * room });
    }
    let body = if is_wide {
        let mut corners = vec![v2(hole, 0.0), v2(at[0].x, 0.0)];
        if base > SPECK {
            corners.push(v2(at[0].x, base));
        }
        corners.extend(at[1..].iter().map(|p| v2(p.x, apex - p.y)));
        corners.push(v2(hole, apex - at[3].y));
        corners
    } else {
        let outside = reach * s + 2.0 * (reach * rise + m);
        vec![
            v2(hole, 0.0),
            v2(outside, 0.0),
            v2(outside, apex - lid),
            v2(hole, apex - lid),
        ]
    };
    // the sides of the teeth all go through the tip of the cone, so any level cut has the same shape
    let deepest = apex + 1.0;
    let highest = (near / cos(g.tip - g.pitch) * cos(g.tip)).min(lid) / 2.0;
    let outline = Profile::new(g.outline(teeth, deepest, spec.tolerance)?)?;
    let k = highest / deepest;
    let cone = loft(
        &[
            Section::at_height(outline.clone(), apex - deepest),
            Section {
                profile: outline,
                place: Affine::scale(k, k, 1.0, v3(0.0, 0.0, 0.0)).then(Affine::shift(v3(
                    0.0,
                    0.0,
                    apex - highest,
                ))),
            },
        ],
        spec.tolerance,
    )?;
    Ok(OnBed {
        solid: cone.intersect(&lathe(&body)?)?,
        apex,
        widest_bore: 2.0 * room,
    })
}
