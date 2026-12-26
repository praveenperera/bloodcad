//! Places and distances in a drawing and in space

use std::fmt;
use std::ops::{Add, Mul, Neg, Sub};

use feruscad_kernel::{V2, V3, trig, v2, v3};
use feruscad_units::{Angle, Length};

use crate::digest::{Digested, Digester};

macro_rules! points {
    ($(#[$doc:meta])* $name:ident, $vector:ident, $make:ident, ($($axis:ident),+), $tuple:ty) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct $name {
            $(
                #[doc = concat!("Along ", stringify!($axis))]
                pub $axis: Length,
            )+
        }

        impl $name {
            /// Zero along each axis
            pub const ORIGIN: Self = Self { $($axis: Length::ZERO),+ };

            /// From its lengths along each axis
            pub const fn new($($axis: Length),+) -> Self {
                Self { $($axis),+ }
            }

            /// The distance to another point
            pub fn distance_to(self, other: Self) -> Length {
                Length::mm(($vector::from(self) - $vector::from(other)).len())
            }
        }

        impl From<$name> for $vector {
            fn from(p: $name) -> Self {
                $make($(p.$axis.in_mm()),+)
            }
        }

        impl From<$vector> for $name {
            fn from(p: $vector) -> Self {
                Self { $($axis: Length::mm(p.$axis)),+ }
            }
        }

        impl From<$tuple> for $name {
            fn from(($($axis),+): $tuple) -> Self {
                Self { $($axis),+ }
            }
        }

        impl Add for $name {
            type Output = Self;
            fn add(self, other: Self) -> Self {
                Self { $($axis: self.$axis + other.$axis),+ }
            }
        }

        impl Sub for $name {
            type Output = Self;
            fn sub(self, other: Self) -> Self {
                Self { $($axis: self.$axis - other.$axis),+ }
            }
        }

        impl Neg for $name {
            type Output = Self;
            fn neg(self) -> Self {
                Self { $($axis: -self.$axis),+ }
            }
        }

        impl Mul<f64> for $name {
            type Output = Self;
            fn mul(self, times: f64) -> Self {
                Self { $($axis: self.$axis * times),+ }
            }
        }
    };
}

points! {
    /// A place in a drawing, or the way from one place to another
    Point2, V2, v2, (x, y), (Length, Length)
}
points! {
    /// A place in space, or the way from one place to another. `z` is up
    Point3, V3, v3, (x, y, z), (Length, Length, Length)
}

impl fmt::Display for Point2 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "({}, {})", self.x, self.y)
    }
}

impl fmt::Display for Point3 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "({}, {}, {})", self.x, self.y, self.z)
    }
}

/// The place at a distance from the origin, in a direction that turns counterclockwise from +x
pub fn polar(radius: Length, angle: Angle) -> Point2 {
    let (sin, cos) = trig::sin_cos_degrees(angle.in_degrees());
    Point2::new(radius * cos, radius * sin)
}

impl Digested for Point3 {
    fn digest_into(&self, d: &mut Digester) {
        let Self { x, y, z } = self;
        d.all(&[x, y, z]);
    }
}
