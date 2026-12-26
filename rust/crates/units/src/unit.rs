//! The one table of units, for literals, parsing and printing

use std::f64::consts::PI;

use crate::Dimension;
use crate::text::Decimal;

/// A unit with its exact size in the stored system
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Unit {
    /// As it stands behind a number, as in `mm`
    pub symbol: &'static str,
    /// In words, for a list of units
    pub name: &'static str,
    /// What it measures
    pub dimension: Dimension,
    size: Size,
}

/// How many stored units one of a unit is
#[derive(Clone, Copy, Debug, PartialEq)]
enum Size {
    /// A whole number with its point moved to the left by so many places, so 254 and 1 are the 25.4 mm of an inch
    Decimal { digits: u32, places: u8 },
    /// A fraction of two whole numbers, for a size that has no end as a decimal
    Fraction { up: u64, down: u64 },
    /// `180 / pi`, which has no end as a decimal
    Radian,
}

const fn unit(symbol: &'static str, name: &'static str, dimension: Dimension, size: Size) -> Unit {
    Unit {
        symbol,
        name,
        dimension,
        size,
    }
}

/// A size of `digits / 10^places` stored units
const fn decimal(digits: u32, places: u8) -> Size {
    Size::Decimal { digits, places }
}

/// Every unit. The first one of a dimension prints its values, except that masses from 1 kg up print in kg
pub static UNITS: &[Unit] = TABLE;

const TABLE: &[Unit] = &[
    unit("mm", "millimeters", Dimension::LENGTH, decimal(1, 0)),
    unit("um", "micrometers", Dimension::LENGTH, decimal(1, 3)),
    unit("cm", "centimeters", Dimension::LENGTH, decimal(10, 0)),
    unit("m", "meters", Dimension::LENGTH, decimal(1000, 0)),
    unit("in", "inches", Dimension::LENGTH, decimal(254, 1)),
    unit("ft", "feet", Dimension::LENGTH, decimal(3048, 1)),
    unit("mm2", "square millimeters", Dimension::AREA, decimal(1, 0)),
    unit(
        "cm2",
        "square centimeters",
        Dimension::AREA,
        decimal(100, 0),
    ),
    unit(
        "m2",
        "square meters",
        Dimension::AREA,
        decimal(1_000_000, 0),
    ),
    unit("mm3", "cubic millimeters", Dimension::VOLUME, decimal(1, 0)),
    unit(
        "cm3",
        "cubic centimeters",
        Dimension::VOLUME,
        decimal(1000, 0),
    ),
    unit("ml", "milliliters", Dimension::VOLUME, decimal(1000, 0)),
    unit("l", "liters", Dimension::VOLUME, decimal(1_000_000, 0)),
    unit("deg", "degrees", Dimension::ANGLE, decimal(1, 0)),
    unit("rad", "radians", Dimension::ANGLE, Size::Radian),
    unit("turn", "full turns", Dimension::ANGLE, decimal(360, 0)),
    unit("g", "grams", Dimension::MASS, decimal(1, 6)),
    unit("kg", "kilograms", Dimension::MASS, decimal(1, 3)),
    unit("t", "tonnes", Dimension::MASS, decimal(1, 0)),
    unit("s", "seconds", Dimension::TIME, decimal(1, 0)),
    unit("ms", "milliseconds", Dimension::TIME, decimal(1, 3)),
    unit("min", "minutes", Dimension::TIME, decimal(60, 0)),
    unit("h", "hours", Dimension::TIME, decimal(3600, 0)),
    unit("K", "kelvin", Dimension::TEMPERATURE, decimal(1, 0)),
    unit("N", "newtons", Dimension::FORCE, decimal(1, 0)),
    unit("kN", "kilonewtons", Dimension::FORCE, decimal(1000, 0)),
    unit("MPa", "megapascals", Dimension::PRESSURE, decimal(1, 0)),
    unit("kPa", "kilopascals", Dimension::PRESSURE, decimal(1, 3)),
    unit("GPa", "gigapascals", Dimension::PRESSURE, decimal(1000, 0)),
    // a pound of force is 4.4482216152605 N and an inch 25.4 mm, both exact
    unit(
        "psi",
        "pounds per square inch",
        Dimension::PRESSURE,
        Size::Fraction {
            up: 8_896_443_230_521,
            down: 1_290_320_000_000_000,
        },
    ),
    unit(
        "ksi",
        "thousand pounds per square inch",
        Dimension::PRESSURE,
        Size::Fraction {
            up: 8_896_443_230_521,
            down: 1_290_320_000_000,
        },
    ),
    unit(
        "g/cm3",
        "grams per cubic centimeter",
        Dimension::DENSITY,
        decimal(1, 9),
    ),
    unit(
        "kg/m3",
        "kilograms per cubic meter",
        Dimension::DENSITY,
        decimal(1, 12),
    ),
    unit(
        "Nmm",
        "newton millimeters",
        Dimension::TORQUE,
        decimal(1, 0),
    ),
    unit("Nm", "newton meters", Dimension::TORQUE, decimal(1000, 0)),
];

impl Unit {
    /// A plain number, and a stored value itself
    pub(crate) const PLAIN: Self = unit("", "", Dimension::NONE, decimal(1, 0));

    /// The unit with this symbol
    pub fn find(symbol: &str) -> Option<&'static Self> {
        let (unit, len) = Self::at_start(symbol)?;
        (len == symbol.len()).then_some(unit)
    }

    /// The longest unit at the start of a text that no letter, digit or `_` follows, and how many bytes it takes there
    pub fn at_start(text: &str) -> Option<(&'static Self, usize)> {
        let ends = |rest: &str| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_');
        // the sign for micro has two code points, and few keyboards have either
        let micro = ["µm", "μm"].map(|written| (written, "um"));
        let spellings = UNITS.iter().map(|unit| (unit.symbol, unit.symbol));
        let (written, symbol) = spellings
            .chain(micro)
            .filter(|(written, _)| text.strip_prefix(written).is_some_and(ends))
            .max_by_key(|(written, _)| written.len())?;
        let unit = UNITS.iter().find(|unit| unit.symbol == symbol)?;
        Some((unit, written.len()))
    }

    /// The units that measure this dimension, the usual one first
    pub fn of(dimension: Dimension) -> impl Iterator<Item = &'static Self> {
        UNITS.iter().filter(move |unit| unit.dimension == dimension)
    }

    /// So many of this unit, in the stored system
    ///
    /// It is the `f64` nearest to the count that is given times the exact size of the unit. A count such as 0.1 is no exact tenth, so
    /// `0.1in` read by [`Quantity::parse`](crate::Quantity::parse) can be the neighbor of it. A radian is rounded three times
    pub fn store(&self, count: f64) -> f64 {
        match self.size {
            Size::Decimal { digits, places: 0 } => count * f64::from(digits),
            Size::Decimal { digits: 1, places } => count / ten_to(places) as f64,
            Size::Decimal { digits, places } => scaled(count, digits.into(), ten_to(places)),
            Size::Fraction { up, down } => scaled(count, up, down),
            Size::Radian => turned(count, 180.0, PI),
        }
    }

    /// What a decimal number says of this unit, as the nearest `f64` to exactly that. A unit whose size is no decimal takes the
    /// nearest one to the count first
    pub(crate) fn read(&self, count: &Decimal<'_>) -> f64 {
        match self.size {
            Size::Decimal { digits, places } => count.nearest(digits, places),
            Size::Fraction { .. } | Size::Radian => self.store(count.nearest(1, 0)),
        }
    }

    /// By how many places the point of a stored value moves to the right to give a count of this unit, if that is all that it takes
    pub(crate) fn moves_point_by(&self) -> Option<u8> {
        match self.size {
            Size::Decimal { digits: 1, places } => Some(places),
            Size::Decimal { .. } | Size::Fraction { .. } | Size::Radian => None,
        }
    }

    /// How many of this unit a stored value is, as the nearest `f64`. For radians it is rounded three times
    pub fn count(&self, stored: f64) -> f64 {
        match self.size {
            Size::Decimal { digits, places: 0 } => stored / f64::from(digits),
            Size::Decimal { digits: 1, places } => stored * ten_to(places) as f64,
            Size::Decimal { digits, places } => scaled(stored, ten_to(places), digits.into()),
            Size::Fraction { up, down } => scaled(stored, down, up),
            Size::Radian => turned(stored, PI, 180.0),
        }
    }
}

/// `value * up / down` in steps of `f64`, for a size without an end. The first step is not too large where the result is not
fn turned(value: f64, up: f64, down: f64) -> f64 {
    let product = value * up;
    if product.is_finite() {
        product / down
    } else {
        value / down * up
    }
}

/// Exact as `f64` up to 10^22, and no unit needs more than 10^12
const fn ten_to(places: u8) -> u64 {
    10_u64.pow(places as u32)
}

/// Bits of an `f64` behind its first one
const FRACTION: u32 = f64::MANTISSA_DIGITS - 1;

/// The power of the last bit of the smallest number, and of all below 2^-1022
const LEAST: i32 = f64::MIN_EXP - f64::MANTISSA_DIGITS as i32;

/// `count * up / down`, rounded once to the nearest `f64`, and to the even one of two that are as near
///
/// Two steps of `f64` would round twice, and make 76.19999999999999 of 3 inches
fn scaled(count: f64, up: u64, down: u64) -> f64 {
    if count == 0.0 || !count.is_finite() {
        return count;
    }
    // the count is a whole number times a power of two
    let bits = count.abs().to_bits();
    let fraction = bits & ((1 << FRACTION) - 1);
    let (whole, power) = match (bits >> FRACTION) as i32 {
        0 => (fraction, LEAST),
        own => (fraction | 1 << FRACTION, LEAST + own - 1),
    };
    // a count has 53 bits and the size of a unit fewer than 64, so all of the product fits
    let product = u128::from(whole) * u128::from(up);
    let room = product.leading_zeros();
    let (product, down) = (product << room, u128::from(down));
    // a rest only matters for which side of a half it is on, so one bit stands for all of it
    let quotient = (product / down) | u128::from(product % down != 0);
    // the quotient has at least 64 bits
    rounded(quotient, power - room as i32).copysign(count)
}

/// `whole * 2^power` as the nearest `f64`, and as the even one of two that are as near. The whole number has 64 bits or more
fn rounded(whole: u128, power: i32) -> f64 {
    // cut off what a number of that size has no bits for
    let long = u128::BITS - whole.leading_zeros();
    let cut = (long as i32 - f64::MANTISSA_DIGITS as i32).max(LEAST - power);
    if cut > u128::BITS as i32 {
        // less than half of the smallest number
        return 0.0;
    }
    // at least 11, as the whole number has so many bits more than an `f64`
    let half = 1_u128 << (cut - 1);
    let kept = whole.checked_shr(cut as u32).unwrap_or(0);
    let rest = whole & (half | (half - 1));
    let is_up = rest > half || (rest == half && kept % 2 == 1);
    let near = (kept + u128::from(is_up)) as u64;
    // the first of the 53 bits adds one to the exponent, and so does a carry into a 54th
    let exponent = (power + cut - LEAST) as u64;
    let bits = (exponent << FRACTION) + near;
    f64::from_bits(bits.min(f64::INFINITY.to_bits()))
}

/// The unit with this symbol, looked up while compiling, so that a type cannot name a unit of another dimension
pub(crate) const fn known(symbol: &str, dimension: Dimension) -> Unit {
    let mut at = 0;
    while at < TABLE.len() {
        if same(TABLE[at].symbol.as_bytes(), symbol.as_bytes()) {
            assert!(
                TABLE[at].dimension.is(dimension),
                "the unit has another dimension"
            );
            return TABLE[at];
        }
        at += 1;
    }
    panic!("there is no such unit")
}

const fn same(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut at = 0;
    while at < a.len() {
        if a[at] != b[at] {
            return false;
        }
        at += 1;
    }
    true
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::scaled;

    /// No unit of today leaves a rest that small, so it takes a size that is made for it
    #[test]
    fn a_rest_far_behind_a_half_still_rounds_up() {
        const DOWN: u64 = 1_000_000_000_039;
        // times 2^41 this is one more than some times `DOWN`
        let first = (0..41).fold(1, |rest, _| {
            (if rest % 2 == 0 { rest } else { rest + DOWN }) / 2
        });
        let mut tried = 0;
        for count in (first..1 << 53).step_by(DOWN as usize) {
            // so `count * 2^40 / DOWN` is a half of a whole number, and less than 2^-93 of it more
            let twice = (u128::from(count) << 41) / u128::from(DOWN);
            // only a half behind an even number of 53 bits tells the rest from none
            if twice >> 53 == 1 && twice % 4 == 1 {
                let up = (twice / 2 + 1) as f64 / (1_u64 << 40) as f64;
                assert_eq!(scaled(count as f64, 1, DOWN), up, "{count}");
                tried += 1;
            }
        }
        assert!(tried > 1000, "{tried}");
    }
}
