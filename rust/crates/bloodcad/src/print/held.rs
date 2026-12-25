//! Locks on folders

use std::fs::{File, TryLockError};
use std::io;
use std::path::Path;

/// Opens what the lock of a folder is on, which is the folder itself
#[cfg(not(windows))]
pub(super) fn open(folder: &Path) -> io::Result<File> {
    File::open(folder)
}

/// Opens what the lock of a folder is on. Windows locks no folders, and a file inside of it would
/// be one that no export wrote. So a file in the temporary folder of the account stands for it
#[cfg(windows)]
pub(super) fn open(folder: &Path) -> io::Result<File> {
    stand_in(folder, &std::env::temp_dir())
}

/// An empty file that stands for a folder. It is always the same one for the same folder, and stays:
/// to remove it would take it from somebody who has just opened it
#[cfg(any(windows, test))]
fn stand_in(folder: &Path, place: &Path) -> io::Result<File> {
    // a folder has many names, also by links and by small and large letters
    let whole = folder.canonicalize()?;
    if !whole.is_dir() {
        return Err(io::ErrorKind::NotADirectory.into());
    }
    let hash = super::disk::hash(whole.as_os_str().as_encoded_bytes());
    let name = format!("{}-{hash}.lock", env!("CARGO_PKG_NAME"));
    let mut options = File::options();
    options.read(true).write(true).create(true).truncate(false);
    options.open(place.join(name)).map_err(|e| {
        // callers read NotFound as a missing export folder, not a missing temporary folder
        if e.kind() == io::ErrorKind::NotFound {
            io::Error::other(e)
        } else {
            e
        }
    })
}

/// A folder that this program has a lock on, until this is dropped
///
/// The system takes the lock back from a program that is killed. To close the
/// folder is not enough in one that lives on: a program that another thread starts has a copy of
/// every open file until its first own step, and the lock stays as long as one copy does. An export
/// right after this one would be refused then although nobody writes
#[derive(Debug)]
pub(super) struct Held(File);

impl Held {
    /// Keeps others out of the folder, or gives nothing when somebody else does that already
    pub(super) fn alone(folder: File) -> Option<Self> {
        let taken = folder.try_lock();
        Self::unless_taken(folder, taken)
    }

    /// Keeps those out who want the folder alone, or gives nothing when somebody has it like that
    pub(super) fn with_others(folder: File) -> Option<Self> {
        let taken = folder.try_lock_shared();
        Self::unless_taken(folder, taken)
    }

    /// A disk without locks gives another error than a lock of somebody else, and cannot tell
    fn unless_taken(folder: File, taken: Result<(), TryLockError>) -> Option<Self> {
        let is_taken = matches!(taken, Err(TryLockError::WouldBlock));
        (!is_taken).then_some(Self(folder))
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        // a disk without locks has none to give back, and closing does the rest
        let _ = self.0.unlock();
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn one_file_stands_for_a_folder_by_all_of_its_names() {
        let base = tempfile::tempdir().unwrap();
        let [out, other, place] = ["out", "other", "place"].map(|name| base.path().join(name));
        for folder in [&out, &other, &place] {
            fs::create_dir(folder).unwrap();
        }
        let open = |folder: &Path| stand_in(folder, &place).unwrap();
        let again = other.join("..").join("out");

        let held = Held::alone(open(&out)).unwrap();
        assert!(Held::alone(open(&again)).is_none());
        assert!(Held::with_others(open(&again)).is_none());
        assert!(Held::alone(open(&other)).is_some());
        drop(held);

        let reading = Held::with_others(open(&out)).unwrap();
        assert!(Held::with_others(open(&again)).is_some());
        assert!(Held::alone(open(&again)).is_none());
        drop(reading);
        assert!(Held::alone(open(&again)).is_some());

        // nothing is left in the folders, and one file for each beside them
        assert_eq!(fs::read_dir(&out).unwrap().count(), 0);
        assert_eq!(fs::read_dir(&place).unwrap().count(), 2);
    }

    #[test]
    fn what_is_no_folder_has_no_file_that_stands_for_it() {
        let base = tempfile::tempdir().unwrap();
        let kind = |folder: &Path| stand_in(folder, base.path()).unwrap_err().kind();
        assert_eq!(kind(&base.path().join("gone")), io::ErrorKind::NotFound);
        let file = base.path().join("file");
        fs::write(&file, "").unwrap();
        assert_eq!(kind(&file), io::ErrorKind::NotADirectory);
        // without the place nobody can tell whether another export runs, so none goes on, and
        // the error must not be NotFound (which callers read as a missing export folder)
        let place = base.path().join("no place");
        let err = stand_in(base.path(), &place).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::Other);
    }
}
