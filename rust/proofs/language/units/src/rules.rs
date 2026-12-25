//! The rules of units as `docs/language.md` states them, written anew and without a look at the code of the product
//!
//! Nothing here uses a type or a function of the crates that it is compared with

use std::fmt;

/// Powers of length, mass, time, temperature and angle
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Powers(pub [i32; 5]);

/// No power goes past this one
const MOST: i32 = 12;

impl Powers {
    /// A plain number
    pub const NONE: Self = Self([0; 5]);
    /// An angle
    pub const ANGLE: Self = Self([0, 0, 0, 0, 1]);

    fn with(self, other: Self, of: impl Fn(i32, i32) -> i32) -> Option<Self> {
        let all = std::array::from_fn(|at| of(self.0[at], other.0[at]));
        Self(all).in_limit()
    }

    fn in_limit(self) -> Option<Self> {
        self.0.iter().all(|p| p.abs() <= MOST).then_some(self)
    }

    /// Of a product, unless a power is past the limit
    pub fn times(self, other: Self) -> Option<Self> {
        self.with(other, |a, b| a + b)
    }

    /// Of a quotient
    pub fn over(self, other: Self) -> Option<Self> {
        self.with(other, |a, b| a - b)
    }

    /// Of a power
    pub fn power(self, n: i32) -> Option<Self> {
        self.with(Self::NONE, |a, _| a * n)
    }

    /// Of a square root
    pub fn root(self) -> Option<Self> {
        let is_even = self.0.iter().all(|p| p % 2 == 0);
        is_even.then(|| Self(self.0.map(|p| p / 2)))
    }
}

/// What a value is, as far as units go
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    /// `Int`
    Whole,
    /// A quantity, or a `Number` without powers
    Of(Powers),
    /// `Bool`
    Truth,
    /// A `0` as it is written
    Zero,
}

impl Type {
    /// `Number`
    pub const NUMBER: Self = Self::Of(Powers::NONE);
    /// `Angle`
    pub const ANGLE: Self = Self::Of(Powers::ANGLE);

    /// Its powers, if it is a number or a quantity
    pub fn powers(self) -> Option<Powers> {
        match self {
            Self::Whole | Self::Zero => Some(Powers::NONE),
            Self::Of(powers) => Some(powers),
            Self::Truth => None,
        }
    }

    /// Whether a value of this type stands where `other` is expected: the same type, an `Int` for a `Number`, or a bare zero
    pub fn fits(self, other: Self) -> bool {
        self == other
            || self == Self::Whole && other == Self::NUMBER
            || self == Self::Zero && other != Self::Truth
    }

    /// The type of two values that have to be alike, as in a list
    pub fn alike(self, other: Self) -> Option<Self> {
        if self.fits(other) {
            Some(other)
        } else {
            other.fits(self).then_some(self)
        }
    }
}

/// As a model writes it, so that no name of the product is needed
impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let powers = match self {
            Self::Whole | Self::Zero => return f.write_str("Int"),
            Self::Truth => return f.write_str("Bool"),
            Self::Of(powers) if *powers == Powers::NONE => return f.write_str("Number"),
            Self::Of(powers) => powers,
        };
        let names = ["Length", "Mass", "Time", "Temperature", "Angle"];
        let mut before = "";
        for (name, power) in names.iter().zip(powers.0).filter(|(_, power)| *power != 0) {
            write!(f, "{before}{name}^{power}")?;
            before = " * ";
        }
        Ok(())
    }
}

/// The types that stand for all others: each one with a name, and some that only a product or a quotient gives
pub fn types() -> Vec<(&'static str, Type)> {
    let named = [
        ("Length", [1, 0, 0, 0, 0]),
        ("Area", [2, 0, 0, 0, 0]),
        ("Volume", [3, 0, 0, 0, 0]),
        ("Angle", [0, 0, 0, 0, 1]),
        ("Mass", [0, 1, 0, 0, 0]),
        ("Time", [0, 0, 1, 0, 0]),
        ("Temperature", [0, 0, 0, 1, 0]),
        ("Force", [1, 1, -2, 0, 0]),
        ("Pressure", [-1, 1, -2, 0, 0]),
        ("Density", [-3, 1, 0, 0, 0]),
        ("Torque", [2, 1, -2, 0, 0]),
        ("Length^4", [4, 0, 0, 0, 0]),
        ("Length^12", [12, 0, 0, 0, 0]),
        ("Length^-12", [-12, 0, 0, 0, 0]),
        ("Number / Length", [-1, 0, 0, 0, 0]),
        ("Length * Angle", [1, 0, 0, 0, 1]),
        ("Angle^2", [0, 0, 0, 0, 2]),
        ("Length / Time", [1, 0, -1, 0, 0]),
    ];
    let named = named.map(|(name, powers)| (name, Type::Of(Powers(powers))));
    let mut all = vec![("Int", Type::Whole), ("Number", Type::NUMBER)];
    all.extend(named);
    all
}
