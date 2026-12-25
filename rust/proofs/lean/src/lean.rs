//! Lean itself: the proofs, what they rest on, and the examples

use std::fs;
use std::path::Path;
use std::process::Command;

use color_eyre::Result;
use color_eyre::eyre::ensure;

use crate::{Folders, heard};

/// A command of Lean's build tool in a folder. Two threads are enough and keep memory low
pub(crate) fn lake(folder: &Path, words: &[&str]) -> Result<(bool, String)> {
    heard(
        Command::new("lake")
            .args(words)
            .env("LEAN_NUM_THREADS", "2")
            .current_dir(folder),
    )
}

/// The parts of the proofs in a folder, as an import names them
fn parts(folder: &Path, name: &str) -> Result<Vec<String>> {
    let mut all = Vec::new();
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        let Some(own) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let name = format!("{name}.{own}");
        if path.is_dir() {
            all.extend(parts(&path, &name)?);
        } else if path.extension().is_some_and(|e| e == "lean") {
            all.push(name);
        }
    }
    Ok(all)
}

/// Fails when `Proofs.lean` in a folder leaves out a part, as nobody would look at that one
pub(crate) fn ensure_all_imported(folder: &Path) -> Result<()> {
    let imports = fs::read_to_string(folder.join("Proofs.lean"))?;
    for part in parts(&folder.join("Proofs"), "Proofs")? {
        let line = format!("import {part}");
        ensure!(
            imports.lines().any(|l| l == line),
            "`Proofs.lean` has no `{line}`"
        );
    }
    Ok(())
}

/// Checks everything that needs Lean
pub(crate) fn check(folders: &Folders) -> Result<()> {
    ensure_all_imported(&folders.proofs)?;
    let (is_good, said) = lake(&folders.proofs, &["build", "Proofs", "Audit", "examples"])?;
    ensure!(is_good, "Lean finds a mistake:\n{said}");
    // the audit is a part of the build and speaks only when it runs, so that it is asked again
    let (is_good, rests) = lake(&folders.proofs, &["env", "lean", "Audit.lean"])?;
    ensure!(is_good, "a proof rests on more than Lean itself:\n{rests}");
    print!("{rests}");
    let fresh = folders.scratch().join("examples");
    if fresh.exists() {
        fs::remove_dir_all(&fresh)?;
    }
    fs::create_dir_all(&fresh)?;
    let told = fresh.to_string_lossy();
    let (is_good, said) = lake(&folders.proofs, &["exe", "examples", &told])?;
    ensure!(is_good, "the examples cannot be worked out:\n{said}");
    let mut count = 0;
    for file in fs::read_dir(&fresh)? {
        let file = file?;
        let kept = folders.proofs.join("examples").join(file.file_name());
        ensure!(
            fs::read(file.path())? == fs::read(&kept)?,
            "{} is not what Lean works out. `lake exe examples examples` writes it anew",
            kept.display()
        );
        count += 1;
    }
    let kept = fs::read_dir(folders.proofs.join("examples"))?.count();
    ensure!(
        count == kept,
        "Lean writes {count} files of examples, and {kept} are here"
    );
    println!("{count} files of examples are what Lean works out");
    Ok(())
}

/// Names the statement around each error that Lean told, as `breaks NAME`
pub(crate) fn broken(folder: &Path, said: &str) -> String {
    let around = |line: &str| -> Option<String> {
        let mut place = line.strip_prefix("error: ")?.split(':');
        let text = fs::read_to_string(folder.join(place.next()?)).ok()?;
        let row: usize = place.next()?.parse().ok()?;
        let above: Vec<&str> = text.lines().take(row).collect();
        let heads = ["theorem ", "example ", "def ", "axiom "];
        let head = above
            .into_iter()
            .rev()
            .find(|l| heads.iter().any(|h| l.starts_with(h)))?;
        let name = head.split_whitespace().nth(1)?;
        Some(format!("breaks {name}\n"))
    };
    let mut names: Vec<String> = said.lines().filter_map(around).collect();
    names.dedup();
    names.concat()
}
