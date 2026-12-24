//! A type for each dimension that the SDK takes
//!
//! Operators exist only where the result has a type, so `Length + Mass` does not compile
//!
//! A maker rounds once, from the `f64` that it gets. `Length::inches(0.1)` gets the `f64` next to a tenth, not a tenth itself, so it can
//! be the neighbor of what `0.1in` reads as. `"0.1in".parse()` gives exactly the value of the text. Whole counts and halves are the same
//! in both. Angles in radians are the exception, and up to 4 steps of `f64` off in both

use std::fmt;
use std::iter::Sum;
use std::ops::{Add, AddAssign, Div, Mul, Neg, Sub, SubAssign};

use crate::{Dimension, Quantity};

/// A quantity whose dimension is part of its type
pub trait Typed: Copy + PartialEq + PartialOrd + fmt::Debug + fmt::Display {
    /// What it measures
    const DIMENSION: Dimension;

    /// From a value in the stored system
    fn from_stored(value: f64) -> Self;

    /// The value in the stored system
    fn stored(self) -> f64;
}

/// Declares the types, the makers and readers for their units, and what every quantity can do
macro_rules! kinds {
    ($($(#[$doc:meta])* $kind:ident = $dimension:ident { $($(#[$unit_doc:meta])* $make:ident $read:ident $symbol:literal),* $(,)? })*) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, PartialOrd)]
        pub struct $kind(f64);

        impl $kind {
            /// Nothing of it
            pub const ZERO: Self = Self(0.0);

            $(
                $(#[$unit_doc])*
                pub fn $make(count: f64) -> Self {
                    Self(const { crate::unit::known($symbol, Dimension::$dimension) }.store(count))
                }

                #[doc = concat!("As a count of `", $symbol, "`")]
                pub fn $read(self) -> f64 {
                    const { crate::unit::known($symbol, Dimension::$dimension) }.count(self.0)
                }
            )*

            /// Without its sign
            pub fn abs(self) -> Self {
                Self(self.0.abs())
            }

            /// The smaller one. A value that is no number gives way
            pub fn min(self, other: Self) -> Self {
                Self(self.0.min(other.0))
            }

            /// The larger one. A value that is no number gives way
            pub fn max(self, other: Self) -> Self {
                Self(self.0.max(other.0))
            }

            /// Whether it is neither infinite nor the result of an undefined step
            pub fn is_finite(self) -> bool {
                self.0.is_finite()
            }
        }

        impl Typed for $kind {
            const DIMENSION: Dimension = Dimension::$dimension;

            fn from_stored(value: f64) -> Self {
                Self(value)
            }

            fn stored(self) -> f64 {
                self.0
            }
        }

        impl fmt::Display for $kind {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                Quantity::from(*self).fmt(f)
            }
        }

        impl Neg for $kind {
            type Output = Self;
            fn neg(self) -> Self {
                Self(-self.0)
            }
        }

        impl Add for $kind {
            type Output = Self;
            fn add(self, other: Self) -> Self {
                Self(self.0 + other.0)
            }
        }

        impl Sub for $kind {
            type Output = Self;
            fn sub(self, other: Self) -> Self {
                Self(self.0 - other.0)
            }
        }

        impl AddAssign for $kind {
            fn add_assign(&mut self, other: Self) {
                self.0 += other.0;
            }
        }

        impl SubAssign for $kind {
            fn sub_assign(&mut self, other: Self) {
                self.0 -= other.0;
            }
        }

        impl Mul<f64> for $kind {
            type Output = Self;
            fn mul(self, times: f64) -> Self {
                Self(self.0 * times)
            }
        }

        impl Mul<$kind> for f64 {
            type Output = $kind;
            fn mul(self, one: $kind) -> $kind {
                $kind(self * one.0)
            }
        }

        impl Div<f64> for $kind {
            type Output = Self;
            fn div(self, by: f64) -> Self {
                Self(self.0 / by)
            }
        }

        impl Div for $kind {
            type Output = f64;
            fn div(self, by: Self) -> f64 {
                self.0 / by.0
            }
        }

        impl Sum for $kind {
            fn sum<I: Iterator<Item = Self>>(all: I) -> Self {
                all.fold(Self::ZERO, Add::add)
            }
        }
    )*};
}

kinds! {
    /// A length, stored in mm
    Length = LENGTH {
        /// Millimeters
        mm in_mm "mm",
        /// Micrometers
        um in_um "um",
        /// Centimeters
        cm in_cm "cm",
        /// Meters
        meters in_meters "m",
        /// Inches
        inches in_inches "in",
    }
    /// An area, stored in mm²
    Area = AREA {
        /// Square millimeters
        mm2 in_mm2 "mm2",
        /// Square centimeters
        cm2 in_cm2 "cm2",
    }
    /// A volume, stored in mm³
    Volume = VOLUME {
        /// Cubic millimeters
        mm3 in_mm3 "mm3",
        /// Cubic centimeters
        cm3 in_cm3 "cm3",
    }
    /// An angle, stored in degrees. It is never a plain number by itself
    Angle = ANGLE {
        /// Degrees
        degrees in_degrees "deg",
        /// Full turns
        turns in_turns "turn",
    }
    /// A mass, stored in tonnes
    Mass = MASS {
        /// Grams
        grams in_grams "g",
        /// Kilograms
        kg in_kg "kg",
    }
    /// A time, stored in seconds
    Time = TIME {
        /// Seconds
        seconds in_seconds "s",
        /// Minutes
        minutes in_minutes "min",
    }
    /// A force, stored in newtons
    Force = FORCE {
        /// Newtons
        newtons in_newtons "N",
        /// Kilonewtons
        kilonewtons in_kilonewtons "kN",
    }
    /// A pressure or a stress, stored in MPa, which is newtons per mm²
    Pressure = PRESSURE {
        /// Megapascals
        mpa in_mpa "MPa",
        /// Kilopascals
        kpa in_kpa "kPa",
        /// Gigapascals
        gpa in_gpa "GPa",
    }
    /// A density, stored in tonnes per mm³
    Density = DENSITY {
        /// Grams per cubic centimeter
        grams_per_cm3 in_grams_per_cm3 "g/cm3",
    }
    /// A torque, stored in newton millimeters
    Torque = TORQUE {
        /// Newton millimeters
        newton_mm in_newton_mm "Nmm",
        /// Newton meters
        newton_meters in_newton_meters "Nm",
    }
}

/// `one * other = product` for two unlike types, the other way round, and both quotients
macro_rules! products {
    ($($one:ident * $other:ident = $product:ident;)*) => {$(
        impl Mul<$other> for $one {
            type Output = $product;
            fn mul(self, other: $other) -> $product {
                $product(self.0 * other.0)
            }
        }

        impl Mul<$one> for $other {
            type Output = $product;
            fn mul(self, other: $one) -> $product {
                $product(self.0 * other.0)
            }
        }

        impl Div<$one> for $product {
            type Output = $other;
            fn div(self, by: $one) -> $other {
                $other(self.0 / by.0)
            }
        }

        impl Div<$other> for $product {
            type Output = $one;
            fn div(self, by: $other) -> $one {
                $one(self.0 / by.0)
            }
        }
    )*};
}

products! {
    Length * Area = Volume;
    Pressure * Area = Force;
    Force * Length = Torque;
    Pressure * Volume = Torque;
    Density * Volume = Mass;
}

impl Mul for Length {
    type Output = Area;
    fn mul(self, other: Self) -> Area {
        Area(self.0 * other.0)
    }
}

impl Div<Length> for Area {
    type Output = Length;
    fn div(self, by: Length) -> Length {
        Length(self.0 / by.0)
    }
}

impl Area {
    /// The side of a square with this area
    pub fn sqrt(self) -> Length {
        Length(self.0.sqrt())
    }
}

impl Volume {
    /// The side of a cube with this volume
    pub fn cbrt(self) -> Length {
        Length(self.0.cbrt())
    }
}

impl Length {
    /// The diagonal of a rectangle with these sides
    pub fn hypot(self, other: Self) -> Self {
        Self(self.0.hypot(other.0))
    }
}

impl Angle {
    /// From radians
    pub fn from_radians(count: f64) -> Self {
        Self(count.to_degrees())
    }

    /// As a plain number in radians, for a formula that needs one, such as the length of an arc
    pub fn radians(self) -> f64 {
        self.0 * std::f64::consts::PI / 180.0
    }

    /// The angle from the x axis to the point (x, y), above -180 and up to 180 degrees
    pub fn atan2(y: Length, x: Length) -> Self {
        Self::from_radians(y.0.atan2(x.0))
    }

    /// Sine and cosine. They are exactly 0, 1 or -1 at each quarter of a turn
    pub fn sin_cos(self) -> (f64, f64) {
        match self.0.rem_euclid(360.0) {
            0.0 => (0.0, 1.0),
            90.0 => (1.0, 0.0),
            180.0 => (0.0, -1.0),
            270.0 => (-1.0, 0.0),
            turn => (turn * std::f64::consts::PI / 180.0).sin_cos(),
        }
    }

    /// Sine, exact at each quarter of a turn
    pub fn sin(self) -> f64 {
        self.sin_cos().0
    }

    /// Cosine, exact at each quarter of a turn
    pub fn cos(self) -> f64 {
        self.sin_cos().1
    }

    /// Tangent. It is infinite at 90 degrees
    pub fn tan(self) -> f64 {
        let (sin, cos) = self.sin_cos();
        sin / cos
    }
}

#[cfg(kani)]
mod proofs;
