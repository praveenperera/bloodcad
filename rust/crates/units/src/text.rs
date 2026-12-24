//! Numbers and quantities from text

use std::fmt;
use std::str::FromStr;

use crate::{Quantity, Unit};

/// The start of a text that is a number
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scanned {
    /// Its value, always finite
    pub value: f64,
    /// Bytes that it takes
    pub len: usize,
    /// Whether it has neither a point nor an exponent
    pub whole: bool,
}

/// Why a text does not start with a number
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumberError {
    /// There is no digit where the number should start
    NoDigit,
    /// So large that it has no finite value. It takes this many bytes
    TooLarge(usize),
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
            Self::NotANumber => f.write_str("expected a number with a unit, as in 2.5mm"),
            Self::TooLarge => f.write_str("the number is too large"),
            Self::NoSuchUnit(symbol) => write!(f, "there is no unit {symbol:?}"),
        }
    }
}

impl std::error::Error for ParseError {}

/// Reads digits, a fraction and an exponent, as in `12`, `0.25`, `1_000` or `1e-3`. A sign is not part of it
///
/// A point needs a digit on both sides, so `1..5` starts with 1. An `e` without digits behind it is not taken
pub fn scan_number(text: &str) -> Result<Scanned, NumberError> {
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
    let mut len = digits(0);
    if len == 0 {
        return Err(NumberError::NoDigit);
    }
    let mut whole = true;
    if bytes.get(len) == Some(&b'.') && digits(len + 1) > len + 1 {
        len = digits(len + 1);
        whole = false;
    }
    if matches!(bytes.get(len), Some(b'e' | b'E')) {
        let from = len + 1 + usize::from(matches!(bytes.get(len + 1), Some(b'+' | b'-')));
        if digits(from) > from {
            len = digits(from);
            whole = false;
        }
    }
    let value = text[..len]
        .replace('_', "")
        .parse::<f64>()
        .map_err(|_| NumberError::NoDigit)?;
    if value.is_finite() {
        Ok(Scanned { value, len, whole })
    } else {
        Err(NumberError::TooLarge(len))
    }
}

impl Quantity {
    /// Reads a number with a unit, as in `2.5mm`, `-30 deg` or `1.24g/cm3`. Without a unit it is a plain number
    pub fn parse(text: &str) -> Result<Self, ParseError> {
        let text = text.trim();
        let unsigned = text.strip_prefix('-');
        let body = unsigned.unwrap_or(text);
        let number = scan_number(body).map_err(|error| match error {
            NumberError::NoDigit => ParseError::NotANumber,
            NumberError::TooLarge(_) => ParseError::TooLarge,
        })?;
        let value = if unsigned.is_some() {
            -number.value
        } else {
            number.value
        };
        let symbol = body[number.len..].trim_start();
        if symbol.is_empty() {
            return Ok(Self::number(value));
        }
        let unit = Unit::find(symbol).ok_or_else(|| ParseError::NoSuchUnit(symbol.to_string()))?;
        let quantity = Self::of(value, unit);
        if quantity.value.is_finite() {
            Ok(quantity)
        } else {
            Err(ParseError::TooLarge)
        }
    }
}

impl FromStr for Quantity {
    type Err = ParseError;

    fn from_str(text: &str) -> Result<Self, ParseError> {
        Self::parse(text)
    }
}
