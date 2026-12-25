//! Numbers with about 32 digits, as the sum of two

use std::ops::{Add, Div, Mul, Sub};

/// What the search for the largest ball reckons with
pub(crate) trait Number:
    Copy
    + PartialOrd
    + From<f64>
    + Add<Output = Self>
    + Sub<Output = Self>
    + Mul<Output = Self>
    + Div<Output = Self>
{
    /// How much rounding can change a result, as a part of it
    const ROUNDING: f64;

    /// The closest usual number
    fn near(self) -> f64;
}

impl Number for f64 {
    const ROUNDING: Self = 1e-16;

    fn near(self) -> f64 {
        self
    }
}

/// A number and what rounding took from it, which is less than half of its last digit
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub(crate) struct Double(f64, f64);

impl Double {
    /// The sum of two numbers of which the first one is not the smaller one
    fn of(high: f64, low: f64) -> Self {
        let sum = high + low;
        Self(sum, low - (sum - high))
    }

    /// The exact sum of two numbers
    fn sum(a: f64, b: f64) -> Self {
        let sum = a + b;
        let other = sum - a;
        Self(sum, (a - (sum - other)) + (b - other))
    }
}

impl Number for Double {
    const ROUNDING: f64 = 1e-31;

    fn near(self) -> f64 {
        self.0
    }
}

impl From<f64> for Double {
    fn from(x: f64) -> Self {
        Self(x, 0.0)
    }
}

impl Add for Double {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        let (high, low) = (Self::sum(self.0, other.0), Self::sum(self.1, other.1));
        let all = Self::of(high.0, high.1 + low.0);
        Self::of(all.0, all.1 + low.1)
    }
}

impl Sub for Double {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        self + Self(-other.0, -other.1)
    }
}

impl Mul for Double {
    type Output = Self;

    fn mul(self, other: Self) -> Self {
        let high = self.0 * other.0;
        let lost = self.0.mul_add(other.0, -high);
        Self::of(high, lost + (self.0 * other.1 + self.1 * other.0))
    }
}

impl Div for Double {
    type Output = Self;

    fn div(self, other: Self) -> Self {
        let first = self.0 / other.0;
        let rest = self - other * first.into();
        let second = rest.0 / other.0;
        let rest = rest - other * second.into();
        Self::of(first, second) + (rest.0 / other.0).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_lost_that_one_number_has_no_digits_for() {
        let [one, three, little] = [1.0, 3.0, 1e-25].map(Double::from);
        assert_eq!((((one + little) - one) / little).near(), 1.0);
        let third = one / three;
        assert!((third * three - one).near().abs() < 1e-31);
        // (1 + e)(1 - e) is 1 - e², which is 1 in 16 digits
        let e = Double::from(1e-10);
        let square = one - (one + e) * (one - e);
        assert!((square.near() - 1e-20).abs() < 1e-31, "{square:?}");
    }
}

#[cfg(test)]
mod proven;
