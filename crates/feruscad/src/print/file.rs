//! Files in memory, before anything is written

use std::fmt;

use crate::fault::{Fault, FaultCode, Result};
use crate::text::cut;

/// The longest path inside of a folder, in bytes
const LONGEST_PATH: usize = 200;

/// A file to save, by its path inside the output folder
#[derive(Clone, PartialEq, Eq)]
pub struct File {
    path: String,
    bytes: Vec<u8>,
    role: Role,
    /// The hash of a file of somebody that this one may replace, since a copy of that stays
    replaces: Option<String>,
}

/// What the other files of an export need from one
#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    /// All are written, or none
    Needed,
    /// It has to be new for as long as any other one is
    Guard,
    /// Nothing
    Spare,
    /// It is a copy of somebody's work, which is no file of the export
    Kept,
}

impl fmt::Debug for File {
    /// The path and the size, without the bytes
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "File({}, {} bytes)", self.path, self.bytes.len())
    }
}

impl File {
    /// Checks a path such as `parts/basket.stl`: names divided by `/`, that start with a letter or
    /// digit
    pub fn new(path: impl Into<String>, bytes: Vec<u8>) -> Result<Self> {
        let path = path.into();
        if !is_plain_path(&path) {
            let subject = format!("file \"{}\"", cut(&path));
            let reason = "it is not a plain path inside the output folder";
            return Err(Fault::new(FaultCode::BadName, subject, reason));
        }
        Ok(Self {
            path,
            bytes,
            role: Role::Needed,
            replaces: None,
        })
    }

    /// The same file, which has to be new for as long as any other one is
    ///
    /// An export puts it into place before all others, and puts it back after them if one fails
    #[must_use]
    pub(crate) fn guarding(self) -> Self {
        Self {
            role: Role::Guard,
            ..self
        }
    }

    /// Whether it has to be new for as long as any other one is
    pub(super) fn guards(&self) -> bool {
        matches!(self.role, Role::Guard | Role::Kept)
    }

    /// The same file as a copy of somebody's work. It goes into place before all others, and no later
    /// export takes it for its own
    #[must_use]
    pub(crate) fn kept(self) -> Self {
        Self {
            role: Role::Kept,
            ..self
        }
    }

    /// Whether it is a copy of somebody's work
    pub(super) fn is_kept(&self) -> bool {
        self.role == Role::Kept
    }

    /// The same file, which may replace one with this hash though somebody changed that one
    #[must_use]
    pub(crate) fn replacing(self, sha256: String) -> Self {
        Self {
            replaces: Some(sha256),
            ..self
        }
    }

    /// Whether it may replace one with this hash that no export wrote
    pub(super) fn may_replace(&self, sha256: &str) -> bool {
        self.replaces.as_deref() == Some(sha256)
    }

    /// The same file as one that nothing needs, such as a picture. Where it cannot be written, the
    /// others still are
    #[must_use]
    pub fn spare(self) -> Self {
        Self {
            role: Role::Spare,
            ..self
        }
    }

    /// Whether the others are written without it
    pub fn is_spare(&self) -> bool {
        self.role == Role::Spare
    }

    /// The path inside the output folder
    pub fn path(&self) -> &str {
        &self.path
    }

    /// The contents
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}

/// Whether a path stays inside of its folder on every system
pub(super) fn is_plain_path(path: &str) -> bool {
    let is_plain_name = |name: &str| {
        name.starts_with(|c: char| c.is_ascii_alphanumeric())
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
    };
    path.len() <= LONGEST_PATH && path.split('/').all(is_plain_name)
}
