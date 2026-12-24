//! A value with its dimension, for places that learn the dimension only from a text

use std::cmp::Ordering;
use std::fmt;

use crate::{Dimension, Typed, Unit};

/// A value in the stored system together with what it measures
///
/// Rust code with a fixed dimension takes a type such as [`crate::Length`] instead
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quantity {
    /// In the stored system, see [`Dimension::stored_unit`]
    pub value: f64,
    /// What it measures
    pub dimension: Dimension,
}

/// A quantity of another dimension than the one that is needed
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mismatch {
    /// What the place takes
    pub expected: Dimension,
    /// What it got
    pub found: Dimension,
}

/// Why two quantities do not go together
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuantityError {
    /// A sum, a difference or a comparison of unlike dimensions
    Mismatch(Mismatch),
    /// A product with an exponent out of range
    TooManyPowers,
    /// The result is not a finite number, as after a division by zero
    NotFinite,
}

impl fmt::Display for Mismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "expected {}, found {}", self.expected, self.found)
    }
}

impl std::error::Error for Mismatch {}

impl fmt::Display for QuantityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Mismatch(mismatch) => mismatch.fmt(f),
            Self::TooManyPowers => crate::TooManyPowers.fmt(f),
            Self::NotFinite => f.write_str("the result is not a finite number"),
        }
    }
}

impl std::error::Error for QuantityError {}

impl From<Mismatch> for QuantityError {
    fn from(mismatch: Mismatch) -> Self {
        Self::Mismatch(mismatch)
    }
}

impl From<crate::TooManyPowers> for QuantityError {
    fn from(_: crate::TooManyPowers) -> Self {
        Self::TooManyPowers
    }
}

impl Quantity {
    /// A value in the stored system
    pub const fn new(value: f64, dimension: Dimension) -> Self {
        Self { value, dimension }
    }

    /// A plain number
    pub const fn number(value: f64) -> Self {
        Self::new(value, Dimension::NONE)
    }

    /// So many of a unit
    pub fn of(count: f64, unit: &Unit) -> Self {
        Self::new(unit.store(count), unit.dimension)
    }

    /// As a type with a fixed dimension, such as [`crate::Length`]
    pub fn typed<Q: Typed>(self) -> Result<Q, Mismatch> {
        self.expect(Q::DIMENSION).map(Q::from_stored)
    }

    /// The stored value, if the dimension is the expected one
    pub fn expect(self, expected: Dimension) -> Result<f64, Mismatch> {
        if self.dimension == expected {
            Ok(self.value)
        } else {
            Err(Mismatch {
                expected,
                found: self.dimension,
            })
        }
    }

    fn finite(value: f64, dimension: Dimension) -> Result<Self, QuantityError> {
        if value.is_finite() {
            Ok(Self { value, dimension })
        } else {
            Err(QuantityError::NotFinite)
        }
    }

    /// The sum of two like quantities
    pub fn plus(self, other: Self) -> Result<Self, QuantityError> {
        Self::finite(self.value + other.expect(self.dimension)?, self.dimension)
    }

    /// The difference of two like quantities
    pub fn minus(self, other: Self) -> Result<Self, QuantityError> {
        Self::finite(self.value - other.expect(self.dimension)?, self.dimension)
    }

    /// The product, with the dimension that it has
    pub fn times(self, other: Self) -> Result<Self, QuantityError> {
        Self::finite(
            self.value * other.value,
            self.dimension.times(other.dimension)?,
        )
    }

    /// The quotient, with the dimension that it has
    pub fn over(self, other: Self) -> Result<Self, QuantityError> {
        Self::finite(
            self.value / other.value,
            self.dimension.over(other.dimension)?,
        )
    }

    /// The order of two like quantities. A value that is no number has none
    pub fn compare(self, other: Self) -> Result<Option<Ordering>, Mismatch> {
        Ok(self.value.partial_cmp(&other.expect(self.dimension)?))
    }
}

impl<Q: Typed> From<Q> for Quantity {
    fn from(typed: Q) -> Self {
        Self::new(typed.stored(), Q::DIMENSION)
    }
}

/// As a literal that [`Quantity::parse`] reads back, as in `2.5mm`
///
/// A value comes back as the same one. A mass or a density has a scale in between that skips some values, and one of those comes
/// back as its neighbor, which then stays the same.
/// A dimension without a unit in the table prints its stored unit. A precision, as in `{:.2}`, rounds and drops zeros at the end
impl fmt::Display for Quantity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let unit = match self.dimension {
            // a kilogram reads better than 1200 g
            Dimension::MASS if self.value.abs() >= 1e-3 => Unit::find("kg"),
            other => Unit::of(other).next(),
        };
        // a mass near the largest number has no finite count of kilograms
        let fits = |unit: &&Unit| unit.count(self.value).is_finite() || !self.value.is_finite();
        let unit = unit.filter(fits);
        let counting = unit.unwrap_or(&Unit::PLAIN);
        let digits = match f.precision() {
            // a count that large has no places, and all its digits would say more than it knows
            Some(places) if counting.count(self.value).abs() < 1e15 => {
                rounded(counting.count(self.value), places)
            }
            _ => shortest(self.value, counting),
        };
        match unit {
            Some(unit) => write!(f, "{digits}{}", unit.symbol),
            None if self.dimension.is_none() => f.write_str(&digits),
            None => write!(f, "{digits} {}", self.dimension.stored_unit()),
        }
    }
}

/// With so many places at most, and no zeros at the end
fn rounded(count: f64, places: usize) -> String {
    let text = format!("{count:.places$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        &text
    };
    if text == "-0" {
        "0".to_string()
    } else {
        text.to_string()
    }
}

/// The fewest digits that come back to the same stored value, or to its neighbor where the scale of the unit skips it
fn shortest(stored: f64, unit: &Unit) -> String {
    let count = unit.count(stored);
    let same = (14..=16)
        .filter_map(|places| format!("{count:.places$e}").parse::<f64>().ok())
        .find(|n| unit.store(*n) == stored);
    let near = [count.next_down(), count.next_up()];
    let near = [near[0].next_down(), near[0], near[1], near[1].next_up()];
    let near = || near.into_iter().find(|n| unit.store(*n) == stored);
    let count = same.or_else(near).unwrap_or(count);
    if count != 0.0 && !(1e-6..1e15).contains(&count.abs()) {
        format!("{count:e}")
    } else {
        count.to_string()
    }
}

#[cfg(kani)]
mod proofs;
