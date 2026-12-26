//! Quantities that a call can rely on without looking at them again

use std::fmt;

use crate::{Length, Quantity, Typed};

/// A finite value above zero
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Positive<Q>(Q);

/// A value that is zero, negative, infinite or undefined, where a size has to be above zero
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NotPositive {
    /// What was given
    pub found: Quantity,
}

impl fmt::Display for NotPositive {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "expected a finite value above zero, found {}",
            self.found
        )
    }
}

impl std::error::Error for NotPositive {}

impl<Q: Typed> Positive<Q> {
    /// Refuses anything but a finite value above zero
    pub fn new(value: Q) -> Result<Self, NotPositive> {
        let stored = value.stored();
        if stored.is_finite() && stored > 0.0 {
            Ok(Self(value))
        } else {
            Err(NotPositive {
                found: value.into(),
            })
        }
    }

    /// The value
    pub fn get(self) -> Q {
        self.0
    }
}

impl<Q: fmt::Display> fmt::Display for Positive<Q> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// The room between two parts that move past each other, which is above zero
///
/// Parts that touch and parts that press into each other are other kinds of fit, not clearances of zero or below
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Clearance(Positive<Length>);

impl Clearance {
    /// Refuses a gap of zero, also when it is the result of a computation
    pub fn new(gap: Length) -> Result<Self, NotPositive> {
        Positive::new(gap).map(Self)
    }

    /// The gap on each side
    pub fn gap(self) -> Length {
        self.0.get()
    }
}

impl From<Positive<Length>> for Clearance {
    fn from(gap: Positive<Length>) -> Self {
        Self(gap)
    }
}

impl fmt::Display for Clearance {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[cfg(kani)]
mod proofs;
