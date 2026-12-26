//! Lattices without end, to fill a part with

use std::f64::consts::PI;
use std::sync::Arc;

use super::graded::Graded;
use super::node::Node;
use super::{Implicit, Least};
use crate::field::error::{
    FieldError,
    FieldErrorKind::{BadRange, BadSize},
};
use crate::field::{Exact, is_size};
use crate::tolerance::REACH;
use crate::trig::sin_cos;
use crate::vector::{V3, v3};

/// A surface that repeats in all three directions and splits space in two equal parts
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(missing_docs, reason = "these are the names of the surfaces")]
pub enum LatticeSurface {
    Gyroid,
    SchwarzP,
    Diamond,
}

/// How thick the walls of a lattice are
#[derive(Clone, Debug)]
pub enum LatticeWall {
    /// In millimeters, within 3% where walls take up to a fifth of a cell of the pattern
    Thick(Graded),
    /// In units of the formula behind the surface, as in brepjs. A wall is then between 0.09 and
    /// 0.16 times the period per unit. Where the period changes, there is no such limit, and thin
    /// walls are not refused
    Level(Graded),
}

impl LatticeWall {
    /// Walls of one thickness in millimeters
    pub fn mm(thickness: f64) -> Result<Self, FieldError> {
        Ok(Self::Thick(Graded::constant(thickness)?))
    }

    fn size(&self) -> &Graded {
        match self {
            Self::Thick(g) | Self::Level(g) => g,
        }
    }
}

/// Fails unless a value stays above zero and within reach
fn check_positive(g: &Graded) -> Result<(), FieldError> {
    if g.low() > 0.0 && g.high() <= REACH {
        Ok(())
    } else {
        Err(BadRange.into())
    }
}

impl Implicit {
    /// Walls along a repeating surface, which has no end. brepjs calls this `sdfLattice`
    ///
    /// `period` is the size of one cell of the pattern in mm. Letting it change squeezes or
    /// stretches the pattern on top of that, more so far from the origin, so change the wall
    /// instead where possible
    pub fn lattice(
        surface: LatticeSurface,
        period: &Graded,
        wall: &LatticeWall,
    ) -> Result<Self, FieldError> {
        check_positive(period)?;
        check_positive(wall.size())?;
        let least = wall.size().low();
        // no slope of the three formulas is steeper than the square root of 3 per radian
        let thickness = match wall {
            LatticeWall::Thick(_) => least,
            LatticeWall::Level(_) => least * period.low() / (2.0 * PI * 3f64.sqrt()),
        };
        Ok(Self {
            node: Arc::new(Node::Periodic {
                surface,
                period: period.clone(),
                wall: wall.clone(),
            }),
            least: Least::wall(thickness),
            exact: Exact::NEITHER,
        })
    }

    /// Round bars along x, y and z that cross at every multiple of `period`. brepjs calls this
    /// `sdfStrutLattice`
    pub fn struts(period: f64, radius: &Graded) -> Result<Self, FieldError> {
        if !is_size(period) {
            return Err(BadSize.into());
        }
        check_positive(radius)?;
        let (low, high) = radius.limits();
        // bars that touch leave no gap to keep open
        let gap = if 2.0 * high < period {
            period - 2.0 * high
        } else {
            f64::INFINITY
        };
        Ok(Self {
            node: Arc::new(Node::Struts {
                period,
                radius: radius.clone(),
            }),
            least: Least {
                wall: 2.0 * low,
                gap,
            },
            exact: Exact {
                inside: false,
                outside: low == high,
            },
        })
    }
}

impl LatticeSurface {
    /// The formula of the surface and its slope per radian
    fn value(self, p: V3) -> (f64, V3) {
        let (sx, cx) = sin_cos(p.x);
        let (sy, cy) = sin_cos(p.y);
        let (sz, cz) = sin_cos(p.z);
        match self {
            Self::Gyroid => (
                sx * cy + sy * cz + sz * cx,
                v3(cx * cy - sz * sx, cy * cz - sx * sy, cz * cx - sy * sz),
            ),
            Self::SchwarzP => (cx + cy + cz, v3(-sx, -sy, -sz)),
            Self::Diamond => (
                sx * sy * sz + sx * cy * cz + cx * sy * cz + cx * cy * sz,
                v3(
                    cx * sy * sz + cx * cy * cz - sx * sy * cz - sx * cy * sz,
                    sx * cy * sz - sx * sy * cz + cx * cy * cz - cx * sy * sz,
                    sx * sy * cz - sx * cy * sz - cx * sy * sz + cx * cy * cz,
                ),
            ),
        }
    }

    /// The formula at a place in mm, and its slope per mm
    fn value_at(self, p: V3, periods: &Graded) -> (f64, V3) {
        let period = periods.at(p);
        let turn = 2.0 * PI / period;
        let (value, slope) = self.value(p * turn);
        if periods.low() == periods.high() {
            return (value, slope * turn);
        }
        // a changing period moves the pattern too, by more the farther a place is from the origin
        let moved = periods.slope(p, period * 1e-4) * (p.dot(slope) / period);
        (value, (slope - moved) * turn)
    }

    /// Distance to the surface along its slope, at most one period
    fn distance(self, p: V3, periods: &Graded) -> f64 {
        let most = periods.at(p);
        let mut foot = p;
        let mut first = most;
        for k in 0..4 {
            let (value, slope) = self.value_at(foot, periods);
            // at the middle of a cell the slope is zero, far from any wall
            let step = value / slope.dot(slope).max(1e-18);
            let size = (step * slope.len()).abs();
            if k == 0 {
                first = size.min(most);
            }
            // steps that do not shrink lead to some other part of the surface
            if size > most / 4.0 {
                return first;
            }
            foot = foot - slope * step;
        }
        (p - foot).len()
    }

    /// The distance to the wall along the surface
    pub(super) fn wall_at(self, p: V3, periods: &Graded, wall: &LatticeWall) -> f64 {
        match wall {
            LatticeWall::Level(g) => self.value_at(p, periods).0.abs() - g.at(p) / 2.0,
            LatticeWall::Thick(g) => self.distance(p, periods) - g.at(p) / 2.0,
        }
    }
}

/// Distance to the nearest center line of the bars
pub(super) fn strut_distance(p: V3, period: f64) -> f64 {
    let beside = |x: f64| x - period * (x / period).round();
    let (x, y, z) = (beside(p.x), beside(p.y), beside(p.z));
    // leaving out the farthest of the three directions gives the nearest bar
    let all = x * x + y * y + z * z;
    (all - (x * x).max(y * y).max(z * z)).max(0.0).sqrt()
}
