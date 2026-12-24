//! Files for slicers

use std::path::{Path, PathBuf};

use crate::fault::{Fault, Result};
use crate::verify::Verified;

/// The files of a design that was written
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Export {
    /// All files, in the order they were written
    pub files: Vec<PathBuf>,
}

impl Verified {
    /// Writes a 3MF file for each plate, an STL file for each part, and the report with the digest
    /// into a folder
    pub fn export(&self, _folder: &Path) -> Result<Export> {
        Err(Fault::not_ported("export"))
    }
}
