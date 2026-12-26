//! Quantities: what they measure, and how large their units are
//!
//! A size is kept in millimeters, tonnes, seconds, kelvin and degrees, as `DESIGN.md` says. So a newton is one
//! tonne times a millimeter over a second squared, and a megapascal one newton over a square millimeter

use std::fmt;

/// The powers of length, mass, time, temperature and angle
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Powers(pub [i32; 5]);

/// A plain number
pub const NUMBER: Powers = Powers([0; 5]);
/// A length
pub const LENGTH: Powers = Powers([1, 0, 0, 0, 0]);
/// An angle
pub const ANGLE: Powers = Powers([0, 0, 0, 0, 1]);
/// A mass
pub const MASS: Powers = Powers([0, 1, 0, 0, 0]);

/// The names that a type can have, with their powers
pub const KINDS: [(&str, Powers); 11] = [
    ("Length", LENGTH),
    ("Area", Powers([2, 0, 0, 0, 0])),
    ("Volume", Powers([3, 0, 0, 0, 0])),
    ("Angle", ANGLE),
    ("Mass", MASS),
    ("Time", Powers([0, 0, 1, 0, 0])),
    ("Temperature", Powers([0, 0, 0, 1, 0])),
    ("Force", Powers([1, 1, -2, 0, 0])),
    ("Pressure", Powers([-1, 1, -2, 0, 0])),
    ("Density", Powers([-3, 1, 0, 0, 0])),
    ("Torque", Powers([2, 1, -2, 0, 0])),
];

/// The largest power that a quantity may have, in either direction
pub const MOST_POWER: i32 = 12;

impl Powers {
    /// Of a product with `times` as many powers of the other one. Nothing if a power gets too large
    pub fn with(self, other: Self, times: i32) -> Option<Self> {
        let mut powers = self.0;
        for (own, more) in powers.iter_mut().zip(other.0) {
            *own += times * more;
            if own.abs() > MOST_POWER {
                return None;
            }
        }
        Some(Self(powers))
    }

    /// Of the side of a square with this as its area
    pub fn half(self) -> Option<Self> {
        let even = self.0.iter().all(|own| own % 2 == 0);
        even.then(|| Self(self.0.map(|own| own / 2)))
    }
}

/// A unit behind a number
#[derive(Debug, PartialEq)]
pub struct Unit {
    /// As a program writes it
    pub name: &'static str,
    /// What it measures
    pub powers: Powers,
    /// How much of what is kept one of these is
    pub factor: Factor,
}

/// How large a unit is
#[derive(Debug, PartialEq)]
pub enum Factor {
    /// So many times as large as what is kept, with a power of ten
    Exact(u32, i32),
    /// Pounds per square inch, in multiples of one pound
    Pounds(u32),
    /// Half a turn has pi of them
    Radians,
}

const fn kept(name: &'static str, powers: [i32; 5], factor: Factor) -> Unit {
    Unit {
        name,
        powers: Powers(powers),
        factor,
    }
}

use Factor::{Exact, Radians};

/// All units that `feruscad explain unknown_unit` lists
pub static UNITS: [Unit; 37] = [
    kept("um", [1, 0, 0, 0, 0], Exact(1, -3)),
    kept("µm", [1, 0, 0, 0, 0], Exact(1, -3)),
    kept("μm", [1, 0, 0, 0, 0], Exact(1, -3)),
    kept("mm", [1, 0, 0, 0, 0], Exact(1, 0)),
    kept("cm", [1, 0, 0, 0, 0], Exact(1, 1)),
    kept("m", [1, 0, 0, 0, 0], Exact(1, 3)),
    kept("in", [1, 0, 0, 0, 0], Exact(254, -1)),
    kept("ft", [1, 0, 0, 0, 0], Exact(3048, -1)),
    kept("deg", [0, 0, 0, 0, 1], Exact(1, 0)),
    kept("rad", [0, 0, 0, 0, 1], Radians),
    kept("turn", [0, 0, 0, 0, 1], Exact(360, 0)),
    kept("mm2", [2, 0, 0, 0, 0], Exact(1, 0)),
    kept("cm2", [2, 0, 0, 0, 0], Exact(1, 2)),
    kept("m2", [2, 0, 0, 0, 0], Exact(1, 6)),
    kept("mm3", [3, 0, 0, 0, 0], Exact(1, 0)),
    kept("cm3", [3, 0, 0, 0, 0], Exact(1, 3)),
    kept("ml", [3, 0, 0, 0, 0], Exact(1, 3)),
    kept("l", [3, 0, 0, 0, 0], Exact(1, 6)),
    kept("g", [0, 1, 0, 0, 0], Exact(1, -6)),
    kept("kg", [0, 1, 0, 0, 0], Exact(1, -3)),
    kept("t", [0, 1, 0, 0, 0], Exact(1, 0)),
    kept("ms", [0, 0, 1, 0, 0], Exact(1, -3)),
    kept("s", [0, 0, 1, 0, 0], Exact(1, 0)),
    kept("min", [0, 0, 1, 0, 0], Exact(60, 0)),
    kept("h", [0, 0, 1, 0, 0], Exact(3600, 0)),
    kept("K", [0, 0, 0, 1, 0], Exact(1, 0)),
    kept("N", [1, 1, -2, 0, 0], Exact(1, 0)),
    kept("kN", [1, 1, -2, 0, 0], Exact(1, 3)),
    kept("kPa", [-1, 1, -2, 0, 0], Exact(1, -3)),
    kept("MPa", [-1, 1, -2, 0, 0], Exact(1, 0)),
    kept("GPa", [-1, 1, -2, 0, 0], Exact(1, 3)),
    kept("psi", [-1, 1, -2, 0, 0], Factor::Pounds(1)),
    kept("ksi", [-1, 1, -2, 0, 0], Factor::Pounds(1000)),
    kept("Nmm", [2, 1, -2, 0, 0], Exact(1, 0)),
    kept("Nm", [2, 1, -2, 0, 0], Exact(1, 3)),
    kept("g/cm3", [-3, 1, 0, 0, 0], Exact(1, -9)),
    kept("kg/m3", [-3, 1, 0, 0, 0], Exact(1, -12)),
];

/// The unit with this name, if the documentation lists it
pub fn unit(name: &str) -> Option<&'static Unit> {
    UNITS.iter().find(|own| own.name == name)
}

impl Unit {
    /// So many of this unit, as they are kept. The letters are those of the number in the text. It is rounded once, from the
    /// exact product for decimal factors, so `0.3m` is the same as `300mm`
    pub fn size_of(&self, letters: &str) -> f64 {
        let Exact(times, tens) = self.factor else {
            let count: f64 = letters.parse().unwrap_or(f64::INFINITY);
            if let Factor::Pounds(scale) = self.factor {
                // international pound, standard gravity and inches in millimeters
                return count * (f64::from(scale) * 0.453_592_37 * 9.806_65 / 25.4_f64.powi(2));
            }
            return count * 180.0 / std::f64::consts::PI;
        };
        let (number, power) = letters.split_once(['e', 'E']).unwrap_or((letters, "0"));
        let (whole, part) = number.split_once('.').unwrap_or((number, ""));
        let power: i64 = power.parse().unwrap_or(i64::from(i32::MAX));
        let power = power + i64::from(tens) - part.len() as i64;
        // the product of all digits, from the last one on
        let mut digits = Vec::new();
        let mut carried = 0;
        for own in whole.bytes().chain(part.bytes()).rev() {
            carried += u64::from(own - b'0') * u64::from(times);
            digits.push(char::from(b'0' + (carried % 10) as u8));
            carried /= 10;
        }
        let digits: String = digits.iter().rev().collect();
        format!("{carried}{digits}e{power}")
            .parse()
            .unwrap_or(f64::INFINITY)
    }
}

/// How `dbg` writes a type of quantity: `Length`, or `Length^2 * Mass`
impl fmt::Display for Powers {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if *self == NUMBER {
            return f.write_str("Number");
        }
        match KINDS.iter().find(|(_, powers)| powers == self) {
            Some((name, _)) => f.write_str(name),
            None => write!(f, "{:?}", self.0),
        }
    }
}
