//! Numbers with bounds that hold whatever rounding does

use std::ops::{Add, Mul, Sub};

use crate::point::Point;

/// Two numbers with the true result of a computation between them
///
/// The machine rounds each sum, product and quotient to a nearest number, so the true one lies
/// strictly between the two neighbors of what it gives. A bound that is not a number, or infinite,
/// proves nothing, as every question here is answered with no then
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Interval {
    low: f64,
    high: f64,
}

impl Interval {
    pub(super) const ZERO: Self = Self::exact(0.0);

    const UNKNOWN: Self = Self {
        low: f64::NEG_INFINITY,
        high: f64::INFINITY,
    };

    /// A number as it stands in a file
    pub(super) const fn exact(x: f64) -> Self {
        Self { low: x, high: x }
    }

    fn around(low: f64, high: f64) -> Self {
        if low.is_nan() || high.is_nan() {
            return Self::UNKNOWN;
        }
        Self {
            low: low.next_down(),
            high: high.next_up(),
        }
    }

    /// Nothing is rounded beside a plain zero, which keeps what lies along an axis exact
    fn is_zero(self) -> bool {
        self == Self::ZERO
    }

    fn is_finite(self) -> bool {
        self.low.is_finite() && self.high.is_finite()
    }

    /// The true number is surely no less than this
    pub(super) fn low(self) -> f64 {
        self.low
    }

    /// The true number is surely no more than this
    pub(super) fn high(self) -> f64 {
        self.high
    }

    pub(super) fn is_surely_positive(self) -> bool {
        self.low > 0.0
    }

    /// The sign of the true number, if it is sure and not zero
    pub(super) fn sign(self) -> Option<i32> {
        if self.low > 0.0 {
            Some(1)
        } else if self.high < 0.0 {
            Some(-1)
        } else {
            None
        }
    }

    pub(super) fn is_surely_at_least(self, other: Self) -> bool {
        self.low >= other.high
    }

    pub(super) fn square(self) -> Self {
        let both = self * self;
        Self {
            low: both.low.max(0.0),
            high: both.high,
        }
    }

    /// The quotient by a surely positive number, with unknown bounds for non-finite inputs
    pub(super) fn over(self, by: Self) -> Option<Self> {
        if !self.is_finite() || !by.is_finite() {
            return Some(Self::UNKNOWN);
        }
        if !by.is_surely_positive() {
            return None;
        }
        let low = (self.low / by.low).min(self.low / by.high);
        let high = (self.high / by.low).max(self.high / by.high);
        Some(Self::around(low, high))
    }
}

impl Add for Interval {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        if self.is_zero() {
            other
        } else if other.is_zero() {
            self
        } else {
            Self::around(self.low + other.low, self.high + other.high)
        }
    }
}

impl Sub for Interval {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        self + Self {
            low: -other.high,
            high: -other.low,
        }
    }
}

impl Mul for Interval {
    type Output = Self;
    fn mul(self, other: Self) -> Self {
        if (self.is_zero() && other.is_finite()) || (other.is_zero() && self.is_finite()) {
            return Self::ZERO;
        }
        let all = [
            self.low * other.low,
            self.low * other.high,
            self.high * other.low,
            self.high * other.high,
        ];
        // zero times infinity is no number, which `min` and `max` would pass over
        if all.iter().any(|x| x.is_nan()) {
            return Self::UNKNOWN;
        }
        Self::around(
            all.into_iter().fold(f64::INFINITY, f64::min),
            all.into_iter().fold(f64::NEG_INFINITY, f64::max),
        )
    }
}

/// A place or a way whose three numbers have bounds
#[derive(Clone, Copy, Debug)]
pub(super) struct Spot {
    pub(super) x: Interval,
    pub(super) y: Interval,
    pub(super) z: Interval,
}

impl Spot {
    pub(super) const ORIGIN: Self = Self {
        x: Interval::ZERO,
        y: Interval::ZERO,
        z: Interval::ZERO,
    };

    pub(super) const fn exact(p: Point) -> Self {
        Self {
            x: Interval::exact(p.x),
            y: Interval::exact(p.y),
            z: Interval::exact(p.z),
        }
    }

    pub(super) fn scaled(self, by: Interval) -> Self {
        Self {
            x: self.x * by,
            y: self.y * by,
            z: self.z * by,
        }
    }

    pub(super) fn dot(self, other: Self) -> Interval {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    pub(super) fn cross(self, other: Self) -> Self {
        Self {
            x: self.y * other.z - self.z * other.y,
            y: self.z * other.x - self.x * other.z,
            z: self.x * other.y - self.y * other.x,
        }
    }

    /// The square of its length
    pub(super) fn square(self) -> Interval {
        self.x.square() + self.y.square() + self.z.square()
    }

    /// Somewhere within its bounds, for a guess that is proven afterwards
    pub(super) fn guess(self) -> Point {
        Point::new(self.x.low, self.y.low, self.z.low)
    }
}

impl Add for Spot {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self {
            x: self.x + other.x,
            y: self.y + other.y,
            z: self.z + other.z,
        }
    }
}

impl Sub for Spot {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        Self {
            x: self.x - other.x,
            y: self.y - other.y,
            z: self.z - other.z,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn between(low: f64, high: f64) -> Interval {
        Interval { low, high }
    }

    #[test]
    fn a_sum_that_the_machine_rounds_keeps_the_true_one_inside() {
        // the true sum is above 1, and the machine gives 1
        let tiny = Interval::exact(1e-30);
        let sum = Interval::exact(1.0) + tiny;
        assert!(sum.low() < 1.0 && sum.high() > 1.0, "{sum:?}");
        let rest = sum - Interval::exact(1.0);
        assert_eq!(rest.sign(), None);
        assert!(!rest.is_surely_positive());
    }

    #[test]
    fn a_product_covers_every_pair_of_signs() {
        for (a, b, low, high) in [
            (between(-2.0, 3.0), between(-5.0, 7.0), -15.0, 21.0),
            (between(-3.0, -2.0), between(4.0, 5.0), -15.0, -8.0),
            (between(-3.0, -2.0), between(-5.0, -4.0), 8.0, 15.0),
        ] {
            let c = a * b;
            assert!(c.low() < low && c.low() > low - 1e-9, "{c:?}");
            assert!(c.high() > high && c.high() < high + 1e-9, "{c:?}");
        }
    }

    #[test]
    fn a_plain_zero_stays_exact() {
        let x = Interval::exact(0.1);
        assert_eq!(x * Interval::ZERO, Interval::ZERO);
        assert_eq!(x + Interval::ZERO, x);
    }

    #[test]
    fn what_runs_over_proves_nothing() {
        let huge = Interval::exact(f64::MAX);
        let over = huge * huge;
        let nan = Interval::exact(f64::NAN);
        assert!(!(over * Interval::ZERO).is_surely_at_least(Interval::ZERO));
        assert!(!(Interval::UNKNOWN * Interval::ZERO).is_surely_at_least(Interval::ZERO));
        for x in [over, Interval::UNKNOWN, nan] {
            assert_eq!(x * Interval::ZERO, Interval::UNKNOWN);
            assert_eq!(Interval::ZERO * x, Interval::UNKNOWN);
            assert_eq!(x.over(huge), Some(Interval::UNKNOWN));
            assert_eq!(huge.over(x), Some(Interval::UNKNOWN));
        }
        assert_eq!(over.over(over), Some(Interval::UNKNOWN));
        assert_eq!((over - over).sign(), None);
        assert_eq!(nan.sign(), None);
        assert!(!nan.is_surely_at_least(Interval::ZERO));
        assert_eq!(huge.over(Interval::ZERO), None);
        assert_eq!(huge.over(between(-1.0, 1.0)), None);
    }

    #[test]
    fn a_quotient_holds_the_third_that_no_number_is() {
        let third = Interval::exact(1.0).over(Interval::exact(3.0)).unwrap();
        let back = third * Interval::exact(3.0);
        assert!(back.low() < 1.0 && back.high() > 1.0);
        assert!(back.high() - back.low() < 1e-14);
    }
}
