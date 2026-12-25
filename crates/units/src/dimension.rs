//! What kind of quantity a value is

use std::fmt;

/// Whole exponents of length, mass, time, temperature and angle
///
/// A force is a mass times a length over a time squared. Angle is a dimension of its own, so an angle is never taken for a
/// plain number
///
/// No exponent goes past [`Dimension::MOST_POWER`], up or down, and no step on the way to a result may either. So brackets can decide
/// whether a product is taken: with a length to the power of 12, `a * b / b` is refused and `a * (b / b)` is not
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Dimension {
    length: i8,
    mass: i8,
    time: i8,
    temperature: i8,
    angle: i8,
}

/// An exponent left the range that a dimension can hold, which no real quantity needs
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooManyPowers;

impl fmt::Display for TooManyPowers {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a power of a dimension is outside -{0} to {0}",
            Dimension::MOST_POWER
        )
    }
}

impl std::error::Error for TooManyPowers {}

/// The dimensions that have a name, with the word a reader knows
const NAMED: &[(Dimension, &str)] = &[
    (Dimension::NONE, "Number"),
    (Dimension::LENGTH, "Length"),
    (Dimension::AREA, "Area"),
    (Dimension::VOLUME, "Volume"),
    (Dimension::ANGLE, "Angle"),
    (Dimension::MASS, "Mass"),
    (Dimension::TIME, "Time"),
    (Dimension::TEMPERATURE, "Temperature"),
    (Dimension::FORCE, "Force"),
    (Dimension::PRESSURE, "Pressure"),
    (Dimension::DENSITY, "Density"),
    (Dimension::TORQUE, "Torque"),
];

impl Dimension {
    /// The largest exponent, up or down
    pub const MOST_POWER: i8 = 12;

    /// A plain number
    pub const NONE: Self = Self::new(0, 0, 0, 0, 0);
    /// Stored in mm
    pub const LENGTH: Self = Self::new(1, 0, 0, 0, 0);
    /// Stored in mm²
    pub const AREA: Self = Self::new(2, 0, 0, 0, 0);
    /// Stored in mm³
    pub const VOLUME: Self = Self::new(3, 0, 0, 0, 0);
    /// Stored in tonnes
    pub const MASS: Self = Self::new(0, 1, 0, 0, 0);
    /// Stored in seconds
    pub const TIME: Self = Self::new(0, 0, 1, 0, 0);
    /// Stored in kelvin
    pub const TEMPERATURE: Self = Self::new(0, 0, 0, 1, 0);
    /// Stored in degrees
    pub const ANGLE: Self = Self::new(0, 0, 0, 0, 1);
    /// Stored in newtons
    pub const FORCE: Self = Self::new(1, 1, -2, 0, 0);
    /// Stored in MPa
    pub const PRESSURE: Self = Self::new(-1, 1, -2, 0, 0);
    /// Stored in tonnes per mm³
    pub const DENSITY: Self = Self::new(-3, 1, 0, 0, 0);
    /// Stored in newton millimeters. Work has the same dimension
    pub const TORQUE: Self = Self::new(2, 1, -2, 0, 0);

    const fn new(length: i8, mass: i8, time: i8, temperature: i8, angle: i8) -> Self {
        Self {
            length,
            mass,
            time,
            temperature,
            angle,
        }
    }

    const fn powers(self) -> [i8; 5] {
        [
            self.length,
            self.mass,
            self.time,
            self.temperature,
            self.angle,
        ]
    }

    /// Equality while compiling, where `==` cannot run
    pub(crate) const fn is(self, other: Self) -> bool {
        let (a, b) = (self.powers(), other.powers());
        a[0] == b[0] && a[1] == b[1] && a[2] == b[2] && a[3] == b[3] && a[4] == b[4]
    }

    fn combined(self, other: Self, with: impl Fn(i16, i16) -> i16) -> Result<Self, TooManyPowers> {
        let (a, b) = (self.powers(), other.powers());
        let mut all = [0i8; 5];
        for (at, power) in all.iter_mut().enumerate() {
            let sum = with(i16::from(a[at]), i16::from(b[at]));
            *power = i8::try_from(sum)
                .ok()
                .filter(|p| p.unsigned_abs() <= Self::MOST_POWER.unsigned_abs())
                .ok_or(TooManyPowers)?;
        }
        let [length, mass, time, temperature, angle] = all;
        Ok(Self {
            length,
            mass,
            time,
            temperature,
            angle,
        })
    }

    /// The dimension of a product
    pub fn times(self, other: Self) -> Result<Self, TooManyPowers> {
        self.combined(other, |a, b| a + b)
    }

    /// The dimension of a quotient
    pub fn over(self, other: Self) -> Result<Self, TooManyPowers> {
        self.combined(other, |a, b| a - b)
    }

    /// The dimension of a whole power
    pub fn power(self, exponent: i8) -> Result<Self, TooManyPowers> {
        self.combined(Self::NONE, |a, _| a * i16::from(exponent))
    }

    /// The dimension of a square root, where all exponents are even
    pub fn root(self) -> Option<Self> {
        let even = self.powers().iter().all(|p| p % 2 == 0);
        even.then(|| {
            Self::new(
                self.length / 2,
                self.mass / 2,
                self.time / 2,
                self.temperature / 2,
                self.angle / 2,
            )
        })
    }

    /// Whether this is a plain number
    pub fn is_none(self) -> bool {
        self == Self::NONE
    }

    /// The name of a dimension that has one, as in `Length`
    pub fn name(self) -> Option<&'static str> {
        NAMED
            .iter()
            .find(|(dimension, _)| *dimension == self)
            .map(|(_, name)| *name)
    }

    /// The dimension with this name
    pub fn named(name: &str) -> Option<Self> {
        NAMED
            .iter()
            .find(|(_, own)| *own == name)
            .map(|(dimension, _)| *dimension)
    }

    /// All names, for a search of the nearest one
    pub fn names() -> impl Iterator<Item = &'static str> {
        NAMED.iter().map(|(_, name)| *name)
    }
}

/// The name, or a product of names as in `Length^4` or `Mass / Time^2`
impl fmt::Display for Dimension {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(name) = self.name() {
            return f.pad(name);
        }
        let words = ["Length", "Mass", "Time", "Temperature", "Angle"];
        f.write_str(&product(words.into_iter().zip(self.powers()), "Number"))
    }
}

impl Dimension {
    /// The unit in which a value of this dimension is stored, as in `mm^4`
    pub fn stored_unit(self) -> String {
        product(
            ["mm", "t", "s", "K", "deg"].into_iter().zip(self.powers()),
            "1",
        )
    }
}

/// Powers above zero, then those below it behind a slash
fn product(factors: impl Iterator<Item = (&'static str, i8)>, nothing: &str) -> String {
    let (mut above, mut below) = (Vec::new(), Vec::new());
    for (word, power) in factors {
        let written = match power.unsigned_abs() {
            0 => continue,
            1 => word.to_string(),
            more => format!("{word}^{more}"),
        };
        if power > 0 {
            above.push(written)
        } else {
            below.push(written)
        }
    }
    let above = if above.is_empty() {
        nothing.to_string()
    } else {
        above.join(" * ")
    };
    match below.as_slice() {
        [] => above,
        [one] => format!("{above} / {one}"),
        more => format!("{above} / ({})", more.join(" * ")),
    }
}

#[cfg(kani)]
mod proofs;
