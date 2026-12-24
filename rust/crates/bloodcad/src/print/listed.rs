//! The files of an export by their contents, to find out later whether they are still the same

use std::fs::{self, TryLockError};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::disk::{hash, no_file, shown};
use super::file::{File, is_plain_path};
use super::save::current;
use crate::fault::{Fault, FaultCode, Result};
use crate::text::cut;

/// A file that an export wrote, by its path inside of the folder
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Listed {
    path: String,
    sha256: String,
}

impl Listed {
    pub(crate) fn of(file: &File) -> Self {
        Self {
            path: file.path().into(),
            sha256: hash(file.bytes()),
        }
    }

    /// Where the file is. Refused unless it has the contents that the export gave it
    pub(crate) fn find_in(&self, folder: &Path) -> Result<PathBuf> {
        let path = folder.join(&self.path);
        if !is_plain_path(&self.path) {
            let reason = format!(
                "the report names \"{}\", which no export writes",
                cut(&self.path)
            );
            return Err(Fault::new(FaultCode::BadFile, shown(folder), reason));
        }
        let reason = match current(folder, &self.path)? {
            Some(now) if now == self.sha256 => return Ok(path),
            Some(_) => "it changed since the export wrote it",
            None => "the export wrote it, and it is gone",
        };
        Err(Fault::new(FaultCode::Stale, shown(&path), reason))
    }
}

/// A folder that no export writes into while somebody reads there
pub(crate) struct Reading {
    _held: fs::File,
}

impl Reading {
    /// Never makes the folder
    pub(crate) fn of(folder: &Path) -> Result<Self> {
        let held = fs::File::open(folder).map_err(|e| no_file(folder, "could not read it", &e))?;
        // a disk without locks gives another error, and cannot tell
        if let Err(TryLockError::WouldBlock) = held.try_lock_shared() {
            let reason = "an export is writing into this folder now. Read it when that is done";
            return Err(Fault::new(FaultCode::Busy, shown(folder), reason));
        }
        Ok(Self { _held: held })
    }
}
