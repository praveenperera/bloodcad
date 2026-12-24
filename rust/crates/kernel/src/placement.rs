//! Places of parts: turns and moves that keep the part as it is

use std::fmt;

use crate::affine::Affine;
use crate::plane::{Axis, Direction, Plane};
use crate::vector::{ORIGIN, V3, v3};

/// Why a map is not a place for a part
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlacementError {
    /// A number that is not finite, or a move beyond [`REACH`](crate::REACH)
    OutOfReach,
    /// The map stretches, shears or mirrors, so the placed part would be another part
    NotRigid,
}

impl fmt::Display for PlacementError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::OutOfReach => "a place is not a number or lies farther than 1 km from the origin",
            Self::NotRigid => "a place stretches, shears or mirrors the part",
        })
    }
}

impl std::error::Error for PlacementError {}

/// A turn followed by a move, so a placed part keeps its size and is not mirrored
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement(Affine);

/// How far the axes of a map may be from square and from length one
const PLACEMENT_SLACK: f64 = 1e-9;

impl TryFrom<Affine> for Placement {
    type Error = PlacementError;

    /// Proves that a map only turns and moves
    fn try_from(map: Affine) -> Result<Self, PlacementError> {
        if !map.columns().iter().all(|c| c.is_in_reach()) {
            return Err(PlacementError::OutOfReach);
        }
        let Affine { x, y, z, .. } = map;
        let bent = (x.cross(y) - z).len().max((y.cross(z) - x).len());
        let long = (x.dot(x) - 1.0).abs().max((y.dot(y) - 1.0).abs());
        if bent <= PLACEMENT_SLACK && long <= PLACEMENT_SLACK {
            Ok(Self(map))
        } else {
            Err(PlacementError::NotRigid)
        }
    }
}

impl Placement {
    /// Leaves a part where it is
    pub const STILL: Self = Self(Affine::IDENTITY);

    /// The place where the x-y plane lies in `plane`, with x along its x direction
    pub fn onto(plane: Plane) -> Self {
        Self(Affine::onto(plane))
    }

    /// Moves without turning. Fails out of reach
    pub fn shift(by: V3) -> Result<Self, PlacementError> {
        Self::try_from(Affine::shift(by))
    }

    /// A map that is known to turn and move only
    pub(crate) fn of_rigid(map: Affine) -> Self {
        Self(map)
    }

    /// The map, for [`Solid::moved`](crate::Solid::moved)
    pub fn map(self) -> Affine {
        self.0
    }

    /// The place of a point of the part
    pub fn point(self, at: V3) -> V3 {
        self.0.point(at)
    }

    /// Where a direction of the part points
    pub fn direction(self, d: Direction) -> Direction {
        d.turned(self.0)
    }

    /// Applies `self` first and then `next`
    #[must_use]
    pub fn then(self, next: Self) -> Self {
        Self(self.0.then(next.0))
    }

    /// Leads back to where the part was
    #[must_use]
    pub fn inverse(self) -> Self {
        let Affine { x, y, z, origin } = self.0;
        // the inverse of a turn has its rows and columns swapped
        let back = Affine {
            x: v3(x.x, y.x, z.x),
            y: v3(x.y, y.y, z.y),
            z: v3(x.z, y.z, z.z),
            origin: ORIGIN,
        };
        Self(Affine {
            origin: ORIGIN - back.vector(origin),
            ..back
        })
    }

    /// The 12 numbers of a 3MF transform: where the x, y and z directions go, and then the move
    pub fn numbers(self) -> [f64; 12] {
        let mut out = [0.0; 12];
        for (three, v) in out.chunks_exact_mut(3).zip(self.0.columns()) {
            three.copy_from_slice(&[v.x, v.y, v.z]);
        }
        out
    }
}

impl Direction {
    /// Where it points after a map that only turns and moves
    pub(crate) fn turned(self, by: Affine) -> Self {
        Self::of_unit(by.vector(self.vector()).unit())
    }
}

impl Axis {
    /// The line after a map that only turns and moves
    pub(crate) fn carried(self, by: Affine) -> Self {
        Self {
            through: by.point(self.through),
            direction: self.direction.turned(by),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plane::PlaneName;
    use crate::test_support::{are_close, is_same_place};

    fn placed(map: Affine) -> Placement {
        Placement::try_from(map).unwrap()
    }

    #[test]
    fn a_placement_turns_moves_and_leads_back() {
        let place = placed(Affine::turn_z(90.0).then(Affine::shift(v3(5.0, 0.0, 1.0))));
        assert_eq!(place.point(v3(2.0, 0.0, 0.0)), v3(5.0, 2.0, 1.0));
        assert_eq!(place.direction(Direction::X).vector(), v3(0.0, 1.0, 0.0));
        let tilt = Affine::turn_x(37.0).then(Affine::shift(v3(-3.0, 8.0, 200.0)));
        let tipped = place.then(placed(tilt));
        for there_and_back in [tipped.then(tipped.inverse()), tipped.inverse().then(tipped)] {
            assert!(is_same_place(there_and_back.map(), Affine::IDENTITY, 1e-13));
        }
        let plane = Plane::named(PlaneName::Yz, 4.0).unwrap();
        assert!(are_close(
            Placement::onto(plane).point(v3(1.0, 2.0, 3.0)),
            v3(7.0, 1.0, 2.0),
            0.0
        ));
    }

    #[test]
    fn a_placement_has_the_numbers_of_a_3mf_transform() {
        let place = placed(Affine::turn_z(90.0).then(Affine::shift(v3(5.0, 6.0, 7.0))));
        let want = [0.0, 1.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 5.0, 6.0, 7.0];
        assert_eq!(place.numbers(), want);
    }

    #[test]
    fn maps_that_change_the_part_are_not_placements() {
        let stretched = Affine::scale(2.0, 1.0, 1.0, ORIGIN);
        let mirrored = Affine::scale(-1.0, 1.0, 1.0, ORIGIN);
        let sheared = Affine {
            y: v3(0.001, 1.0, 0.0),
            ..Affine::IDENTITY
        };
        for map in [stretched, mirrored, sheared] {
            assert_eq!(Placement::try_from(map), Err(PlacementError::NotRigid));
        }
        for by in [v3(0.0, f64::NAN, 0.0), v3(0.0, 0.0, 2e6)] {
            assert_eq!(Placement::shift(by), Err(PlacementError::OutOfReach));
        }
    }
}
