//! Numbers that change from place to place

use std::sync::Arc;

use super::Implicit;
use super::node::Node;
use crate::field::error::{
    FieldError,
    FieldErrorKind::{BadRange, BadSize},
};
use crate::field::is_in_reach;
use crate::plane::Axis;
use crate::tolerance::REACH;
use crate::vector::{V3, v3};

/// A number that may change from place to place, such as a wall that gets thicker toward the bottom
///
/// It always knows the lowest and highest value that it can take, which size the grid and guard
/// walls. brepjs calls this a scalar field
#[derive(Clone, Debug)]
pub struct Graded {
    node: GradedNode,
    low: f64,
    high: f64,
}

/// A straight change from `first` at the distance `from` to `last` at the distance `to`, level
/// outside of them
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ramp {
    /// The distance where the change begins
    pub from: f64,
    /// The distance where it ends
    pub to: f64,
    /// The value up to `from`
    pub first: f64,
    /// The value beyond `to`
    pub last: f64,
}

#[derive(Clone, Debug)]
enum GradedNode {
    Constant(f64),
    Along {
        axis: Axis,
        ramp: Ramp,
    },
    Around {
        axis: Axis,
        ramp: Ramp,
    },
    Distance {
        shape: Arc<Node>,
        scale: f64,
        plus: f64,
    },
    Clamped {
        inner: Arc<GradedNode>,
        low: f64,
        high: f64,
    },
}

impl Graded {
    pub(super) const ZERO: Self = Self {
        node: GradedNode::Constant(0.0),
        low: 0.0,
        high: 0.0,
    };

    /// The same number everywhere. brepjs calls this `sdfFieldConst`
    pub fn constant(value: f64) -> Result<Self, FieldError> {
        if !is_in_reach(value) {
            return Err(BadSize.into());
        }
        Ok(Self {
            node: GradedNode::Constant(value),
            low: value,
            high: value,
        })
    }

    /// Changes with the distance along an axis from the point it goes through. brepjs calls this
    /// `sdfFieldAxialRamp`
    pub fn along(axis: Axis, ramp: Ramp) -> Result<Self, FieldError> {
        Self::ramped(axis, ramp, GradedNode::Along { axis, ramp })
    }

    /// Changes with the distance from an axis. brepjs calls this `sdfFieldRadialRamp`
    pub fn around(axis: Axis, ramp: Ramp) -> Result<Self, FieldError> {
        Self::ramped(axis, ramp, GradedNode::Around { axis, ramp })
    }

    fn ramped(axis: Axis, ramp: Ramp, node: GradedNode) -> Result<Self, FieldError> {
        ramp.check()?;
        if !axis.through.is_in_reach() {
            return Err(BadSize.into());
        }
        Ok(Self {
            node,
            low: ramp.first.min(ramp.last),
            high: ramp.first.max(ramp.last),
        })
    }

    /// The signed distance to a shape, times `scale`, plus `plus`. brepjs calls this
    /// `sdfFieldFromSdf`
    ///
    /// It has no limits, so most uses need [`Graded::clamped`]
    pub fn distance(shape: &Implicit, scale: f64, plus: f64) -> Result<Self, FieldError> {
        if !(scale.abs() <= REACH && plus.abs() <= REACH) {
            return Err(BadSize.into());
        }
        Ok(Self {
            node: GradedNode::Distance {
                shape: shape.node.clone(),
                scale,
                plus,
            },
            low: f64::NEG_INFINITY,
            high: f64::INFINITY,
        })
    }

    /// Keeps the number between two limits. brepjs calls this `sdfFieldClamp`
    pub fn clamped(&self, low: f64, high: f64) -> Result<Self, FieldError> {
        if !(low.abs() <= REACH && high.abs() <= REACH) {
            return Err(BadSize.into());
        }
        if low > high {
            return Err(BadRange.into());
        }
        Ok(Self {
            node: GradedNode::Clamped {
                inner: Arc::new(self.node.clone()),
                low,
                high,
            },
            low: self.low.clamp(low, high),
            high: self.high.clamp(low, high),
        })
    }

    /// The value at a place
    pub fn at(&self, p: V3) -> f64 {
        self.node.at(p)
    }

    /// The lowest and the highest value it can take, infinite when it has no limit
    pub fn limits(&self) -> (f64, f64) {
        (self.low, self.high)
    }

    pub(super) fn low(&self) -> f64 {
        self.low
    }

    pub(super) fn high(&self) -> f64 {
        self.high
    }

    /// How fast the value changes per mm in each direction
    pub(super) fn slope(&self, p: V3, step: f64) -> V3 {
        let change = |d: V3| self.at(p + d) - self.at(p - d);
        v3(
            change(v3(step, 0.0, 0.0)),
            change(v3(0.0, step, 0.0)),
            change(v3(0.0, 0.0, step)),
        ) * (0.5 / step)
    }
}

impl Ramp {
    fn check(self) -> Result<(), FieldError> {
        let all = [self.from, self.to, self.first, self.last];
        if !all.iter().all(|x| x.abs() <= REACH) {
            return Err(BadSize.into());
        }
        if self.from == self.to {
            return Err(BadRange.into());
        }
        Ok(())
    }

    fn at(self, x: f64) -> f64 {
        let share = ((x - self.from) / (self.to - self.from)).clamp(0.0, 1.0);
        self.first + (self.last - self.first) * share
    }
}

impl GradedNode {
    fn at(&self, p: V3) -> f64 {
        match self {
            Self::Constant(value) => *value,
            Self::Along { axis, ramp } => ramp.at((p - axis.through).dot(axis.direction.vector())),
            Self::Around { axis, ramp } => {
                ramp.at((p - axis.through).cross(axis.direction.vector()).len())
            }
            Self::Distance { shape, scale, plus } => shape.at(p) * scale + plus,
            Self::Clamped { inner, low, high } => inner.at(p).clamp(*low, *high),
        }
    }
}
