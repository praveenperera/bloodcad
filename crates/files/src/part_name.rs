//! Names of parts in text files

use std::fmt;
use std::str::FromStr;

use thiserror::Error;

/// Most bytes of a name
const MOST_BYTES: usize = 60;

/// The name of a part in a text file: up to 60 bytes in one line
///
/// Names go into text files line by line, so a line break would start a line of its own
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PartName(String);

/// Why a text is no name for a part
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum NameError {
    /// Nothing but blanks, or more than 60 bytes
    #[error("a name has 1 to 60 bytes")]
    BadLength,
    /// A line break or another control character, or a backslash at the end, which joins two lines
    /// of an OBJ file
    #[error("a name has no control characters and does not end in a backslash")]
    BadCharacter,
}

impl FromStr for PartName {
    type Err = NameError;

    /// Leaves out blanks around the name
    fn from_str(name: &str) -> Result<Self, NameError> {
        let text = name.trim();
        if text.is_empty() || text.len() > MOST_BYTES {
            return Err(NameError::BadLength);
        }
        if text.bytes().any(|b| b.is_ascii_control()) || text.ends_with('\\') {
            return Err(NameError::BadCharacter);
        }
        Ok(Self(text.into()))
    }
}

impl Default for PartName {
    /// `part`, for parts that have no other name
    fn default() -> Self {
        Self("part".into())
    }
}

impl fmt::Display for PartName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn part_names_hold_one_line_of_text() {
        let read = |text: &str| text.parse::<PartName>().map(|n| n.to_string());
        assert_eq!(read("  left bracket "), Ok("left bracket".into()));
        assert_eq!(read(" "), Err(NameError::BadLength));
        assert_eq!(read(&"x".repeat(61)), Err(NameError::BadLength));
        assert_eq!(read("a\nvertex 0 0 0"), Err(NameError::BadCharacter));
        // an OBJ file would go on with the name in the next line
        assert_eq!(read("clip\\"), Err(NameError::BadCharacter));
        assert_eq!(read("a\\b"), Ok("a\\b".into()));
    }
}
