//! The sum of squared distances from many planes

use std::ops::AddAssign;

use crate::vector::V3;

/// The sum of squared distances from a set of planes, by the numbers of a symmetric matrix
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct PlaneSum {
    xx: f64,
    xy: f64,
    xz: f64,
    yy: f64,
    yz: f64,
    zz: f64,
    x: f64,
    y: f64,
    z: f64,
    one: f64,
}

impl PlaneSum {
    /// The plane through `p` with the unit normal `n`
    pub(super) fn of(p: V3, n: V3, weight: f64) -> Self {
        let d = -p.dot(n);
        Self {
            xx: weight * n.x * n.x,
            xy: weight * n.x * n.y,
            xz: weight * n.x * n.z,
            yy: weight * n.y * n.y,
            yz: weight * n.y * n.z,
            zz: weight * n.z * n.z,
            x: weight * n.x * d,
            y: weight * n.y * d,
            z: weight * n.z * d,
            one: weight * d * d,
        }
    }

    pub(super) fn at(&self, p: V3) -> f64 {
        p.x * (self.xx * p.x + 2.0 * (self.xy * p.y + self.xz * p.z + self.x))
            + p.y * (self.yy * p.y + 2.0 * (self.yz * p.z + self.y))
            + p.z * (self.zz * p.z + 2.0 * self.z)
            + self.one
    }

    /// The weights of all planes together
    pub(super) fn weight(&self) -> f64 {
        self.xx + self.yy + self.zz
    }
}

impl AddAssign for PlaneSum {
    fn add_assign(&mut self, b: Self) {
        self.xx += b.xx;
        self.xy += b.xy;
        self.xz += b.xz;
        self.yy += b.yy;
        self.yz += b.yz;
        self.zz += b.zz;
        self.x += b.x;
        self.y += b.y;
        self.z += b.z;
        self.one += b.one;
    }
}
