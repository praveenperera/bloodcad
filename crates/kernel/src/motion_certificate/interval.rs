//! Outward rounding for the real values represented by binary64 inputs.

use std::ops::{Add, Div, Mul, Neg, Sub};

#[derive(Clone, Copy)]
pub(super) struct I(pub f64, pub f64);

impl I {
    pub(super) const ZERO: Self = Self::of(0.0);
    pub(super) const ONE: Self = Self::of(1.0);
    // The two adjacent binary64 numbers bracketing pi.
    const PI: Self = Self(std::f64::consts::PI, std::f64::consts::PI.next_up());

    pub(super) const fn of(x: f64) -> Self {
        Self(x, x)
    }

    fn around(lo: f64, hi: f64) -> Self {
        Self(lo.next_down(), hi.next_up())
    }

    pub(super) fn abs(self) -> Self {
        Self(self.0.max(-self.1).max(0.0), self.1.max(-self.0))
    }

    fn square(self) -> Self {
        let Self(lo, hi) = self.abs();
        Self::around(lo * lo, hi * hi)
    }

    pub(super) fn norm(v: [Self; 3]) -> Self {
        let Self(lo, hi) = v.map(Self::square).into_iter().reduce(Add::add).unwrap();
        Self::around(lo.max(0.0).sqrt(), hi.sqrt())
    }

    pub(super) fn radians(self) -> Self {
        self * (Self::PI / Self::of(180.0))
    }

    /// Encloses sin and cos without assuming an error bound for a floating-point trig library.
    pub(super) fn sin_cos(self, quadrant: f64) -> (Self, Self) {
        // The caller bounds the unreduced angle by 10^12 degrees. The integer product
        // quadrant * 90 is exactly representable, and the residual has |x| < 0.8 radians.
        let x = (self - Self::of(quadrant * 90.0)).radians();
        let xx = -x.square();
        let (mut s, mut c) = (x, Self::ONE);
        let (mut s_term, mut c_term) = (s, c);
        for n in 1..=8 {
            let even = 2 * n;
            s_term = s_term * xx / Self::of(f64::from(even * (even + 1)));
            c_term = c_term * xx / Self::of(f64::from(even * (even - 1)));
            s = s + s_term;
            c = c + c_term;
        }
        // For |x| < 0.8, the Taylor remainders are at most 0.8^19/19!
        // and 0.8^18/18! respectively, both strictly below 10^-16.
        let tail = Self(-1e-16, 1e-16);
        let (s, c) = (s + tail, c + tail);
        match (quadrant as i64).rem_euclid(4) {
            0 => (s, c),
            1 => (c, -s),
            2 => (-s, -c),
            _ => (-c, s),
        }
    }
}

impl Add for I {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self::around(self.0 + rhs.0, self.1 + rhs.1)
    }
}

impl Neg for I {
    type Output = Self;

    fn neg(self) -> Self {
        Self(-self.1, -self.0)
    }
}

impl Sub for I {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        self + -rhs
    }
}

impl Mul for I {
    type Output = Self;

    fn mul(self, rhs: Self) -> Self {
        let products = [
            self.0 * rhs.0,
            self.0 * rhs.1,
            self.1 * rhs.0,
            self.1 * rhs.1,
        ];
        Self::around(
            products.into_iter().fold(f64::INFINITY, f64::min),
            products.into_iter().fold(f64::NEG_INFINITY, f64::max),
        )
    }
}

impl Div for I {
    type Output = Self;

    fn div(self, rhs: Self) -> Self {
        // All divisors are strictly positive, either constants or validated axis norms.
        self * Self::around(1.0 / rhs.1, 1.0 / rhs.0)
    }
}
