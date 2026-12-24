//! Dictionaries of a CFF table, and the numbers in them

use super::super::FontError;
use super::super::data::Data;
use super::MOST_VALUES;

/// What a dictionary says something about
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Key {
    One(u8),
    /// The byte after a 12
    Two(u8),
}

impl Key {
    pub(super) const GLYPHS: Self = Self::One(17);
    pub(super) const PRIVATE: Self = Self::One(18);
    pub(super) const ROUTINES: Self = Self::One(19);
    pub(super) const PROGRAM_KIND: Self = Self::Two(6);
    pub(super) const MATRIX: Self = Self::Two(7);
    pub(super) const SEVERAL_PARTS: Self = Self::Two(30);
    pub(super) const PARTS: Self = Self::Two(36);
    pub(super) const CHOICE: Self = Self::Two(37);
}

/// The values that belong to one key, or nothing when the key is not there
pub(super) fn values(t: Data, wanted: Key) -> Result<Option<Vec<f64>>, FontError> {
    let mut values = Vec::new();
    let mut at = 0;
    while at < t.len() {
        let b = t.u8(at)?;
        at += 1;
        match b {
            0..=21 => {
                let key = if b == 12 {
                    at += 1;
                    Key::Two(t.u8(at - 1)? as u8)
                } else {
                    Key::One(b as u8)
                };
                if key == wanted {
                    return Ok(Some(values));
                }
                values.clear();
            }
            28 => {
                values.push(t.i16(at)?.into());
                at += 2;
            }
            29 => {
                values.push(t.i32(at)?.into());
                at += 4;
            }
            30 => values.push(decimal(t, &mut at)?),
            32..=254 => values.push(small(t, &mut at, b)?),
            _ => return Err(FontError::Broken),
        }
        if values.len() > MOST_VALUES {
            return Err(FontError::Broken);
        }
    }
    Ok(None)
}

/// The only value of a key that has to be there
pub(super) fn one(values: Option<Vec<f64>>) -> Result<f64, FontError> {
    match values.as_deref() {
        Some(&[x]) => Ok(x),
        _ => Err(FontError::Broken),
    }
}

/// Both values of a key that has to be there
pub(super) fn two(values: Option<Vec<f64>>) -> Result<(f64, f64), FontError> {
    match values.as_deref() {
        Some(&[x, y]) => Ok((x, y)),
        _ => Err(FontError::Broken),
    }
}

/// A number of one or two bytes that begins with `b`, which is at least 32
pub(super) fn small(t: Data, at: &mut u64, b: u64) -> Result<f64, FontError> {
    if b < 247 {
        return Ok(b as f64 - 139.0);
    }
    let low = t.u8(*at)?;
    *at += 1;
    Ok(if b < 251 {
        ((b - 247) * 256 + low + 108) as f64
    } else {
        -(((b - 251) * 256 + low + 108) as f64)
    })
}

/// A number written in decimal, half a byte per digit
fn decimal(t: Data, at: &mut u64) -> Result<f64, FontError> {
    let mut digits = String::new();
    loop {
        let b = t.u8(*at)?;
        *at += 1;
        for n in [b / 16, b % 16] {
            match n {
                0..=9 => digits.push(char::from(b'0' + n as u8)),
                10 => digits.push('.'),
                11 => digits.push('e'),
                12 => digits.push_str("e-"),
                14 => digits.push('-'),
                15 => {
                    let x = digits.parse().ok().filter(|x: &f64| x.is_finite());
                    return x.ok_or(FontError::Broken);
                }
                _ => return Err(FontError::Broken),
            }
        }
        if digits.len() > 64 {
            return Err(FontError::Broken);
        }
    }
}
