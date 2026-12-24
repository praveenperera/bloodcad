//! What rules about faces, edges and corners have in common, in words

use std::fmt;

use crate::plane::Plane;
use crate::topology::short::{Short, ShortPlace};
use crate::vector::V3;

/// How far a direction may be off, and nothing for one that has to be exact
pub(super) struct UpTo(pub(super) f64);

impl fmt::Display for UpTo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0 == 0.0 {
            Ok(())
        } else {
            write!(f, " up to {} degrees off", Short(self.0))
        }
    }
}

/// A distance from a place
pub(super) struct Away(pub(super) f64, pub(super) V3);

impl fmt::Display for Away {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} mm from {}", Short(self.0), ShortPlace(self.1))
    }
}

/// A box between two corners
pub(super) struct Inside(pub(super) V3, pub(super) V3);

impl fmt::Display for Inside {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (a, b) = (ShortPlace(self.0), ShortPlace(self.1));
        write!(f, "in the box from {a} to {b}")
    }
}

/// A plane by a place and its direction
pub(super) struct InPlane(pub(super) Plane);

impl fmt::Display for InPlane {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (at, way) = (ShortPlace(self.0.origin()), self.0.normal().vector());
        write!(f, "the plane through {at} facing {}", ShortPlace(way))
    }
}
