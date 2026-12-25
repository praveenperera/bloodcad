//! A plug with lugs that go into a socket and lock when it is turned

use std::f64::consts::PI;

use super::shape::{every_way, flipped, held, slide_in, turn};
use super::size::{
    JOINT_FACET, JOINT_GAP, JOINT_SLANT, JOINT_WALL, angle_between, joined, lathe, size_between,
    size_from,
};
use super::{Joint, JointError};
use crate::affine::Affine;
use crate::error::ShapeError;
use crate::path::Loop;
use crate::placement::Placement;
use crate::plane::{Axis, Direction};
use crate::profile::Profile;
use crate::solid::Solid;
use crate::sweep::revolve;
use crate::tolerance::Tolerance;
use crate::trig::asin;
use crate::vector::{V2, v2};

/// The three sizes of a plug with lugs
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BayonetSizes {
    /// Diameter of the plug without its lugs
    pub diameter: f64,
    /// How far the lugs grip behind the rim of the socket
    pub grip: f64,
    /// How long the plug is above its flange
    pub height: f64,
}

/// A plug with lugs that go into a socket and lock when it is turned
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BayonetSpec {
    /// Diameter of the plug without its lugs
    pub diameter: f64,
    /// How far the lugs grip behind the rim of the socket
    pub grip: f64,
    /// How long the plug is above its flange
    pub height: f64,
    /// How many lugs there are, 2 to 12
    pub lugs: usize,
    /// How far the socket turns to lock, in degrees
    pub turn: f64,
    /// The walls of the socket, its rim over the lugs, the flange and the floor
    pub wall: f64,
    /// The least gap between both
    pub clearance: f64,
}

impl BayonetSpec {
    /// Three lugs that turn by 30 degrees, walls of 2 mm and a gap of 0.25 mm
    pub fn new(sizes: BayonetSizes) -> Self {
        Self {
            diameter: sizes.diameter,
            grip: sizes.grip,
            height: sizes.height,
            lugs: 3,
            turn: 30.0,
            wall: 2.0,
            clearance: 0.25,
        }
    }
}

/// A bayonet joint, such as on a lid or a lens
///
/// The socket goes straight down over the plug and then turns against the clock, seen from above,
/// until the lugs come to the end of their grooves. Nothing but friction keeps it from turning back.
/// Both halves print upright, the socket with its opening up
pub fn bayonet(spec: BayonetSpec) -> Result<Joint, JointError> {
    let (c, wall, r) = (spec.clearance, spec.wall, spec.diameter / 2.0);
    size_from("clearance", c, JOINT_GAP)?;
    size_from("wall", wall, JOINT_WALL)?;
    size_from("diameter", spec.diameter, 5.0)?;
    joined(spec.grip)?;
    let lug = spec.grip + c;
    size_between("grip", spec.grip, 0.0, r / 2.0)?;
    if !(2..=12).contains(&spec.lugs) {
        return Err(JointError::BadCount {
            name: "lugs",
            count: spec.lugs,
            least: 2,
            most: 12,
            is_odd: false,
        });
    }
    angle_between("turn", spec.turn, 5.0, 170.0)?;
    let hole = c + JOINT_FACET;
    // the gap beside a lug, and the wall between one groove and the next, as angles
    let beside = asin(hole / r) * 180.0 / PI;
    let between = asin((JOINT_WALL / r).min(1.0)) * 180.0 / PI;
    let share = 360.0 / spec.lugs as f64;
    let wide = ((share - spec.turn) / 2.0)
        .min(share - spec.turn - 2.0 * beside - between)
        .min(45.0);
    size_from("width of a lug", wide * PI / 180.0 * r, 2.0 * JOINT_WALL)?;

    // heights over the flange. The lower side of a lug leans by 45 degrees, and so does the groove
    // under it
    let land = JOINT_WALL;
    let start = c + wall;
    let top = start + lug + land;
    size_from("height", spec.height, top)?;
    let edge = r + lug + hole + JOINT_GAP + wall;

    let mut first = lathe(&[
        v2(0.0, 0.0),
        v2(edge, 0.0),
        v2(edge, wall),
        v2(r, wall),
        v2(r, wall + spec.height),
        v2(0.0, wall + spec.height),
    ])?;
    let inside = JOINT_WALL / 2.0;
    let tooth = [
        v2(r - inside, wall + start - inside),
        v2(r + lug, wall + start + lug),
        v2(r + lug, wall + top),
        v2(r - inside, wall + top),
    ];
    let lugs = (0..spec.lugs).map(|k| k as f64 * share - wide / 2.0);
    for from in lugs.clone() {
        first = first.union(&sector(&tooth, from, wide)?)?;
    }

    // the socket is made around the locked plug, and then turned over to print
    let floor = wall + spec.height + c;
    let mut second = lathe(&[
        v2(0.0, floor),
        v2(r + hole, floor),
        v2(r + hole, wall + c),
        v2(edge, wall + c),
        v2(edge, floor + wall),
        v2(0.0, floor + wall),
    ])?;
    let under = wall + start - hole * JOINT_SLANT;
    let groove = [
        v2(r, under),
        v2(r + lug + hole, under + lug + hole),
        v2(r + lug + hole, wall + top + c),
        v2(r, wall + top + c),
    ];
    // the way in is a touch wider than the groove, so that no two round walls lie on each other
    let entry = [
        v2(r, wall),
        v2(r + lug + hole + JOINT_GAP, wall),
        v2(r + lug + hole + JOINT_GAP, wall + top + c),
        v2(r, wall + top + c),
    ];
    for from in lugs.map(|from| from - beside) {
        second = second
            .cut(&sector(&entry, from + spec.turn, wide + 2.0 * beside)?)?
            .cut(&sector(&groove, from, wide + beside + spec.turn)?)?;
    }
    let place = flipped(floor + wall);
    let ready = place.then(Placement::of_rigid(Affine::turn_z(-spec.turn)));
    Ok(Joint {
        way_in: vec![
            slide_in(ready, Direction::Z.reversed(), spec.height + wall),
            turn(place, Axis::default(), -spec.turn, 0.0),
        ],
        holds: held(every_way(), 2.0 * c + 0.1),
        ..Joint::of(first, second.moved(place.inverse().map())?, place, c)
    })
}

/// A piece of a ring from the corners of its section, over `wide` degrees
fn sector(section: &[V2], from: f64, wide: f64) -> Result<Solid, ShapeError> {
    let section = Profile::new(Loop::polygon(section)?)?;
    revolve(&section, wide, Tolerance::STANDARD)?.moved(Affine::turn_z(from))
}
