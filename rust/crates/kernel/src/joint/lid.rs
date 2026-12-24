//! A lid that screws onto a neck

use std::f64::consts::TAU;

use super::shape::{every_way, flipped, held};
use super::size::{JOINT_FACET, JOINT_GAP, JOINT_WALL, joined, lathe, size_between, size_from};
use super::{Joint, JointError, JointTravel};
use crate::affine::Affine;
use crate::motion::screw_moves;
use crate::plane::Axis;
use crate::sweep::{ThreadOptions, ThreadSize, thread_cutter, threaded_rod};
use crate::tolerance::{SPECK, Tolerance};
use crate::vector::{v2, v3};
use crate::wire::Hand;

/// The flat at the crest of the thread, as a share of the pitch
const CREST: f64 = 0.125;
/// The flat at the bottom of its groove, as a share of the pitch
const ROOT: f64 = 0.25;

/// The two sizes of a lid that screws onto a neck
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrewLidSizes {
    /// Diameter of the neck across the crests of its thread
    pub diameter: f64,
    /// How long the neck is above its flange, all of it with a thread
    pub height: f64,
}

/// A lid that screws onto a neck
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrewLidSpec {
    /// Diameter of the neck across the crests of its thread
    pub diameter: f64,
    /// How long the neck is above its flange, all of it with a thread
    pub height: f64,
    /// How far the thread goes up in one turn, up to half the diameter
    pub pitch: f64,
    /// The walls of the neck behind the thread and of the lid, the flange and the floor of the lid
    pub wall: f64,
    /// The gap between the flanks
    pub clearance: f64,
    /// The way that the lid turns to close. A left one closes against the clock, as on the left side
    /// of a fan
    pub hand: Hand,
}

impl ScrewLidSpec {
    /// A right thread with a pitch of 3 mm, walls of 1.6 mm and a gap of 0.25 mm
    pub fn new(sizes: ScrewLidSizes) -> Self {
        Self {
            diameter: sizes.diameter,
            height: sizes.height,
            pitch: 3.0,
            wall: 1.6,
            clearance: 0.25,
            hand: Hand::Right,
        }
    }
}

/// The neck of a jar and its lid, with a thread that prints
///
/// The flanks lean by 45 degrees, so both halves print upright without support, the lid with its
/// opening up. The neck is an open tube on a flange, to join to your own box. The gap between the
/// flanks is also how far above the flange the lid stops, and friction alone keeps it from turning
/// back
pub fn screw_lid(spec: ScrewLidSpec) -> Result<Joint, JointError> {
    let (wall, pitch) = (spec.wall, spec.pitch);
    let outside = spec.diameter / 2.0;
    size_from("clearance", spec.clearance, JOINT_GAP)?;
    // the Booleans may move a point of each half by a speck, and the gap that was asked for has to
    // be there afterwards
    let c = spec.clearance + 2.0 * SPECK;
    size_from("wall", wall, JOINT_WALL)?;
    // a finer thread is lost in the lines of the nozzle
    size_from("pitch", pitch, 1.5)?;
    size_from("diameter", spec.diameter, 0.0)?;
    // friction could not keep a steeper thread from turning back
    size_between("pitch", pitch, 0.0, outside)?;
    let depth = (1.0 - CREST - ROOT) / 2.0 * pitch;
    // a gap across a slope of 45 degrees is longer along the radius, and more so as the thread also
    // climbs around the axis, most of all at the root
    let inner = outside - depth;
    let climb = pitch / (TAU * inner);
    // facets take a little of the gap. Those of a flank go straight from the root of one step to the
    // crest of the next, which is off the winding surface as both are not equally long
    let step = pitch / Tolerance::STANDARD.facets(outside, TAU) as f64;
    let gap = (c + JOINT_FACET) * (2.0 + climb * climb).sqrt() + step * depth / (4.0 * inner);
    joined(depth - gap)?;
    // less than one and a half turns would let the lid tilt
    size_from("height", spec.height, (1.5 * pitch).max(2.0 * depth + 0.1))?;
    let (neck, nut) = ((spec.diameter - gap) / 2.0, (spec.diameter + gap) / 2.0);
    let hole = neck - depth - wall;
    size_from("opening of the neck", 2.0 * hole, 2.0)?;
    let edge = nut + JOINT_FACET + wall;
    let size = ThreadSize {
        diameter: spec.diameter,
        pitch,
        length: spec.height,
        clearance: gap,
    };
    let options = ThreadOptions {
        crest: CREST,
        root: ROOT,
        depth: Some(depth),
        hand: spec.hand,
        ..ThreadOptions::default()
    };

    let up = |z: f64| Affine::shift(v3(0.0, 0.0, z));
    let rod = threaded_rod(size, &options)?.moved(up(wall))?;
    // reaches into the thread a little, so that both share more than a face
    let flange = lathe(&[
        v2(0.0, 0.0),
        v2(edge, 0.0),
        v2(edge, wall),
        v2(neck - depth, wall),
        v2(neck - depth, wall + depth),
        v2(0.0, wall + depth),
    ])?;
    let opening = lathe(&[
        v2(0.0, -1.0),
        v2(hole, -1.0),
        v2(hole, spec.height + wall + 1.0),
        v2(0.0, spec.height + wall + 1.0),
    ])?;
    let first = flange.union(&rod)?.cut(&opening)?;

    // the lid is made around the neck, and then turned over to print
    let (rim, top) = (wall + c, wall + c + spec.height + wall);
    let hand = match spec.hand {
        Hand::Right => 1.0,
        Hand::Left => -1.0,
    };
    // the thread of the lid starts higher, and has to go on where that of the neck is by then
    let past = 0.01 * pitch;
    let ahead = hand * 360.0 * (c - past) / pitch;
    // both ends of the hole open by 45 degrees. The cones go on into the core of the thread by more
    // than its facets are off a round one, as the flat end of a cone would otherwise leave thin
    // ledges beside it that nothing holds up
    let deep = depth + 2.0 * JOINT_FACET;
    let mouth = lathe(&[
        v2(0.0, -past),
        v2(nut + past, -past),
        v2(nut - deep, deep),
        v2(0.0, deep),
    ])?;
    // stops at the floor of the lid
    let far = lathe(&[
        v2(0.0, spec.height - deep),
        v2(nut - deep, spec.height - deep),
        v2(nut, spec.height),
        v2(0.0, spec.height),
    ])?;
    let ends = lathe(&[
        v2(0.0, -2.0 * past),
        v2(edge + pitch, -2.0 * past),
        v2(edge + pitch, spec.height),
        v2(0.0, spec.height),
    ])?;
    let straight = ThreadOptions {
        lead_in: false,
        ..options
    };
    let tool = thread_cutter(size, &straight)?
        .intersect(&ends)?
        .union(&mouth)?
        .union(&far)?
        .moved(Affine::turn_z(ahead).then(up(rim)))?;
    let second = lathe(&[v2(0.0, rim), v2(edge, rim), v2(edge, top), v2(0.0, top)])?.cut(&tool)?;
    let place = flipped(top);
    Ok(Joint {
        way_in: vec![JointTravel {
            place,
            from: hand * 360.0 * (spec.height + 2.0 * spec.clearance) / pitch,
            to: 0.0,
            moves: screw_moves(Axis::default(), hand * pitch).to_vec(),
        }],
        holds: held(every_way(), 2.0 * spec.clearance + 0.1),
        ..Joint::of(
            first,
            second.moved(place.inverse().map())?,
            place,
            spec.clearance,
        )
    })
}
