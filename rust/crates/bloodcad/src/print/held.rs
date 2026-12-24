//! Locks on folders

use std::fs::{File, TryLockError};

/// A folder that this program has a lock on, until this is dropped
///
/// The lock is on the folder itself, so it goes away with a program that is killed. To close the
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
