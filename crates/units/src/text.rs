//! Numbers and quantities from text

use std::fmt;
use std::str::FromStr;

use crate::{Quantity, Unit};

/// The start of a text that is a number. It has no value before somebody says of which unit
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scanned<'a> {
    text: &'a str,
    /// Bytes from where on the exponent stands, with its `e`, or all of them
    until: usize,
    /// Whether it has neither a point nor an exponent
    pub whole: bool,
}

/// Why a text is not a quantity
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParseError {
    /// It does not start with a number
    NotANumber,
    /// The number has no finite value
    TooLarge,
    /// Behind the number stands something that is no unit
    NoSuchUnit(String),
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotANumber => f.write_str("expected a number"),
            Self::TooLarge => f.write_str("the number is too large"),
            Self::NoSuchUnit(symbol) => write!(f, "there is no unit {symbol:?}"),
        }
    }
}

impl std::error::Error for ParseError {}

/// Reads digits, a fraction and an exponent, as in `12`, `0.25`, `1_000` or `1e-3`. A sign is not part of it
///
/// A point needs a digit on both sides, so `1..5` starts with 1. An `e` without digits behind it is not taken. Without a digit at its
/// start it is no number
pub fn scan_number(text: &str) -> Option<Scanned<'_>> {
    let bytes = text.as_bytes();
    let digits = |from: usize| {
        let mut at = from;
        while bytes.get(at).is_some_and(|b| {
            b.is_ascii_digit()
                || (*b == b'_' && at > from && bytes.get(at + 1).is_some_and(u8::is_ascii_digit))
        }) {
            at += 1;
        }
        at
    };
    let mut until = digits(0);
    if until == 0 {
        return None;
    }
    let mut whole = true;
    if bytes.get(until) == Some(&b'.') && digits(until + 1) > until + 1 {
        until = digits(until + 1);
        whole = false;
    }
    let mut len = until;
    if matches!(bytes.get(until), Some(b'e' | b'E')) {
        let from = until + 1 + usize::from(matches!(bytes.get(until + 1), Some(b'+' | b'-')));
        if digits(from) > from {
            len = digits(from);
            whole = false;
        }
    }
    Some(Scanned {
        text: &text[..len],
        until,
        whole,
    })
}

impl<'a> Scanned<'a> {
    /// The number as it is written
    pub fn text(&self) -> &'a str {
        self.text
    }

    /// The plain number, unless it is too large for one
    pub fn number(&self) -> Option<Quantity> {
        self.of(&Unit::PLAIN)
    }

    /// So many of a unit, unless that is too large for a number
    ///
    /// It is the `f64` nearest to exactly what the text says, in the stored system. So `3in` is `76.2mm`. A radian has no exact size, and
    /// is up to 4 steps of `f64` off, or more below 1e-300. The size of a psi or ksi has no end as a decimal, and a count of them with a
    /// fraction is up to one step off
    pub fn of(&self, unit: &Unit) -> Option<Quantity> {
        let value = unit.read(&self.decimal());
        value
            .is_finite()
            .then_some(Quantity::new(value, unit.dimension))
    }

    fn decimal(&self) -> Decimal<'a> {
        let (digits, exponent) = self.text.split_at(self.until);
        let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
        Decimal {
            whole,
            fraction,
            exponent: exponent.get(1..).unwrap_or("0"),
        }
    }
}

/// A power of ten that no `f64` comes near
const FAR: i64 = 1000;

/// The parts of a decimal number, which may still have `_` between their digits
pub(crate) struct Decimal<'a> {
    whole: &'a str,
    fraction: &'a str,
    exponent: &'a str,
}

impl Decimal<'_> {
    /// The `f64` nearest to this number times `times / 10^places`. It is infinite where that is too large
    ///
    /// The product is exact, with all of its digits, and only the reader of the standard library rounds
    pub(crate) fn nearest(&self, times: u32, places: u8) -> f64 {
        let written = self.whole.bytes().chain(self.fraction.bytes());
        // the last one first, with room for what the size and the exponent add
        let mut digits = Vec::with_capacity(self.whole.len() + self.fraction.len() + 32);
        let mut carried = 0_u64;
        for digit in written.rev().filter(u8::is_ascii_digit) {
            carried += u64::from(digit - b'0') * u64::from(times);
            digits.push(b'0' + (carried % 10) as u8);
            carried /= 10;
        }
        while carried > 0 {
            digits.push(b'0' + (carried % 10) as u8);
            carried /= 10;
        }
        while digits.last() == Some(&b'0') {
            digits.pop();
        }
        let Some(first) = digits.pop() else {
            return 0.0;
        };
        let fraction = self.fraction.bytes().filter(u8::is_ascii_digit).count();
        let power = self.power() - fraction as i64 - i64::from(places) + digits.len() as i64;
        // the point stands behind the first digit that counts. So a power of three places is out of reach either way, and one of a
        // long text never comes to the reader, which stops in an exponent once it is past 65536
        let power = power.clamp(-FAR, FAR);
        digits.extend([b'.', first]);
        digits.reverse();
        let mut text = String::from_utf8(digits).unwrap_or_default();
        text += &format!("e{power}");
        text.parse().unwrap_or(f64::NAN)
    }

    /// The exponent. One of more than 18 places is cut, as no text has so many digits before it that they make up for it
    fn power(&self) -> i64 {
        let most = 10_i64.pow(18);
        let parsed = if self.exponent.contains('_') {
            self.exponent.replace('_', "").parse()
        } else {
            self.exponent.parse()
        };
        let cut = if self.exponent.starts_with('-') {
            -most
        } else {
            most
        };
        parsed.unwrap_or(cut).clamp(-most, most)
    }
}

impl Quantity {
    /// Reads a number with a unit, as in `2.5mm`, `-30 deg` or `1.24g/cm3`. Without a unit it is a plain number
    pub fn parse(text: &str) -> Result<Self, ParseError> {
        let text = text.trim();
        let unsigned = text.strip_prefix('-');
        let body = unsigned.unwrap_or(text);
        let number = scan_number(body).ok_or(ParseError::NotANumber)?;
        let symbol = body[number.text().len()..].trim_start();
        let unit = if symbol.is_empty() {
            &Unit::PLAIN
        } else {
            Unit::find(symbol).ok_or_else(|| match number.number() {
                Some(_) => ParseError::NoSuchUnit(symbol.to_string()),
                None => ParseError::TooLarge,
            })?
        };
        let quantity = number.of(unit).ok_or(ParseError::TooLarge)?;
        Ok(if unsigned.is_some() {
            Self::new(-quantity.value, quantity.dimension)
        } else {
            quantity
        })
    }
}

impl FromStr for Quantity {
    type Err = ParseError;

    fn from_str(text: &str) -> Result<Self, ParseError> {
        Self::parse(text)
    }
}
