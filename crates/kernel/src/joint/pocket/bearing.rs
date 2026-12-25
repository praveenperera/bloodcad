//! Seats for ball bearings

use std::sync::Arc;

use super::super::shape::{boxed, held, round, shifted, slide, slide_in, turn};
use super::super::size::{
    JOINT_FACET, JOINT_GAP, JOINT_OPEN, JOINT_WALL, lathe, size_between, size_from,
};
use super::super::{Joint, JointError, JointExtra, Kept, Moves};
use super::Pocket;
use crate::affine::Affine;
use crate::error::ShapeError;
use crate::placement::Placement;
use crate::plane::{Axis, Direction};
use crate::solid::Solid;
use crate::vector::{ORIGIN, v2, v3};

/// A ball bearing, by the sizes from its data sheet, and its seat
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BearingSpec {
    /// Diameter of the shaft
    pub bore: f64,
    /// Diameter of the outer ring
    pub outer: f64,
    /// How wide it is along the shaft
    pub width: f64,
    /// The material around the bearing and beside it
    pub wall: f64,
    /// The gap around the outer ring. A tight one needs a light push
    pub clearance: f64,
    /// Diameter of the hole for the shaft next to the bearing. By default, a ledge covers a quarter
    /// of the way from the outer ring to the shaft. A narrower hole rubs on the inner ring if it
    /// covers that
    pub hole: Option<f64>,
    /// The shaft ends in the bearing, so one side stays closed: the floor of a [`bearing_seat`], and
    /// the side at +y of a [`split_bearing_seat`]. A recess of 0.5 mm, as wide as `hole`, keeps the
    /// inner ring free there
    pub closed: bool,
}

/// How deep the recess in a closed side is
const RECESS: f64 = 0.5;

impl BearingSpec {
    /// The bearing 608, as in a skateboard: 8 x 22 x 7 mm
    pub const B608: Self = Self::new(8.0, 22.0, 7.0);
    /// The bearing 623: 3 x 10 x 4 mm
    pub const B623: Self = Self::new(3.0, 10.0, 4.0);
    /// The bearing 625: 5 x 16 x 5 mm
    pub const B625: Self = Self::new(5.0, 16.0, 5.0);

    /// A bearing in walls of 2.4 mm with a gap of 0.1 mm, by its bore, its outer diameter and its
    /// width, which is the order of all tables
    pub const fn new(bore: f64, outer: f64, width: f64) -> Self {
        Self {
            bore,
            outer,
            width,
            wall: 2.4,
            clearance: 0.1,
            hole: None,
            closed: false,
        }
    }

    /// Refuses sizes that make no seat, and gives the radius of the hole beside the bearing
    fn ledge(&self) -> Result<f64, JointError> {
        size_from("clearance", self.clearance, JOINT_GAP)?;
        let recess = if self.closed { RECESS } else { 0.0 };
        size_from("wall", self.wall, JOINT_WALL + recess)?;
        size_from("bore", self.bore, 1.0)?;
        size_from("outer", self.outer, self.bore + 8.0 * JOINT_WALL / 2.0)?;
        size_from("width", self.width, JOINT_WALL)?;
        let Some(hole) = self.hole else {
            return Ok(self.outer / 2.0 - (self.outer - self.bore) / 8.0);
        };
        let least = self.bore + 2.0 * JOINT_OPEN;
        size_between("hole", hole, least, self.outer - 2.0 * JOINT_WALL)?;
        Ok(hole / 2.0)
    }

    /// The bearing itself, lying on z = 0
    fn ring(&self) -> Result<Solid, ShapeError> {
        let z = Direction::Z;
        let hole = round(self.bore / 2.0, self.width + 2.0, v3(0.0, 0.0, -1.0), z)?;
        round(self.outer / 2.0, self.width, ORIGIN, z)?.cut(&hole)
    }

    /// The bearing in its seat, which looks the same after each of its facets
    fn turns(place: Placement, around: Axis) -> Moves {
        Moves::Free {
            travel: turn(place, around, 0.0, 360.0),
            repeats: Some(8.0),
        }
    }
}

/// A seat for a ball bearing, open at the top
///
/// A ledge carries the outer ring, so that the inner ring turns freely over the hole. Something else
/// has to hold the bearing down
pub fn bearing_seat(spec: BearingSpec) -> Result<Pocket, JointError> {
    let (c, wall, r) = (spec.clearance, spec.wall, spec.outer / 2.0);
    let ledge = spec.ledge()?;
    let top = wall + c + spec.width;
    let lead = wall / 4.0;
    let hole = r + c + JOINT_FACET;
    let start = if spec.closed { wall - RECESS } else { -1.0 };
    // a small slope at the top finds the way in
    let cutter = lathe(&[
        v2(0.0, start),
        v2(ledge, start),
        v2(ledge, wall),
        v2(hole, wall),
        v2(hole, top - lead),
        v2(hole + lead + 1.0, top + 1.0),
        v2(0.0, top + 1.0),
    ])?;
    let first = round(hole + wall, top, ORIGIN, Direction::Z)?.cut(&cutter)?;
    let place = shifted(0.0, 0.0, wall + c);
    let [x, y, down] = [Direction::X, Direction::Y, Direction::Z.reversed()];
    Ok(Pocket {
        joint: Joint {
            way_in: vec![slide_in(place, down, spec.width + 1.0)],
            moves: BearingSpec::turns(place, Axis::default()),
            holds: held([x, x.reversed(), y, y.reversed(), down], 2.0 * c + 0.05),
            ..Joint::of(first, spec.ring()?, place, c)
        },
        cutter,
    })
}

/// A seat for a ball bearing in a housing that comes apart along the shaft
///
/// The shaft lies level, along y, in the plane where both halves meet. The bearing goes into the
/// first half from above. The other half of the housing is [`Joint::extra`], which has the same
/// shape and turns over to close the seat. Screws have to keep both together. A ledge on each side
/// holds the bearing along the shaft
///
/// [`Pocket::cutter`] is the whole seat, with half of it in each half of the housing. Its holes reach
/// `wall` and 1 mm more to each side of the bearing, whose middle is halfway along the first half and
/// at its top
pub fn split_bearing_seat(spec: BearingSpec) -> Result<Pocket, JointError> {
    let (c, wall, r) = (spec.clearance, spec.wall, spec.outer / 2.0);
    let ledge = spec.ledge()?;
    let hole = r + c + JOINT_FACET;
    let (near, far) = (wall, wall + spec.width + 2.0 * c);
    let (half, long, top) = (hole + wall, far + wall, wall + hole);
    let end = if spec.closed {
        far + RECESS
    } else {
        long + 1.0
    };
    // the bearing and its seat stand on z first, and then lie along y at the height of the split
    let level = Affine::turn_x(-90.0).then(Affine::shift(v3(0.0, 0.0, top)));
    let cutter = lathe(&[
        v2(0.0, -1.0),
        v2(ledge, -1.0),
        v2(ledge, near),
        v2(hole, near),
        v2(hole, far),
        v2(ledge, far),
        v2(ledge, end),
        v2(0.0, end),
    ])?
    .moved(level)?;
    let first = boxed(v3(2.0 * half, long, top), v3(-half, 0.0, 0.0))?.cut(&cutter)?;
    let place = Placement::of_rigid(Affine::shift(v3(0.0, 0.0, near + c)).then(level));
    let over =
        Placement::of_rigid(Affine::turn_y(180.0).then(Affine::shift(v3(0.0, 0.0, 2.0 * top))));
    let [x, y, z] = [Direction::X, Direction::Y, Direction::Z];
    let down = z.reversed();
    let shaft = Axis {
        through: v3(0.0, 0.0, top),
        direction: y,
    };
    let still = Joint::of(first, spec.ring()?, place, c);
    Ok(Pocket {
        joint: Joint {
            way_in: vec![slide_in(place, down, r + 1.0)],
            extra: Some(JointExtra {
                solid: Arc::clone(&still.first),
                place: over,
                // both halves touch in the end, so the check stops when only the clearance is left
                // between them
                way_in: Some(slide(over, down, -(r + 1.0), -c)),
                kept: Kept::Unproven,
            }),
            moves: BearingSpec::turns(place, shaft),
            holds: held([x, x.reversed(), y, y.reversed(), z, down], 2.0 * c + 0.05),
            ..still
        },
        cutter,
    })
}
