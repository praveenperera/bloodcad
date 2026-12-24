//! Names of parts and bodies, which also name files

use std::fmt;

use crate::fault::{Fault, FaultCode, Result};

/// A name of a part or a body: lowercase letters, digits and single dashes, with a letter first
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Name(String);

/// The longest name, so that names of files stay readable
const MOST_LETTERS: usize = 60;

impl Name {
    /// Refuses a name that cannot be the name of a file on every system
    pub fn new(text: &str) -> Result<Self> {
        let is_plain = text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        let has_letter_first = text.bytes().next().is_some_and(|b| b.is_ascii_lowercase());
        if !is_plain
            || !has_letter_first
            || text.ends_with('-')
            || text.contains("--")
            || text.len() > MOST_LETTERS
        {
            let shown: String = text.chars().take(MOST_LETTERS).collect();
            let reason =
                "a name has lowercase letters, digits and single dashes, and starts with a letter";
            return Err(Fault::new(FaultCode::BadName, format!("{shown:?}"), reason)
                .hint("use a name such as \"left-door\""));
        }
        Ok(Self(text.into()))
    }

    /// The text of the name
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
