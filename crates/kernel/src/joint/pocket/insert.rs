//! Holes for inserts that a hot iron melts in

use std::sync::Arc;

use super::super::shape::{round, shifted, slide_in};
use super::super::size::{JOINT_FACET, JOINT_GAP, JOINT_WALL, size_between, size_from};
use super::super::{Gives, Joint, JointError, JointForced};
use super::Pocket;
use crate::plane::Direction;
use crate::vector::{ORIGIN, v3};

/// The sizes of an insert from the page of its maker
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InsertSizes {
    /// Diameter over the knurls
    pub diameter: f64,
    /// How long it is
    pub length: f64,
    /// Diameter of the hole, which the maker of the insert gives
    pub hole: f64,
    /// Diameter of the thread inside
    pub thread: f64,
}

/// A brass insert that a hot iron melts into a hole
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InsertSpec {
    /// Diameter over the knurls
    pub diameter: f64,
    /// How long it is
    pub length: f64,
    /// Diameter of the hole, which the maker of the insert gives
    pub hole: f64,
    /// Diameter of the thread inside
    pub thread: f64,
    /// How much deeper the hole is, for the screw and the plastic that is pushed down
    pub spare: f64,
    /// The material around the insert and below its hole
    pub wall: f64,
}

impl InsertSpec {
    /// A hole that is 1 mm deeper than the insert, in walls of 1.6 mm
    pub fn new(sizes: InsertSizes) -> Self {
        Self {
            diameter: sizes.diameter,
            length: sizes.length,
            hole: sizes.hole,
            thread: sizes.thread,
            spare: 1.0,
            wall: 1.6,
        }
    }
}

/// A hole for a heat-set insert, open at the top
///
/// The insert is wider than the hole on purpose and melts its way in, so the two overlap in place.
/// [`Joint::forced`] is the block once it is melted
pub fn insert_pocket(spec: InsertSpec) -> Result<Pocket, JointError> {
    size_from("diameter", spec.diameter, 1.0)?;
    size_from("length", spec.length, JOINT_WALL)?;
    size_from("wall", spec.wall, JOINT_WALL)?;
    size_from("spare", spec.spare, 0.0)?;
    size_between("thread", spec.thread, 0.5, spec.diameter - 0.4)?;
    // without an overlap, nothing melts and nothing holds
    size_between("hole", spec.hole, spec.thread, spec.diameter - 0.1)?;
    let (deep, r) = (spec.length + spec.spare, spec.diameter / 2.0);
    let top = deep + spec.wall;
    let upright = |radius, height, z| round(radius, height, v3(0.0, 0.0, z), Direction::Z);
    let block = round(r + spec.wall, top, ORIGIN, Direction::Z)?;
    let cutter = upright(spec.hole / 2.0 + JOINT_FACET, deep + 1.0, spec.wall)?;
    let insert =
        upright(r, spec.length, 0.0)?.cut(&upright(spec.thread / 2.0, spec.length + 2.0, -1.0)?)?;
    let melted = block.cut(&upright(
        r + JOINT_GAP + JOINT_FACET,
        spec.length + 1.0,
        top - spec.length - JOINT_GAP,
    )?)?;
    let place = shifted(0.0, 0.0, top - spec.length);
    let still = Joint::of(block.cut(&cutter)?, insert, place, 0.0);
    Ok(Pocket {
        joint: Joint {
            way_in: vec![slide_in(place, Direction::Z.reversed(), spec.length + 1.0)],
            gives: Gives::Melts(JointForced {
                first: Arc::new(melted),
                second: Arc::clone(&still.second),
            }),
            ..still
        },
        cutter,
    })
}
