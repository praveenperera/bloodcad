//! The tightest bend that a wall runs into

use super::error::{FreeformError, FreeformErrorKind::TooThick};
use super::net::Bends;
use crate::vector::{ORIGIN, V3};

/// A wall may use up the radius of a bend but for this share of it
const LEAST_LEFT: f64 = 1e-3;

/// The place where a wall leaves the smallest share of a bend, how much that is, and the radius of
/// the bend there
#[derive(Clone, Copy, Debug)]
pub(super) struct Tight {
    left: f64,
    at: V3,
    radius: f64,
}

impl Tight {
    /// Before anything bends
    pub(super) const NONE: Self = Self {
        left: 1.0,
        at: ORIGIN,
        radius: 0.0,
    };

    /// Looks at the bends of one place, at each distance in front of it
    pub(super) fn see(&mut self, layers: &[f64], b: &Bends, at: V3) {
        for &layer in layers {
            // the share of the bend that is left at this distance
            let left = (1.0 - layer * b.most).min(1.0 - layer * b.least);
            if left < self.left {
                *self = Self {
                    left,
                    at,
                    radius: layer.abs() / (1.0 - left),
                };
            }
        }
    }

    /// Refuses a wall that a bend cannot take
    pub(super) fn check(&self) -> Result<(), FreeformError> {
        if self.left < LEAST_LEFT {
            let radius = self.radius;
            return Err(TooThick { radius }.at(self.at));
        }
        Ok(())
    }
}
