//! The one table of units, for literals, parsing and printing

use crate::Dimension;

/// A unit with its exact size in the stored system
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Unit {
    /// As it stands behind a number, as in `mm`
    pub symbol: &'static str,
    /// In words, for a list of units
    pub name: &'static str,
    /// What it measures
    pub dimension: Dimension,
    /// The size is `up / down` stored units. Two whole numbers keep `2g` exact, where a factor of 0.000001 would not be
    up: f64,
    down: f64,
}

const fn unit(
    symbol: &'static str,
    name: &'static str,
    dimension: Dimension,
    up: f64,
    down: f64,
) -> Unit {
    Unit {
        symbol,
        name,
        dimension,
        up,
        down,
    }
}

/// Every unit. The first one of a dimension prints its values, except that masses from 1 kg up print in kg
pub static UNITS: &[Unit] = TABLE;

const TABLE: &[Unit] = &[
    unit("mm", "millimeters", Dimension::LENGTH, 1.0, 1.0),
    unit("um", "micrometers", Dimension::LENGTH, 1.0, 1e3),
    unit("cm", "centimeters", Dimension::LENGTH, 10.0, 1.0),
    unit("m", "meters", Dimension::LENGTH, 1e3, 1.0),
    unit("in", "inches", Dimension::LENGTH, 25.4, 1.0),
    unit("ft", "feet", Dimension::LENGTH, 304.8, 1.0),
    unit("mm2", "square millimeters", Dimension::AREA, 1.0, 1.0),
    unit("cm2", "square centimeters", Dimension::AREA, 100.0, 1.0),
    unit("m2", "square meters", Dimension::AREA, 1e6, 1.0),
    unit("mm3", "cubic millimeters", Dimension::VOLUME, 1.0, 1.0),
    unit("cm3", "cubic centimeters", Dimension::VOLUME, 1e3, 1.0),
    unit("ml", "milliliters", Dimension::VOLUME, 1e3, 1.0),
    unit("l", "liters", Dimension::VOLUME, 1e6, 1.0),
    unit("deg", "degrees", Dimension::ANGLE, 1.0, 1.0),
    unit(
        "rad",
        "radians",
        Dimension::ANGLE,
        180.0,
        std::f64::consts::PI,
    ),
    unit("turn", "full turns", Dimension::ANGLE, 360.0, 1.0),
    unit("g", "grams", Dimension::MASS, 1.0, 1e6),
    unit("kg", "kilograms", Dimension::MASS, 1.0, 1e3),
    unit("t", "tonnes", Dimension::MASS, 1.0, 1.0),
    unit("s", "seconds", Dimension::TIME, 1.0, 1.0),
    unit("ms", "milliseconds", Dimension::TIME, 1.0, 1e3),
    unit("min", "minutes", Dimension::TIME, 60.0, 1.0),
    unit("h", "hours", Dimension::TIME, 3600.0, 1.0),
    unit("K", "kelvin", Dimension::TEMPERATURE, 1.0, 1.0),
    unit("N", "newtons", Dimension::FORCE, 1.0, 1.0),
    unit("kN", "kilonewtons", Dimension::FORCE, 1e3, 1.0),
    unit("MPa", "megapascals", Dimension::PRESSURE, 1.0, 1.0),
    unit("kPa", "kilopascals", Dimension::PRESSURE, 1.0, 1e3),
    unit("GPa", "gigapascals", Dimension::PRESSURE, 1e3, 1.0),
    // a pound of force is 4.4482216152605 N and an inch 25.4 mm, both exact
    unit(
        "psi",
        "pounds per square inch",
        Dimension::PRESSURE,
        4.4482216152605,
        645.16,
    ),
    unit(
        "ksi",
        "thousand pounds per square inch",
        Dimension::PRESSURE,
        4448.2216152605,
        645.16,
    ),
    unit(
        "g/cm3",
        "grams per cubic centimeter",
        Dimension::DENSITY,
        1.0,
        1e9,
    ),
    unit(
        "kg/m3",
        "kilograms per cubic meter",
        Dimension::DENSITY,
        1.0,
        1e12,
    ),
    unit("Nmm", "newton millimeters", Dimension::TORQUE, 1.0, 1.0),
    unit("Nm", "newton meters", Dimension::TORQUE, 1e3, 1.0),
];

impl Unit {
    /// The stored value itself
    pub(crate) const PLAIN: Self = unit("", "", Dimension::NONE, 1.0, 1.0);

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
    pub fn store(&self, count: f64) -> f64 {
        count * self.up / self.down
    }

    /// How many of this unit a stored value is
    pub fn count(&self, stored: f64) -> f64 {
        stored * self.down / self.up
    }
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
