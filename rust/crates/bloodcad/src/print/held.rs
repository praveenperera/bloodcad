//! Locks on folders

use std::fs::{File, TryLockError};

/// Folders that this program has a lock on, until this is dropped
///
/// The locks are on the folders themselves, so they go away with a program that is killed. To close
/// the folders is not enough in one that lives on: a program that another thread starts has a copy
/// of every open file until its first own step, and the lock stays as long as one copy does. An
/// export right after this one would be refused then although nobody writes
#[derive(Debug, Default)]
pub(super) struct Held(Vec<File>);

impl Held {
    /// Keeps others out of the folder, or gives false when somebody else does that already
    pub(super) fn alone(&mut self, folder: File) -> bool {
        let taken = folder.try_lock();
        self.keep(folder, taken)
    }

    /// Keeps those out who want the folder alone, or gives false when somebody has it like that
    pub(super) fn with_others(&mut self, folder: File) -> bool {
        let taken = folder.try_lock_shared();
        self.keep(folder, taken)
    }

    /// A disk without locks gives another error than a lock of somebody else, and cannot tell
    fn keep(&mut self, folder: File, taken: Result<(), TryLockError>) -> bool {
        if matches!(taken, Err(TryLockError::WouldBlock)) {
            return false;
        }
        self.0.push(folder);
        true
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        for folder in self.0.drain(..).rev() {
            // a disk without locks has none to give back, and closing does the rest
            let _ = folder.unlock();
        }
    }
}
