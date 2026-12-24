//! Where a part goes on its plate and in the finished object

use bloodcad_kernel::{Affine, V3, v3};

use super::mesh::MOST_DISTANCE;
use crate::fault::{Fault, FaultCode, Result};

/// How far the lengths and angles of a transform may be off
const SLACK: f64 = 1e-6;

/// A turn followed by a move, so a placed part keeps its size and is not mirrored
///
/// Its numbers have 12 decimals, so every file holds the same ones
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pose(Affine);

impl Pose {
    /// Leaves a part where it is
    pub(crate) const STILL: Self = Self(Affine::IDENTITY);

    /// Reads the 12 numbers of a 3MF transform: where the x, y and z directions go, and the move
    pub(crate) fn new(numbers: [f64; 12]) -> Result<Self> {
        let refused = |reason| Err(Fault::new(FaultCode::BadPlace, "transform", reason));
        let is_near = |n: &f64| n.abs() <= MOST_DISTANCE;
        if !numbers.iter().all(is_near) {
            return refused("it has a number that is not finite or too large");
        }
        let [xx, xy, xz, yx, yy, yz, zx, zy, zz, ox, oy, oz] = numbers.map(rounded);
        let m = Affine {
            x: v3(xx, xy, xz),
            y: v3(yx, yy, yz),
            z: v3(zx, zy, zz),
            origin: v3(ox, oy, oz),
        };
        let is = |a: f64, b: f64| (a - b).abs() <= SLACK;
        let keeps_sizes = is(m.x.dot(m.x), 1.0)
            && is(m.y.dot(m.y), 1.0)
            && is(m.z.dot(m.z), 1.0)
            && is(m.x.dot(m.y), 0.0)
            && is(m.y.dot(m.z), 0.0)
            && is(m.x.cross(m.y).dot(m.z), 1.0);
        if keeps_sizes {
            Ok(Self(m))
        } else {
            refused("it stretches, shears or mirrors, and may only turn and move")
        }
    }

    /// The pose of a map, which has to be a turn and a move
    pub(crate) fn of(m: Affine) -> Result<Self> {
        let [x, y, z, o] = m.columns().map(|v| [v.x, v.y, v.z]);
        Self::new([
            x[0], x[1], x[2], y[0], y[1], y[2], z[0], z[1], z[2], o[0], o[1], o[2],
        ])
    }

    /// The map that it stands for, with the numbers of the files
    pub(crate) fn map(self) -> Affine {
        self.0
    }

    /// Moves without turning
    pub(crate) fn moved(x: f64, y: f64, z: f64) -> Result<Self> {
        Self::of(Affine::shift(v3(x, y, z)))
    }

    /// Applies this one first and `next` after it
    pub(crate) fn then(self, next: Self) -> Result<Self> {
        Self::of(self.0.then(next.0))
    }

    /// Turns and moves a point
    pub(crate) fn apply(self, p: V3) -> V3 {
        self.0.point(p)
    }

    /// The 12 numbers of a 3MF transform
    pub(crate) fn numbers(self) -> [f64; 12] {
        let Affine { x, y, z, origin } = self.0;
        [
            x.x, x.y, x.z, y.x, y.y, y.z, z.x, z.y, z.z, origin.x, origin.y, origin.z,
        ]
    }
}

/// Adding zero turns negative zero into zero, which a file would show
fn rounded(n: f64) -> f64 {
    (n * 1e12).round() / 1e12 + 0.0
}
