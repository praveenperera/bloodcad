//! The files of an export by their contents, to find out later whether they are still the same

use std::borrow::Cow;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::disk::{There, hash, no_file, shown, there};
use super::file::{File, is_plain_path};
use super::held::{self, Held};
use super::save::{RECORD, Record, STAGING, mixed};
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

    pub(crate) fn path(&self) -> &str {
        &self.path
    }

    /// Its path, if that is one that no export writes
    pub(crate) fn stray(&self) -> Option<Cow<'_, str>> {
        (!is_plain_path(&self.path)).then(|| cut(&self.path))
    }
}

/// What became of a file that an export wrote
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    /// It is as it was written
    Written,
    /// It is gone, or another export wrote it
    Older,
    /// Somebody changed it or put another one there
    Changed,
}

/// A folder that no export writes into while somebody reads there
pub(crate) struct Reading<'a> {
    folder: &'a Path,
    record: Record,
    _held: Held,
}

impl<'a> Reading<'a> {
    /// Never makes the folder, and gives nothing if it is not there. Refused when files of two
    /// designs can be in it
    pub(crate) fn of(folder: &'a Path) -> Result<Option<Self>> {
        let opened = match held::open(folder) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            opened => opened.map_err(|e| no_file(folder, "could not read it", &e))?,
        };
        let Some(held) = Held::with_others(opened) else {
            let reason = "an export is writing into this folder now";
            let fault = Fault::new(FaultCode::Busy, shown(folder), reason);
            return Err(fault.hint("read it when that is done"));
        };
        let record = Record::read(folder)?;
        if record.is_mixed() {
            return Err(mixed(folder));
        }
        Ok(Some(Self {
            folder,
            record,
            _held: held,
        }))
    }

    /// What became of a file
    pub(crate) fn state(&self, file: &Listed) -> Result<State> {
        Ok(match there(&self.folder.join(&file.path))? {
            There::File(now) if now == file.sha256 => State::Written,
            There::File(now) if self.record.has(&file.path, &now) => State::Older,
            There::Nothing => State::Older,
            There::File(_) | There::Other => State::Changed,
        })
    }

    /// What became of a file that only the list of the folder tells about, or nothing if there is
    /// none. Without a list it counts as written
    pub(crate) fn state_of(&self, path: &str) -> Result<Option<State>> {
        Ok(match there(&self.folder.join(path))? {
            There::Nothing => None,
            There::File(now) if self.record.is_empty() || self.record.has(path, &now) => {
                Some(State::Written)
            }
            There::File(_) | There::Other => Some(State::Changed),
        })
    }

    /// The files that exports wrote and that nobody took away since, as the list of the folder has them
    pub(crate) fn paths(&self) -> impl Iterator<Item = &str> {
        self.record.paths()
    }

    /// Whether the folder has that list. A copy of a folder can lack it
    pub(crate) fn has_list(&self) -> bool {
        !self.record.is_empty()
    }

    /// Whether no file is there but those that exports keep for themselves
    pub(crate) fn is_empty(&self) -> Result<bool> {
        let own = [RECORD, STAGING].map(|name| self.folder.join(name));
        let mut folders = vec![self.folder.to_path_buf()];
        while let Some(folder) = folders.pop() {
            let unread = |e| no_file(&folder, "could not read it", &e);
            for e in fs::read_dir(&folder).map_err(unread)? {
                let e = e.map_err(unread)?;
                let path: PathBuf = e.path();
                if own.contains(&path) {
                    continue;
                }
                if !e.file_type().map_err(unread)?.is_dir() {
                    return Ok(false);
                }
                folders.push(path);
            }
        }
        Ok(true)
    }
}
