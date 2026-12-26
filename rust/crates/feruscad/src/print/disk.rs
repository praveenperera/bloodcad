//! Reading and changing files, with the reason in words when the system refuses

use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use sha2::{Digest as _, Sha256};

use crate::fault::{Fault, FaultCode, Result};

/// The steps that change a folder
///
/// They stand on their own so that a test can stop an export before any one of them, or let a
/// second export in between
pub(crate) trait Disk {
    /// Makes a folder and those around it, unless they are there
    fn make_dirs(&self, path: &Path) -> io::Result<()>;
    /// Writes a new file
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()>;
    /// Copies a file to a new one
    fn copy(&self, from: &Path, to: &Path) -> io::Result<()>;
    /// Moves a file, over an older one if there is one
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
    /// Removes a file
    fn remove(&self, path: &Path) -> io::Result<()>;
    /// Removes a file or a folder with all that is in it, if it is there
    fn remove_all(&self, path: &Path) -> io::Result<()>;
}

/// The disk of the computer
pub(crate) struct Host;

impl Disk for Host {
    fn make_dirs(&self, path: &Path) -> io::Result<()> {
        fs::create_dir_all(path)
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        fs::write(path, bytes)
    }

    fn copy(&self, from: &Path, to: &Path) -> io::Result<()> {
        fs::copy(from, to).map(drop)
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        fs::rename(from, to)
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        fs::remove_file(path)
    }

    fn remove_all(&self, path: &Path) -> io::Result<()> {
        match fs::symlink_metadata(path) {
            Ok(found) if found.is_dir() => fs::remove_dir_all(path),
            Ok(_) => fs::remove_file(path),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        }
    }
}

/// A step that the system refused, with the path that it was about
#[derive(Debug)]
pub(super) struct Stopped {
    pub(super) path: PathBuf,
    pub(super) error: io::Error,
}

/// Remembers the path of a step
pub(super) trait AtPath<T> {
    fn at(self, path: &Path) -> std::result::Result<T, Stopped>;
}

impl<T> AtPath<T> for io::Result<T> {
    fn at(self, path: &Path) -> std::result::Result<T, Stopped> {
        self.map_err(|error| Stopped {
            path: path.into(),
            error,
        })
    }
}

/// A fault about a file or folder that the system refused
pub(super) fn no_file(path: &Path, what: &str, e: &io::Error) -> Fault {
    let reason = format!("{what}: {}", why(e));
    Fault::new(FaultCode::File, shown(path), reason)
}

pub(super) fn shown(path: &Path) -> String {
    path.display().to_string()
}

/// The reason of the system in words
pub(super) fn why(e: &io::Error) -> String {
    match (e.kind(), e.raw_os_error()) {
        (ErrorKind::NotFound, _) => "it does not exist".into(),
        (ErrorKind::PermissionDenied, _) => "permission denied".into(),
        (ErrorKind::NotADirectory, _) => "a part of its path is not a folder".into(),
        (ErrorKind::IsADirectory, _) => "it is a folder".into(),
        (_, Some(code)) => format!("system error {code}"),
        (_, None) => "the system refused".into(),
    }
}

/// Reads a file, and refuses a large one before that
pub(crate) fn read_limited(path: &Path, most: usize) -> Result<Vec<u8>> {
    let refused = |code, reason: String| Err(Fault::new(code, shown(path), reason));
    let unread = |e| no_file(path, "could not read it", &e);
    let found = fs::metadata(path).map_err(unread)?;
    if !found.is_file() {
        return refused(FaultCode::File, "it is not a file".into());
    }
    if found.len() > most as u64 {
        let size = found.len();
        let reason = format!("it has {size} bytes, and at most {most} are accepted");
        return refused(FaultCode::TooLarge, reason);
    }
    fs::read(path).map_err(unread)
}

/// The SHA-256 hash of a content in hexadecimal digits, as other tools show it
pub(crate) fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// What is at a path that a file may have
pub(super) enum There {
    Nothing,
    /// A file, by the hash of its contents
    File(String),
    /// A folder or a link
    Other,
}

pub(super) fn there(path: &Path) -> Result<There> {
    let unread = |e| no_file(path, "could not read it", &e);
    match fs::symlink_metadata(path) {
        Ok(found) if found.is_file() => {}
        Ok(_) => return Ok(There::Other),
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(There::Nothing),
        Err(e) => return Err(unread(e)),
    }
    let bytes = fs::read(path).map_err(unread)?;
    Ok(There::File(hash(&bytes)))
}
