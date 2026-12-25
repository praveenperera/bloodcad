//! A copy of the code to plant faults in, so that the code itself is never touched

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use color_eyre::eyre::{Context, Result, bail};

use crate::tools::target;

/// The workspace once more, in a folder of its own
pub struct Copy(PathBuf);

/// Writes a file only when it differs, as builds go by the time of the last change
fn put(from: &Path, to: &Path) -> Result<()> {
    let bytes = fs::read(from).wrap_err_with(|| format!("could not read {}", from.display()))?;
    if fs::read(to).ok().as_ref() != Some(&bytes) {
        fs::create_dir_all(to.parent().unwrap_or(to))?;
        fs::write(to, bytes)?;
    }
    Ok(())
}

/// Whether a folder only holds what a tool built
fn is_built(name: &OsStr) -> bool {
    name == "target" || name == ".lake"
}

fn put_all(from: &Path, to: &Path) -> Result<()> {
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let (from, to) = (entry.path(), to.join(entry.file_name()));
        if is_built(&entry.file_name()) {
            continue;
        }
        if entry.file_type()?.is_dir() {
            put_all(&from, &to)?;
        } else {
            put(&from, &to)?;
        }
    }
    Ok(())
}

impl Copy {
    /// Takes the files as they are now, into a folder with this name
    pub fn of(root: &Path, name: &str) -> Result<Self> {
        let to = target(name);
        for file in ["Cargo.toml", "Cargo.lock"] {
            put(&root.join(file), &to.join(file))?;
        }
        // tests read models and examples from the folder of proofs
        for folder in ["crates", "docs", "proofs"] {
            put_all(&root.join(folder), &to.join(folder))?;
        }
        Ok(Self(to))
    }

    pub fn root(&self) -> &Path {
        &self.0
    }

    /// Puts another text into a file while `look` runs. Fails unless the old one is there exactly
    /// once, so a fault that no longer fits the code is told
    pub fn with<T>(
        &self,
        file: &str,
        (old, new): (&str, &str),
        look: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        let path = self.0.join(file);
        let text = fs::read_to_string(&path)?;
        let count = text.matches(old).count();
        if count != 1 {
            bail!("{file} has {count} places with this text, and the fault needs one:\n{old}");
        }
        fs::write(&path, text.replace(old, new))?;
        let found = look();
        fs::write(&path, text)?;
        found
    }
}
