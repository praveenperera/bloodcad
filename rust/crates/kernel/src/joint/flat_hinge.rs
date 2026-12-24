//! A hinge between two flat bars that turn beside each other

use std::f64::consts::PI;

use super::shape::{boxed, every_way, held, raised, round, turn};
use super::size::{
    JOINT_FACET, JOINT_HOLD, JOINT_OPEN, JOINT_WALL, angle_between, joined, lathe, size_between,
    size_from,
};
use super::{Joint, JointError, Moves};
use crate::affine::Affine;
use crate::error::ShapeError;
use crate::path::Loop;
use crate::placement::Placement;
use crate::plane::{Axis, Direction};
use crate::solid::Solid;
use crate::trig::{asin, atan2, sin_cos_degrees};
use crate::vector::{ORIGIN, v2, v3};

/// The sizes of the two bars and their pin
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlatHingeSizes {
    /// Diameter of the pin at its widest, halfway up
    pub pin: f64,
    /// How wide the first bar is where it goes through the socket
    pub neck: f64,
    /// How wide both bars are outside of the socket
    pub width: f64,
    /// How far both bars reach from the axis
    pub reach: f64,
    /// How thick the bars are, and how high the pin is
    pub thickness: f64,
}

/// How far a hinge turns, in degrees of the second bar, counterclockwise from above. At 0 it goes
/// straight on from the first
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlatHingeRange {
    /// The least angle
    pub from: f64,
    /// The greatest angle
    pub to: f64,
    /// The angle at which it prints
    pub at: f64,
}

/// Two flat bars that turn beside each other on the bed, such as the links of a clamp
///
/// All angles are those of the second bar in degrees, counterclockwise from above. At 0 it goes
/// straight on from the first
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlatHingeSpec {
    /// Diameter of the pin at its widest, halfway up
    pub pin: f64,
    /// How wide the first bar is where it goes through the socket. A wide one is stronger, a narrow
    /// one turns farther
    pub neck: f64,
    /// How wide both bars are outside of the socket
    pub width: f64,
    /// How far both bars reach from the axis
    pub reach: f64,
    /// How thick the bars are, and how high the pin is
    pub thickness: f64,
    /// The least angle
    pub from: f64,
    /// The greatest angle
    pub to: f64,
    /// The angle at which it prints
    pub at: f64,
    /// By how much the radius of the pin grows from the faces to halfway up, which holds the bars
    /// level
    pub grip: f64,
    /// The material around the pin
    pub wall: f64,
    /// The least gap between both
    pub clearance: f64,
}

impl FlatHingeSpec {
    /// A grip of 1 mm, a wall of 1.6 mm and a gap of 0.25 mm
    pub fn new(sizes: FlatHingeSizes, range: FlatHingeRange) -> Self {
        Self {
            pin: sizes.pin,
            neck: sizes.neck,
            width: sizes.width,
            reach: sizes.reach,
            thickness: sizes.thickness,
            from: range.from,
            to: range.to,
            at: range.at,
            grip: 1.0,
            wall: 1.6,
            clearance: 0.25,
        }
    }

    /// A flat bar along x that starts `from` the axis
    fn bar(&self, from: f64, width: f64) -> Result<Solid, ShapeError> {
        boxed(
            v3(self.reach - from, width, self.thickness),
            v3(from, -width / 2.0, 0.0),
        )
    }
}

/// A hinge for two flat bars in one plane, which prints in one piece and turns as it comes off the
/// bed
///
/// The axis is z. The first bar lies towards -x and ends in a pin that is widest halfway up. The
/// second one ends in a socket that is open on the side of the first bar, so both stay as thick as
/// one bar. A wider opening lets it turn farther, until the pin would slip out of it. Join your
/// parts to the bars, or put several hinges in a row
pub fn flat_hinge(spec: FlatHingeSpec) -> Result<Joint, JointError> {
    let (c, t, r) = (spec.clearance, spec.thickness, spec.pin / 2.0);
    size_from("clearance", c, JOINT_OPEN)?;
    size_from("wall", spec.wall, JOINT_WALL)?;
    size_from("thickness", t, 2.0 * JOINT_WALL)?;
    // the sides of the pin lean by 45 degrees at most
    size_between("grip", spec.grip, JOINT_HOLD, t / 2.0)?;
    size_from("pin", spec.pin, 2.0 * (spec.grip + JOINT_WALL))?;
    // the gap is as wide as the clearance across the slope
    let lean = 2.0 * spec.grip / t;
    let gap = (c + JOINT_FACET) * (1.0 + lean * lean).sqrt();
    // the pin may sit against one side of the socket, and still has to be held on the other
    joined(spec.grip - 2.0 * gap)?;
    let least = r - spec.grip;
    let outer = r + gap + spec.wall;
    size_between("width", spec.width, 2.0 * JOINT_WALL, 2.0 * outer)?;
    size_between(
        "neck",
        spec.neck,
        2.0 * JOINT_WALL,
        spec.width.min(2.0 * least),
    )?;
    // where the first bar is as wide as the other
    let start = outer + c;
    size_from("reach", spec.reach, start + JOINT_WALL)?;

    let refuse = |name| Err(JointError::BadSize { name });
    let is_turn = |angle: f64| angle.abs() < 180.0;
    if !is_turn(spec.from) {
        return refuse("from");
    }
    if !(is_turn(spec.to) && spec.to > spec.from) {
        return refuse("to");
    }
    if !(spec.from..=spec.to).contains(&spec.at) {
        return refuse("at");
    }
    // farther back, the bars would meet beside the socket
    let half = spec.width / 2.0;
    let back = asin((half + c) / (start * start + half * half).sqrt()) + atan2(half, start);
    let most = 180.0 - back * 180.0 / PI;
    for (name, angle) in [("from", spec.from), ("to", spec.to)] {
        angle_between(name, angle, -most, most)?;
    }

    // the neck comes closest to the opening at the faces, where the socket is narrowest and its
    // facets reach in
    let aside = (spec.neck / 2.0 + c) / (least + gap - JOINT_FACET);
    let beside = asin(aside.min(1.0)) * 180.0 / PI;
    let open = ((spec.to - spec.from) / 2.0 + beside).min(90.0);
    let (aside, ahead) = sin_cos_degrees(open);
    joined(r - (r + gap) * aside)?;
    // how far the pin moves into the opening until both sides of it stop it
    let play = (r + gap) * ahead - (r * r - (r + gap) * (r + gap) * aside * aside).sqrt();

    let pin = lathe(&[
        v2(0.0, 0.0),
        v2(least, 0.0),
        v2(r, t / 2.0),
        v2(least, t),
        v2(0.0, t),
    ])?;
    // both bars lie towards +x until the first one turns to its side
    let first = pin
        .union(&spec.bar(0.0, spec.neck)?)?
        .union(&spec.bar(start, spec.width)?)?
        .moved(Affine::turn_z(180.0))?;
    let eye = round(outer, t, ORIGIN, Direction::Z)?.union(&spec.bar(0.0, spec.width)?)?;
    let around = least + gap;
    let ends = [180.0 - spec.to - beside, 180.0 - spec.from + beside];
    let opening = raised(Loop::sector(start + 1.0, ends[0], ends[1], 0.0)?, t + 2.0)?
        .moved(Affine::shift(v3(0.0, 0.0, -1.0)))?;
    let hole = lathe(&[
        v2(0.0, -1.0),
        v2(around, -1.0),
        v2(around, 0.0),
        v2(r + gap, t / 2.0),
        v2(around, t),
        v2(around, t + 1.0),
        v2(0.0, t + 1.0),
    ])?;
    let second = eye
        .cut(&opening)?
        .cut(&hole)?
        .moved(Affine::turn_z(spec.at))?;

    let up = gap / lean;
    let from_zero = Placement::of_rigid(Affine::turn_z(-spec.at));
    Ok(Joint {
        in_place: true,
        moves: Moves::Free {
            travel: turn(from_zero, Axis::default(), spec.from, spec.to),
            repeats: None,
        },
        holds: held(every_way(), play.max(up) + 0.1),
        ..Joint::of(first, second, Placement::STILL, c)
    })
}
