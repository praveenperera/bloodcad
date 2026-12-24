//! Symmetric matrices of three rows, such as an inertia or the spread of some points

use std::cmp::Ordering;

use crate::vector::{V3, v3};

/// A symmetric 3 by 3 matrix
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Moments {
    pub(crate) xx: f64,
    pub(crate) yy: f64,
    pub(crate) zz: f64,
    pub(crate) xy: f64,
    pub(crate) xz: f64,
    pub(crate) yz: f64,
}

/// A main direction of a symmetric matrix with its value
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MainAxis {
    pub(crate) value: f64,
    pub(crate) axis: V3,
}

/// The rotations of Jacobi settle after a handful of rounds, and this many are always enough
const MOST_ROUNDS: usize = 50;

impl Moments {
    /// Adds `weight` times the product of `v` with itself
    pub(crate) fn add(&mut self, v: V3, weight: f64) {
        self.xx += weight * v.x * v.x;
        self.yy += weight * v.y * v.y;
        self.zz += weight * v.z * v.z;
        self.xy += weight * v.x * v.y;
        self.xz += weight * v.x * v.z;
        self.yz += weight * v.y * v.z;
    }

    /// Both spreads together
    pub(crate) fn plus(self, b: Self) -> Self {
        Self {
            xx: self.xx + b.xx,
            yy: self.yy + b.yy,
            zz: self.zz + b.zz,
            xy: self.xy + b.xy,
            xz: self.xz + b.xz,
            yz: self.yz + b.yz,
        }
    }

    /// Each value so many times
    pub(crate) fn weighted(self, weight: f64) -> Self {
        Self {
            xx: self.xx * weight,
            yy: self.yy * weight,
            zz: self.zz * weight,
            xy: self.xy * weight,
            xz: self.xz * weight,
            yz: self.yz * weight,
        }
    }

    pub(crate) fn times(self, v: V3) -> V3 {
        v3(
            self.xx * v.x + self.xy * v.y + self.xz * v.z,
            self.xy * v.x + self.yy * v.y + self.yz * v.z,
            self.xz * v.x + self.yz * v.y + self.zz * v.z,
        )
    }

    /// The `x` with `self x = right`, or `None` when many or none fit
    pub(crate) fn solve(self, right: V3) -> Option<V3> {
        let a = v3(self.xx, self.xy, self.xz);
        let b = v3(self.xy, self.yy, self.yz);
        let c = v3(self.xz, self.yz, self.zz);
        let det = a.dot(b.cross(c));
        let is_clear = det.abs() > 1e-13 * a.len() * b.len() * c.len();
        is_clear.then(|| {
            (b.cross(c) * right.x + c.cross(a) * right.y + a.cross(b) * right.z) * (1.0 / det)
        })
    }

    /// The three main directions at right angles, the largest value first
    ///
    /// Jacobi rotations, each of which clears one entry beside the diagonal
    pub(crate) fn main_axes(self) -> [MainAxis; 3] {
        let mut a = [
            [self.xx, self.xy, self.xz],
            [self.xy, self.yy, self.yz],
            [self.xz, self.yz, self.zz],
        ];
        let mut turned = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let size = self.xx.abs() + self.yy.abs() + self.zz.abs();
        for _ in 0..MOST_ROUNDS {
            if a[0][1].abs() + a[0][2].abs() + a[1][2].abs() <= 1e-17 * size {
                break;
            }
            for (p, q) in [(0, 1), (0, 2), (1, 2)] {
                if a[p][q] == 0.0 {
                    continue;
                }
                let theta: f64 = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
                let way = if theta >= 0.0 { 1.0 } else { -1.0 };
                let t = way / (theta.abs() + (theta * theta + 1.0).sqrt());
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for row in &mut a {
                    (row[p], row[q]) = (c * row[p] - s * row[q], s * row[p] + c * row[q]);
                }
                for k in 0..3 {
                    let (x, y) = (a[p][k], a[q][k]);
                    a[p][k] = c * x - s * y;
                    a[q][k] = s * x + c * y;
                }
                for row in &mut turned {
                    (row[p], row[q]) = (c * row[p] - s * row[q], s * row[p] + c * row[q]);
                }
            }
        }
        let mut out = [0, 1, 2].map(|k| MainAxis {
            value: a[k][k],
            axis: v3(turned[0][k], turned[1][k], turned[2][k]).unit(),
        });
        out.sort_by(|x, y| y.value.partial_cmp(&x.value).unwrap_or(Ordering::Equal));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn main_axes_of_a_turned_box_come_back_with_their_values() {
        // the spread of points along three directions at right angles
        let axes = [
            v3(1.0, 2.0, 2.0).unit(),
            v3(2.0, 1.0, -2.0).unit(),
            v3(2.0, -2.0, 1.0).unit(),
        ];
        let mut m = Moments::default();
        for (axis, weight) in axes.into_iter().zip([9.0, 4.0, 1.0]) {
            m.add(axis, weight);
        }
        let found = m.main_axes();
        for (f, (axis, value)) in found.iter().zip(axes.into_iter().zip([9.0, 4.0, 1.0])) {
            assert!((f.value - value).abs() < 1e-12, "{f:?}");
            assert!((f.axis.dot(axis).abs() - 1.0).abs() < 1e-12, "{f:?}");
        }
        let x = m.solve(v3(1.0, 0.0, 0.0)).unwrap();
        assert!((m.times(x) - v3(1.0, 0.0, 0.0)).len() < 1e-12);
    }

    #[test]
    fn a_flat_spread_has_no_single_answer() {
        let mut m = Moments::default();
        m.add(v3(1.0, 0.0, 0.0), 1.0);
        m.add(v3(0.0, 1.0, 0.0), 1.0);
        assert_eq!(m.solve(v3(0.0, 0.0, 1.0)), None);
    }
}
