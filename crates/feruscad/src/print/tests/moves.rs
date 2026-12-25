//! A disk that is gone after some of its moves

use std::cell::Cell;
use std::io::{self, ErrorKind};
use std::path::Path;

use super::super::disk::{Disk, Host};

/// Refuses all moves from one on, as if the program was killed there
pub(super) struct Moves {
    most: usize,
    done: Cell<usize>,
}

impl Moves {
    /// Is gone after so many moves
    pub(super) fn until(most: usize) -> Self {
        Self {
            most,
            done: Cell::new(0),
        }
    }

    fn is_dead(&self) -> io::Result<()> {
        if self.done.get() >= self.most {
            return Err(ErrorKind::PermissionDenied.into());
        }
        Ok(())
    }
}

impl Disk for Moves {
    fn make_dirs(&self, path: &Path) -> io::Result<()> {
        self.is_dead().and_then(|()| Host.make_dirs(path))
    }
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.is_dead().and_then(|()| Host.write(path, bytes))
    }
    fn copy(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.is_dead().and_then(|()| Host.copy(from, to))
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.is_dead()?;
        self.done.set(self.done.get() + 1);
        Host.rename(from, to)
    }
    fn remove(&self, path: &Path) -> io::Result<()> {
        self.is_dead().and_then(|()| Host.remove(path))
    }
    fn remove_all(&self, path: &Path) -> io::Result<()> {
        self.is_dead().and_then(|()| Host.remove_all(path))
    }
}
