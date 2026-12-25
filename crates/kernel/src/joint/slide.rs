//! Joints whose halves slide along each other

use std::sync::Arc;

use super::shape::{bar, boxed, flipped, held, round, shifted, slide, slide_in};
use super::size::{JOINT_GAP, JOINT_HOLD, JOINT_OPEN, JOINT_SLANT, JOINT_WALL, joined, size_from};
use super::{Joint, JointError, JointExtra, Kept, Moves};
use crate::error::ShapeError;
use crate::path::Loop;
use crate::placement::Placement;
use crate::plane::Direction;
use crate::vector::{v2, v3};

/// The three sizes of a rail
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DovetailSizes {
    /// How long the rail is
    pub length: f64,
    /// How wide the rail is where it stands on its plate, which is its narrowest place
    pub neck: f64,
    /// How high the rail is
    pub height: f64,
}

/// A rail with sides that lean out, and a slider around it
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DovetailSpec {
    /// How long the rail is
    pub length: f64,
    /// How wide the rail is where it stands on its plate, which is its narrowest place
    pub neck: f64,
    /// How high the rail is. It leans out by 45 degrees, so it is wider by this much on both sides
    /// at the top
    pub height: f64,
    /// The thickness of the plates and of the walls around the slot
    pub wall: f64,
    /// The least gap between both
    pub clearance: f64,
}

impl DovetailSpec {
    /// Walls of 2 mm and a gap of 0.2 mm
    pub fn new(sizes: DovetailSizes) -> Self {
        Self {
            length: sizes.length,
            neck: sizes.neck,
            height: sizes.height,
            wall: 2.0,
            clearance: 0.2,
        }
    }
}

/// The five ways that a slide along +x leaves closed
fn beside() -> [Direction; 5] {
    let [y, z] = [Direction::Y, Direction::Z];
    [Direction::X.reversed(), y, y.reversed(), z, z.reversed()]
}

/// A sliding dovetail along x, whose slider stops at one end
///
/// Rail and slider print flat, the slider with its slot up. It slides off towards +x
pub fn dovetail(spec: DovetailSpec) -> Result<Joint, JointError> {
    let (c, wall, high) = (spec.clearance, spec.wall, spec.height);
    size_from("clearance", c, JOINT_GAP)?;
    size_from("wall", wall, JOINT_WALL)?;
    size_from("neck", spec.neck, JOINT_WALL)?;
    size_from("height", high, JOINT_WALL)?;
    size_from("length", spec.length, 2.0 * JOINT_WALL)?;
    // the slot is wider by the gap across its slopes, and the slider floats above the plate by the
    // gap
    let neck = spec.neck / 2.0;
    let mouth = neck + c + c * JOINT_SLANT;
    joined(neck + high - mouth)?;
    let half = mouth + high + wall;
    let whole = spec.length + c + wall;

    let rail = Loop::polygon(&[
        v2(-half, 0.0),
        v2(half, 0.0),
        v2(half, wall),
        v2(neck, wall),
        v2(neck + high, wall + high),
        v2(-neck - high, wall + high),
        v2(-neck, wall),
        v2(-half, wall),
    ])?;
    let plate = Loop::polygon(&[
        v2(-half, 0.0),
        v2(half, 0.0),
        v2(half, wall),
        v2(-half, wall),
    ])?;
    let first = bar(rail, 0.0, spec.length)?.union(&bar(plate, spec.length / 2.0, whole)?)?;

    let top = wall + high;
    let slot = Loop::polygon(&[
        v2(-mouth - high, wall),
        v2(mouth + high, wall),
        v2(mouth, top),
        v2(mouth, top + 1.0),
        v2(-mouth, top + 1.0),
        v2(-mouth, top),
    ])?;
    let second = boxed(v3(whole, 2.0 * half, top), v3(0.0, -half, 0.0))?.cut(&bar(
        slot,
        -1.0,
        spec.length + c,
    )?)?;
    let place = flipped(wall + c + top);
    Ok(Joint {
        way_in: vec![slide_in(place, Direction::X.reversed(), whole + 1.0)],
        moves: Moves::Free {
            travel: slide(place, Direction::X, 0.0, spec.length),
            repeats: None,
        },
        holds: held(beside(), 2.0 * c + 0.05),
        ..Joint::of(first, second, place, c)
    })
}

/// The three sizes of a bolt
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoltLatchSizes {
    /// How far the bolt comes out
    pub travel: f64,
    /// How wide the bolt is where it comes out, without the ridges on its sides
    pub width: f64,
    /// How high housing, bolt and keeper are
    pub height: f64,
}

/// A bolt that slides in a housing, and a keeper that it slides into
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoltLatchSpec {
    /// How far the bolt comes out
    pub travel: f64,
    /// How wide the bolt is where it comes out, without the ridges on its sides
    pub width: f64,
    /// How high housing, bolt and keeper are
    pub height: f64,
    /// The gap between housing and keeper, such as between a door and its frame
    pub apart: f64,
    /// The walls around the bolt
    pub wall: f64,
    /// The least gap between bolt and housing
    pub clearance: f64,
}

impl BoltLatchSpec {
    /// Walls of 2 mm, a gap of 0.25 mm around the bolt, and 1 mm between housing and keeper
    pub fn new(sizes: BoltLatchSizes) -> Self {
        Self {
            travel: sizes.travel,
            width: sizes.width,
            height: sizes.height,
            apart: 1.0,
            wall: 2.0,
            clearance: 0.25,
        }
    }
}

/// The ridge along the middle of both sides of a bolt, which keeps it in its slot
#[derive(Clone, Copy)]
struct Ridge {
    high: f64,
    out: f64,
}

impl Ridge {
    /// The section of a bar with ridges for half its width
    fn bar(self, half: f64) -> Result<Loop, ShapeError> {
        self.section(half, 0.0, 0.0)
    }

    /// The section of the slot that keeps `gap` around such a bar. It goes on past the bar above and
    /// below, so that a cut goes through
    fn slot(self, half: f64, gap: f64) -> Result<Loop, ShapeError> {
        self.section(half, gap, 1.0)
    }

    fn section(self, half: f64, gap: f64, past: f64) -> Result<Loop, ShapeError> {
        let (middle, side) = (self.high / 2.0, half + gap);
        let tip = half + self.out + gap * JOINT_SLANT;
        let rise = tip - side;
        let (low, top) = (-past, self.high + past);
        Loop::polygon(&[
            v2(side, low),
            v2(side, middle - rise),
            v2(tip, middle),
            v2(side, middle + rise),
            v2(side, top),
            v2(-side, top),
            v2(-side, middle + rise),
            v2(-tip, middle),
            v2(-side, middle - rise),
            v2(-side, low),
        ])
    }
}

/// A sliding bolt latch that prints in place
///
/// The first half is the housing, the second one the bolt with its knob, and [`Joint::extra`] the
/// keeper for the other side of the door. The bolt moves along x. Ridges on both sides keep it in
/// the housing, and nothing hangs over. It has no spring
pub fn bolt_latch(spec: BoltLatchSpec) -> Result<Joint, JointError> {
    let (c, wall) = (spec.clearance, spec.wall);
    size_from("clearance", c, JOINT_OPEN)?;
    size_from("wall", wall, JOINT_WALL)?;
    size_from("width", spec.width, 2.0 * JOINT_WALL)?;
    size_from("apart", spec.apart, 0.0)?;
    // this much stays engaged when the bolt leans to one side
    let ridge = Ridge {
        high: spec.height,
        out: 2.0 * JOINT_HOLD + 3.0 * c,
    };
    size_from("height", spec.height, 2.0 * (ridge.out + c) + JOINT_WALL)?;
    size_from("travel", spec.travel, spec.apart + 2.0 * JOINT_WALL)?;
    let neck = spec.width / 2.0;
    let body = neck + ridge.out;
    let guide = 2.0 * wall;
    let long = spec.travel.max(2.0 * body);
    let shoulder = wall + long + spec.travel + 2.0 * c;
    let front = shoulder + guide;
    let side = body + ridge.out + c * JOINT_SLANT + wall;

    let first = boxed(v3(front, 2.0 * side, spec.height), v3(0.0, -side, 0.0))?
        .cut(&bar(ridge.slot(body, c)?, wall, shoulder)?)?
        .cut(&bar(ridge.slot(neck, c)?, shoulder - 1.0, front + 1.0)?)?;

    let start = wall + c;
    let middle = start + long / 2.0;
    let knob = round(
        body.min(long / 2.0) * 0.8,
        spec.height / 2.0 + 4.0,
        v3(middle, 0.0, spec.height / 2.0),
        Direction::Z,
    )?;
    let second = bar(ridge.bar(body)?, start, start + long)?
        .union(&bar(ridge.bar(neck)?, middle, front)?)?
        .union(&knob)?;

    let deep = spec.travel - spec.apart + c;
    let keeper = boxed(
        v3(deep + wall, 2.0 * side, spec.height),
        v3(0.0, -side, 0.0),
    )?
    .cut(&bar(ridge.slot(neck, c)?, -1.0, deep)?)?;
    let place = Placement::STILL;
    Ok(Joint {
        in_place: true,
        extra: Some(JointExtra {
            solid: Arc::new(keeper),
            place: shifted(front + spec.apart, 0.0, 0.0),
            way_in: None,
            kept: Kept::Unproven,
        }),
        moves: Moves::Free {
            travel: slide(place, Direction::X, 0.0, spec.travel),
            repeats: None,
        },
        holds: held(beside(), 2.0 * c + 0.05),
        ..Joint::of(first, second, place, c)
    })
}
