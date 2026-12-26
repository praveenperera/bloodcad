//! Reading and replacing the files of a caller

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read as _, Write as _};
use std::path::{Component, Path, PathBuf};
use std::process;

use crate::crash::will_write;

/// The most that is read of one file, which is more than any model or font has
const MOST_BYTES: u64 = 64 << 20;

/// Reads a file whole, unless it is larger than anything that belongs here
pub fn read(path: &Path) -> io::Result<Vec<u8>> {
    let file = File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("it is no file"));
    }
    let mut bytes = Vec::new();
    file.take(MOST_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MOST_BYTES {
        return Err(io::Error::other("it is larger than 64 MB"));
    }
    Ok(bytes)
}

/// Puts a text or other bytes in the place of a file, so that at every moment the old one or the new one is there whole
pub fn replace(path: &Path, contents: &[u8]) -> io::Result<()> {
    // a link stays a link, and what it leads to is replaced
    let target = fs::canonicalize(path)?;
    // a rename asks only for the folder, so a file that is closed to writing has to be asked itself
    OpenOptions::new().write(true).open(&target)?;
    let beside = Beside::new(&target)?;
    beside.fill(contents, &target)?;
    will_write(path, contents);
    beside.take_place_of(&target)
}

/// Resolves the existing part of a path before an export creates its files
pub fn destination(path: &Path) -> io::Result<PathBuf> {
    let path = std::path::absolute(path)?;
    let mut resolved = PathBuf::new();
    for component in path.components() {
        match component {
            Component::ParentDir => {
                resolved.pop();
                continue;
            }
            Component::Normal(_) => resolved.push(component),
            _ => {
                resolved.push(component);
                continue;
            }
        }
        match resolved.canonicalize() {
            Ok(target) => resolved = target,
            Err(e) if e.kind() == io::ErrorKind::NotFound && !resolved.is_symlink() => {}
            Err(e) => return Err(e),
        }
    }
    Ok(resolved)
}

/// Writes a file, in the place of one that is there or as a new one
pub fn put(path: &Path, contents: &[u8]) -> io::Result<()> {
    if path.try_exists()? {
        return replace(path, contents);
    }
    let beside = Beside::new(path)?;
    beside.write(contents)?;
    will_write(path, contents);
    beside.take_place_of(path)
}

/// Writes a file, unless something of this name is there. What stops halfway leaves nothing behind
pub fn create(path: &Path, text: &str) -> io::Result<()> {
    will_write(path, text.as_bytes());
    let mut file = File::create_new(path)?;
    file.write_all(text.as_bytes()).inspect_err(|_| {
        let _ = fs::remove_file(path);
    })
}

/// A file beside the one it is going to replace. It goes away unless it takes that place
struct Beside {
    path: PathBuf,
    file: File,
}

impl Beside {
    fn new(target: &Path) -> io::Result<Self> {
        let mut name = target.file_name().unwrap_or_default().to_os_string();
        name.push(format!(".{}.tmp", process::id()));
        let path = target.with_file_name(name);
        let file = File::create_new(&path)?;
        Ok(Self { path, file })
    }

    fn fill(&self, contents: &[u8], target: &Path) -> io::Result<()> {
        self.file
            .set_permissions(fs::metadata(target)?.permissions())?;
        self.write(contents)
    }

    fn write(&self, contents: &[u8]) -> io::Result<()> {
        (&self.file).write_all(contents)?;
        self.file.sync_all()
    }

    fn take_place_of(self, target: &Path) -> io::Result<()> {
        fs::rename(&self.path, target)
    }
}

impl Drop for Beside {
    fn drop(&mut self) {
        // after the rename there is nothing of this name
        let _ = fs::remove_file(&self.path);
    }
}
