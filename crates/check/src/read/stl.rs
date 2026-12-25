//! STL files, in binary and in text form

use crate::mesh::FARTHEST;
use crate::point::Point;

/// Why an STL file does not hold a mesh
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum StlError {
    /// Another number of bytes than the count of triangles asks for, and no text form either
    #[error("is not an STL file, or it is cut short")]
    WrongLength,
    /// No triangles
    #[error("is an STL file without triangles")]
    Empty,
    /// A coordinate that is not a number, is infinite, or is larger than a binary file can hold
    #[error("has a coordinate that is not a number")]
    NotFinite,
    /// A word where the text form has a number
    #[error("has `{0}` where a number should be")]
    NoNumber(String),
    /// More triangles than the limit
    #[error("has more than {0} triangles, the most that is read")]
    TooMany(usize),
}

/// The length of what comes before the first triangle
const HEAD: usize = 84;
/// The length of a triangle: a normal, three corners and two bytes that mean nothing
const RECORD: usize = 50;

pub(super) fn read(data: &[u8], most: usize) -> Result<Vec<[Point; 3]>, StlError> {
    match binary(data, most) {
        Err(StlError::WrongLength) => text(data, most),
        other => other,
    }
}

pub(super) fn binary(data: &[u8], most: usize) -> Result<Vec<[Point; 3]>, StlError> {
    let Some((head, records)) = data.split_at_checked(HEAD) else {
        return Err(StlError::WrongLength);
    };
    let count = u32::from_le_bytes([head[80], head[81], head[82], head[83]]) as usize;
    if count.checked_mul(RECORD) != Some(records.len()) {
        return Err(StlError::WrongLength);
    }
    if count == 0 {
        return Err(StlError::Empty);
    }
    if count > most {
        return Err(StlError::TooMany(most));
    }
    let mut out = Vec::with_capacity(count);
    for record in records.as_chunks::<RECORD>().0 {
        let number = |k: usize| {
            let at = 12 + 4 * k;
            f64::from(f32::from_le_bytes([
                record[at],
                record[at + 1],
                record[at + 2],
                record[at + 3],
            ]))
        };
        let corners: [Point; 3] = std::array::from_fn(|c| {
            Point::new(number(3 * c), number(3 * c + 1), number(3 * c + 2))
        });
        if !corners
            .iter()
            .all(|p| p.x.is_finite() && p.y.is_finite() && p.z.is_finite())
        {
            return Err(StlError::NotFinite);
        }
        out.push(corners);
    }
    Ok(out)
}

/// The text form. Only the corners count, as the normals follow from them
fn text(data: &[u8], most: usize) -> Result<Vec<[Point; 3]>, StlError> {
    if !data.trim_ascii_start().starts_with(b"solid") {
        return Err(StlError::WrongLength);
    }
    let text = str::from_utf8(data).map_err(|_| StlError::WrongLength)?;
    let mut words = text.split_whitespace();
    let mut out: Vec<[Point; 3]> = Vec::new();
    let mut face = [Point::ORIGIN; 3];
    let (mut corners, mut is_closed) = (0, false);
    while let Some(word) = words.next() {
        match word {
            "vertex" => {
                let mut number = || {
                    let word = words.next().ok_or(StlError::WrongLength)?;
                    let x: f64 = word
                        .parse()
                        .map_err(|_| StlError::NoNumber(shortened(word)))?;
                    if x.abs() <= FARTHEST {
                        Ok(x)
                    } else {
                        Err(StlError::NotFinite)
                    }
                };
                face[corners] = Point::new(number()?, number()?, number()?);
                corners += 1;
                if corners == 3 {
                    if out.len() == most {
                        return Err(StlError::TooMany(most));
                    }
                    out.push(face);
                    corners = 0;
                }
            }
            "endsolid" => is_closed = true,
            _ => {}
        }
    }
    if !is_closed || corners != 0 || out.is_empty() {
        Err(StlError::WrongLength)
    } else {
        Ok(out)
    }
}

/// A word of the file for a message, which may be of any length
pub(super) fn shortened(word: &str) -> String {
    match word.char_indices().nth(40) {
        Some((end, _)) => format!("{}...", &word[..end]),
        None => word.to_owned(),
    }
}

#[cfg(kani)]
mod proofs;
