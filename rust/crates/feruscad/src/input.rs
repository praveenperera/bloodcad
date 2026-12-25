//! What a design was made with, for its digest and its report

use std::fmt;

use feruscad_units::Quantity;
use sha2::{Digest as _, Sha256};

use crate::digest::{Digested, Digester};

/// A size or a file that a design was made with, which its digest covers and its report shows
///
/// ```
/// use feruscad::{Input, InputValue, mm};
///
/// let width = Input::new("width", InputValue::Quantity(mm(80.0).into()));
/// assert_eq!(width.value().to_string(), "80mm");
/// assert!(!width.is_default());
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct Input {
    name: String,
    value: InputValue,
    is_default: bool,
}

/// What somebody chose for an input. Its text is what they could have typed
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum InputValue {
    /// A size, or a number with a fraction
    Quantity(Quantity),
    /// How many of something
    Count(i64),
    /// On or off
    Switch(bool),
    /// The name of one of several
    Choice(String),
    /// Letters, such as those on a sign
    Text(String),
    /// A file, such as a font or a drawing
    File(InputFile),
}

/// A file that a design was made with, by its path and what it held then
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputFile {
    path: String,
    sha256: String,
    bytes: u64,
}

impl Input {
    /// A value that somebody chose
    pub fn new(name: impl Into<String>, value: InputValue) -> Self {
        Self {
            name: name.into(),
            value,
            is_default: false,
        }
    }

    /// The same for the value that an input has when nobody chooses one. The digest does not depend on
    /// it
    #[must_use]
    pub fn as_default(self) -> Self {
        Self {
            is_default: true,
            ..self
        }
    }

    /// Its name in the model
    pub fn name(&self) -> &str {
        &self.name
    }

    /// What it was
    pub fn value(&self) -> &InputValue {
        &self.value
    }

    /// Whether it is what the input has when nobody chooses
    pub fn is_default(&self) -> bool {
        self.is_default
    }
}

impl InputFile {
    /// Keeps the hash of the bytes, and not the bytes. `path` is as somebody wrote it
    pub fn new(path: impl Into<String>, bytes: &[u8]) -> Self {
        Self {
            path: path.into(),
            sha256: format!("{:x}", Sha256::digest(bytes)),
            bytes: bytes.len() as u64,
        }
    }

    /// The path as somebody wrote it
    pub fn path(&self) -> &str {
        &self.path
    }

    /// The SHA-256 of what it held, in hexadecimal
    pub fn sha256(&self) -> &str {
        &self.sha256
    }

    /// How many bytes it held
    pub fn bytes(&self) -> u64 {
        self.bytes
    }
}

impl InputValue {
    /// Which kind it is, for a program that reads the report
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            Self::Quantity(_) => "quantity",
            Self::Count(_) => "count",
            Self::Switch(_) => "switch",
            Self::Choice(_) => "choice",
            Self::Text(_) => "text",
            Self::File(_) => "file",
        }
    }
}

impl fmt::Display for InputValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Quantity(value) => value.fmt(f),
            Self::Count(count) => count.fmt(f),
            Self::Switch(is_on) => is_on.fmt(f),
            Self::Choice(text) | Self::Text(text) => f.write_str(text),
            Self::File(file) => f.write_str(&file.path),
        }
    }
}

impl Digested for Input {
    fn digest_into(&self, d: &mut Digester) {
        let Self {
            name,
            value,
            is_default: _,
        } = self;
        // the same path can hold something else later
        let text = match value {
            InputValue::File(InputFile { path, sha256, .. }) => format!("{path} sha256:{sha256}"),
            other => other.to_string(),
        };
        d.all(&[name, &text]);
    }
}
