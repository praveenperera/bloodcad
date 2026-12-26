//! Numbers of a running model

use std::ops::Neg;

use super::{Flow, halt};
use crate::diagnostic::{Code as ErrorCode, Diagnostic};
use crate::source::Span;

/// A quantity in its stored unit, or a plain number. It is always finite
///
/// A step gives one only through [`Real::new`], which ends the run where there is no finite value. So no comparison meets an undefined
/// number, and no size is infinite. There is one zero, without a sign: `atan2` and a digest would tell two of them apart, and a model could
/// not say which one it has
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
        // a negative zero plus zero is zero, and every other number stays as it is
        value.is_finite().then_some(Self(value + 0.0))
    }

    /// What is left of it after as many whole steps of `size` as fit, from 0 up to but never at that size, whatever the signs
    pub fn remainder(self, size: Self, span: Span) -> Flow<Self> {
        Self::new(lifted(self.0 % size.0, size.0.abs()), span)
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
        // the negation of zero would have a sign
        Self(0.0 - self.0)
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

/// Moves a rest between `-size` and `size` up to where it is at least 0
pub(super) fn lifted(rest: f64, size: f64) -> f64 {
    if rest < 0.0 {
        let above = rest + size;
        // the sum of a tiny rest rounds to the size itself, which is the next 0
        if above < size { above } else { 0.0 }
    } else {
        rest
    }
}
