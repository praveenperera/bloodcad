//! Sections, places and ways that many joints are made of

use super::size::{JOINT_EIGHTH, JOINT_SLANT};
use super::{JointHold, JointTravel};
use crate::affine::Affine;
use crate::error::ShapeError;
use crate::motion::PartMove;
use crate::path::{Loop, Path};
use crate::placement::Placement;
use crate::plane::{Axis, Direction, Plane};
use crate::primitive::{BoxPosition, RoundOptions, block, cylinder};
use crate::profile::Profile;
use crate::solid::Solid;
use crate::sweep::extrude;
use crate::tolerance::Tolerance;
use crate::vector::{V2, V3, v2, v3};

/// A box by its size and its lowest corner
pub(super) fn boxed(size: V3, corner: V3) -> Result<Solid, ShapeError> {
    block(size, BoxPosition::Corner(corner))
}

/// A cylinder that stands on `at` and rises along an axis
pub(super) fn round(
    radius: f64,
    height: f64,
    at: V3,
    axis: Direction,
) -> Result<Solid, ShapeError> {
    let there = RoundOptions {
        at,
        axis,
        ..RoundOptions::default()
    };
    cylinder(radius, height, there)
}

/// A drawing pulled up from z = 0
pub(super) fn raised(outline: Loop, height: f64) -> Result<Solid, ShapeError> {
    extrude(&Profile::new(outline)?, height, Tolerance::STANDARD)
}

/// A solid along x, whose section is drawn as seen from +x with y to the right and z up
pub(super) fn bar(section: Loop, from: f64, to: f64) -> Result<Solid, ShapeError> {
    let side = Plane::new(v3(from, 0.0, 0.0), Direction::Y, Direction::X)?;
    raised(section, to - from)?.moved(Affine::onto(side))
}

/// The section of a level round hole that prints without support: two slopes and a flat above replace
/// the part of the circle that would hang over. The corners of the flat are `radius` / cos 22.5
/// degrees from the middle
pub(super) fn level_hole(middle: V2, radius: f64) -> Result<Loop, ShapeError> {
    let V2 { x: y, y: z } = middle;
    let (flat, slope) = (radius * JOINT_EIGHTH, radius / JOINT_SLANT);
    let mut p = Path::start(v2(y + flat, z + radius))?;
    p.line_to(v2(y - flat, z + radius))?
        .line_to(v2(y - slope, z + slope))?
        .arc_through(v2(y, z - radius), v2(y + slope, z + slope))?;
    p.close()
}

/// Moves a part without turning it
pub(super) fn shifted(x: f64, y: f64, z: f64) -> Placement {
    Placement::of_rigid(Affine::shift(v3(x, y, z)))
}

/// Turns the second half upside down, with its lower side at `top`
pub(super) fn flipped(top: f64) -> Placement {
    Placement::of_rigid(Affine::turn_x(180.0).then(Affine::shift(v3(0.0, 0.0, top))))
}

/// A slide of the second half that ends at its place
pub(super) fn slide_in(place: Placement, along: Direction, far: f64) -> JointTravel {
    slide(place, along, -far, 0.0)
}

pub(super) fn slide(place: Placement, along: Direction, from: f64, to: f64) -> JointTravel {
    JointTravel {
        place,
        from,
        to,
        moves: vec![PartMove::Slide { along, ratio: 1.0 }],
    }
}

/// A turn by the degrees of the drive
pub(super) fn turn(place: Placement, around: Axis, from: f64, to: f64) -> JointTravel {
    JointTravel {
        place,
        from,
        to,
        moves: vec![PartMove::Turn { around, ratio: 1.0 }],
    }
}

/// The six ways along the axes
pub(super) fn every_way() -> [Direction; 6] {
    let [x, y, z] = [Direction::X, Direction::Y, Direction::Z];
    [x, x.reversed(), y, y.reversed(), z, z.reversed()]
}

/// The second half is held along each of the ways, and moves by less than `play` until then
pub(super) fn held(ways: impl IntoIterator<Item = Direction>, play: f64) -> Vec<JointHold> {
    let holds = ways.into_iter().map(|along| JointHold { along, play });
    holds.collect()
}
