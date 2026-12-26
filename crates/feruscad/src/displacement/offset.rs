//! How a part is off, as moves before and after its own motion

use feruscad_kernel::{Affine, Axis as Line, Direction as Way, ORIGIN, Placement, V3, trig, v3};

use crate::fault::{Fault, FaultCode, Result};
use crate::place::Axis;

/// Vectors shorter than this have no direction
const NOTHING: f64 = 1e-12;

/// Two moves that differ by less than this in each number are one
pub(super) const ALIKE: f64 = 1e-9;

/// Where a part is in a pose, apart from what the drive does
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Offset {
    /// Before it follows the drive, from what goes along with it
    pub(super) before: Affine,
    /// After that, from what stays in the world
    pub(super) after: Affine,
}

impl Offset {
    pub(super) const NONE: Self = Self {
        before: Affine::IDENTITY,
        after: Affine::IDENTITY,
    };

    /// Where the part is when the drive has moved it by `place`
    pub(super) fn around(self, place: Affine) -> Affine {
        self.before.then(place).then(self.after)
    }

    pub(super) fn is_near(self, other: Self) -> bool {
        is_same(self.before, other.before) && is_same(self.after, other.after)
    }
}

fn is_same(a: Affine, b: Affine) -> bool {
    let near = |a: V3, b: V3| (a - b).len() <= ALIKE;
    near(a.x, b.x) && near(a.y, b.y) && near(a.z, b.z) && near(a.origin, b.origin)
}

/// The placement of a map that only moves and turns
pub(super) fn placement(map: Affine) -> Result<Placement> {
    Placement::new(map).map_err(|e| Fault::new(FaultCode::BadMove, "play", e.to_string()))
}

/// A vector of length 1 that way, or none for what has no direction
pub(super) fn unit(v: V3) -> V3 {
    let long = v.len();
    if long > NOTHING {
        v * (1.0 / long)
    } else {
        ORIGIN
    }
}

/// Two directions at right angles to one, and to each other
pub(super) fn sides(along: V3) -> (V3, V3) {
    let other = if along.x.abs() < 0.9 {
        v3(1.0, 0.0, 0.0)
    } else {
        v3(0.0, 1.0, 0.0)
    };
    let x = unit(other - along * other.dot(along));
    (x, along.cross(x))
}

/// How far a point at most so far from the axis gets when it turns by so many degrees
pub(super) fn swing(lever: f64, degrees: f64) -> f64 {
    let (half, _) = trig::sin_cos_degrees(degrees.abs().min(180.0) / 2.0);
    2.0 * lever * half
}

/// Leans an axis toward one of its sides, around the point that it goes through
pub(super) fn lean(axis: Axis, toward: V3, degrees: f64) -> Affine {
    let around = axis.direction.0.vector().cross(toward);
    match Way::new(around) {
        Ok(direction) if degrees != 0.0 => Affine::turn(
            degrees,
            Line {
                through: axis.through.into(),
                direction,
            },
        ),
        _ => Affine::IDENTITY,
    }
}

/// The axis and the angle in degrees of the turn in a map that only moves and turns
pub(super) fn turn_of(map: Affine) -> Option<(Way, f64)> {
    // how much each axis leaves the other two gives the axis of the turn
    let spin = v3(map.y.z - map.z.y, map.z.x - map.x.z, map.x.y - map.y.x);
    let trace = map.x.x + map.y.y + map.z.z;
    if spin.len() > ALIKE {
        let angle = trig::atan2(spin.len(), trace - 1.0);
        return Some((Way::new(spin).ok()?, angle.to_degrees()));
    }
    // nothing leaves for one side at no turn, where the trace is 3, and at half a turn, where it is -1
    if trace > 1.0 {
        return None;
    }
    Some((half_turn_axis(map)?, 180.0))
}

/// The axis of half a turn, which is the same turn either way around
///
/// Such a turn and no turn add up to twice what of a vector is along the axis. So each column of the sum
/// is along it, and the longest one says best where that is
fn half_turn_axis(map: Affine) -> Option<Way> {
    let along = [
        map.x + v3(1.0, 0.0, 0.0),
        map.y + v3(0.0, 1.0, 0.0),
        map.z + v3(0.0, 0.0, 1.0),
    ];
    let longest = along
        .into_iter()
        .reduce(|a, b| if b.len() > a.len() { b } else { a });
    Way::new(longest?).ok()
}
