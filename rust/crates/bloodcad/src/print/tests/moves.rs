//! A disk that refuses moves, or is gone after some of them

use std::cell::Cell;
use std::io::{self, ErrorKind};
use std::path::Path;

use super::super::disk::{Disk, Host};

/// Refuses some of the moves, or all from one on as if the program was killed there
pub(super) struct Moves<'a> {
    refuse: &'a [usize],
    kill: Option<usize>,
    done: Cell<usize>,
}

impl<'a> Moves<'a> {
    /// Refuses the moves of these numbers
    pub(super) fn without(refuse: &'a [usize]) -> Self {
        Self {
            refuse,
            kill: None,
            done: Cell::new(0),
        }
    }

    /// Is gone after so many moves
    pub(super) fn until(count: usize) -> Self {
        Self {
            refuse: &[],
            kill: Some(count),
            done: Cell::new(0),
        }
    }

    fn is_dead(&self) -> io::Result<()> {
        if self.kill.is_some_and(|at| self.done.get() >= at) {
            return Err(ErrorKind::PermissionDenied.into());
        }
        Ok(())
    }
}

impl Disk for Moves<'_> {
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
        let at = self.done.replace(self.done.get() + 1);
        if self.refuse.contains(&at) {
            return Err(ErrorKind::PermissionDenied.into());
        }
        Host.rename(from, to)
    }
    fn remove(&self, path: &Path) -> io::Result<()> {
        self.is_dead().and_then(|()| Host.remove(path))
    }
    fn remove_all(&self, path: &Path) -> io::Result<()> {
        self.is_dead().and_then(|()| Host.remove_all(path))
    }
}
