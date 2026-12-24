//! Numbers of a running model

use std::ops::Neg;

use super::{Flow, halt};
use crate::diagnostic::{Code as ErrorCode, Diagnostic};
use crate::source::Span;

/// A quantity in its stored unit, or a plain number. It is always finite
///
/// A step gives one only through [`Real::new`], which ends the run where there is no finite value. So no comparison meets an undefined
/// number, and no size is infinite
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Real(f64);

impl Real {
    /// Zero of any dimension
    pub const ZERO: Self = Self(0.0);

    /// What a step computed, or the end of the run
    pub fn new(value: f64, span: Span) -> Flow<Self> {
        match Self::finite(value) {
            Some(value) => Ok(value),
            None => halt(
                Diagnostic::new(
                    ErrorCode::NotFinite,
                    span,
                    "this has no finite value, as after a division by zero",
                )
                .mismatch(
                    "a finite number",
                    if value.is_nan() { "an undefined one" } else { "an infinite one" },
                )
                .hint("check the sizes that it comes from with `ensure(count > 0, \"reason\")?` before this step"),
            ),
        }
    }

    /// A number that somebody wrote, if it is finite
    pub fn finite(value: f64) -> Option<Self> {
        value.is_finite().then_some(Self(value))
    }

    /// The number itself
    pub const fn get(self) -> f64 {
        self.0
    }

    /// The same without its sign
    #[must_use]
    pub const fn abs(self) -> Self {
        Self(self.0.abs())
    }
}

impl Neg for Real {
    type Output = Self;

    fn neg(self) -> Self {
        Self(-self.0)
    }
}

impl From<i64> for Real {
    #[expect(
        clippy::cast_precision_loss,
        reason = "a whole number of a model has at most 53 bits"
    )]
    fn from(whole: i64) -> Self {
        Self(whole as f64)
    }
}
