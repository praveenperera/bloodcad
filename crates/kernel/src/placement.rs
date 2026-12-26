//! Where a part goes: a turn and a move, which leave its shape as it is

use std::error::Error;
use std::fmt;

use crate::affine::Affine;
use crate::plane::{Axis, Direction, Plane};
use crate::vector::{ORIGIN, V3, v3};

/// How far the axes of a map may be from square and from length one
const SLACK: f64 = 1e-9;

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
            Self::OutOfReach => "a placement may not move a part so far",
            Self::NotRigid => "a placement may only turn and move a part",
        })
    }
}

impl Error for PlacementError {}

/// A turn followed by a move, so a placed part keeps its size and is not mirrored
///
/// Build the map with [`Affine`], such as `Affine::turn_z(90.0).then(Affine::shift(v))`
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement(Affine);

impl Default for Placement {
    fn default() -> Self {
        Self::STILL
    }
}

impl Placement {
    /// Leaves a part where it is
    pub const STILL: Self = Self(Affine::IDENTITY);

    /// Proves that a map only turns and moves
    pub fn new(map: Affine) -> Result<Self, PlacementError> {
        let Affine { x, y, z, origin } = map;
        if ![x, y, z, origin].into_iter().all(V3::is_in_reach) {
            return Err(PlacementError::OutOfReach);
        }
        let bent = (x.cross(y) - z).len().max((y.cross(z) - x).len());
        let long = (x.dot(x) - 1.0).abs().max((y.dot(y) - 1.0).abs());
        if bent <= SLACK && long <= SLACK {
            Ok(Self(map))
        } else {
            Err(PlacementError::NotRigid)
        }
    }

    /// The place where the x-y plane lies in `plane`, with x along its x direction
    pub fn onto(plane: Plane) -> Self {
        Self(Affine::onto(plane))
    }

    /// Moves without turning. Fails out of reach
    pub fn shift(by: V3) -> Result<Self, PlacementError> {
        Self::new(Affine::shift(by))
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
        let Affine { x, y, z, origin } = self.0;
        [
            x.x, x.y, x.z, y.x, y.y, y.z, z.x, z.y, z.z, origin.x, origin.y, origin.z,
        ]
    }
}

impl Direction {
    /// Where it points after a map that only turns and moves
    pub(crate) fn turned(self, by: Affine) -> Self {
        // rounding of many turns in a row must not change the length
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
