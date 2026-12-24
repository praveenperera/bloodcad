//! Mistakes that a proof or a tie has to find, each in a copy of the code or of the proofs

mod list;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use color_eyre::Result;
use color_eyre::eyre::{WrapErr, ensure, eyre};

use crate::{Folders, heard, lean};

/// What has to find a mistake
#[derive(Clone, Copy)]
enum Finder {
    /// A test of the kernel
    Kernel(&'static str),
    /// A test of the crate that checks files
    Check(&'static str),
    /// Lean, when it builds this
    Lean(&'static str),
    /// Kani, when it runs this proof of the kernel on every float
    Kani(&'static str),
}

impl Finder {
    /// Whether nothing is wrong, and all that was said
    fn look(self, copy: &Copy) -> Result<(bool, String)> {
        let (package, test) = match self {
            Self::Kernel(test) => ("bloodcad-kernel", test),
            Self::Check(test) => ("bloodcad-check", test),
            Self::Lean(part) => {
                let folder = copy.rust.join("proofs/lean");
                let (is_good, said) = lean::lake(&folder, &["build", part])?;
                let broken = lean::broken(&folder, &said);
                return Ok((is_good, format!("{said}\n{broken}")));
            }
            Self::Kani(proof) => {
                return heard(
                    Command::new("cargo")
                        .args(["kani", "-p", "bloodcad-kernel", "-Z", "stubbing"])
                        .args(["--harness", proof])
                        .env("CARGO_TARGET_DIR", copy.built.join("kani"))
                        .current_dir(&copy.rust),
                );
            }
        };
        let (is_good, said) = heard(
            Command::new("cargo")
                .args(["test", "-p", package, "--lib", "--", test])
                .env("CARGO_TARGET_DIR", &copy.built)
                .env("CARGO_PROFILE_DEV_DEBUG", "0")
                .current_dir(&copy.rust),
        )?;
        ensure!(
            said.contains("running 1 test"),
            "`{test}` did not run alone:\n{said}"
        );
        Ok((is_good, said))
    }
}

/// Mistakes in one file that the same proof or tie has to find
struct Group {
    /// The file, from the folder of the Rust workspace
    file: &'static str,
    finder: Finder,
    faults: &'static [Fault],
}

struct Fault {
    /// What is wrong
    name: &'static str,
    /// A text that the file has once
    right: &'static str,
    wrong: &'static str,
    /// What has to be said when it is found, so that nothing else counts as finding it
    says: &'static str,
}

/// A copy of the workspace, where mistakes do no harm
struct Copy {
    rust: PathBuf,
    built: PathBuf,
}

impl Copy {
    /// Takes all files of the workspace that git knows or would know, and what Lean has built
    fn new(folders: &Folders) -> Result<Self> {
        let rust = folders.scratch().join("copy");
        if rust.exists() {
            fs::remove_dir_all(&rust)?;
        }
        let out = Command::new("git")
            .args([
                "ls-files",
                "-z",
                "--cached",
                "--others",
                "--exclude-standard",
            ])
            .current_dir(&folders.rust)
            .output()?;
        ensure!(out.status.success(), "git cannot list the files");
        for name in String::from_utf8(out.stdout)?.split_terminator('\0') {
            let from = folders.rust.join(name);
            // a file that was deleted and not committed is still listed
            if from.is_file() {
                copy_file(&from, &rust.join(name))?;
            }
        }
        let lake = "proofs/lean/.lake";
        copy_folder(&folders.rust.join(lake), &rust.join(lake))?;
        Ok(Self {
            rust,
            built: folders.scratch().join("built"),
        })
    }

    /// Tells what found a mistake, or fails when nothing did
    fn plant(&self, group: &Group, fault: &Fault) -> Result<()> {
        let file = self.rust.join(group.file);
        let text = fs::read_to_string(&file).wrap_err_with(|| group.file.to_owned())?;
        let times = text.matches(fault.right).count();
        ensure!(
            times == 1,
            "{} has `{}` {times} times, so the mistake has no place",
            group.file,
            fault.right
        );
        fs::write(&file, text.replacen(fault.right, fault.wrong, 1))?;
        let looked = group.finder.look(self);
        fs::write(&file, text)?;
        let (is_good, said) = looked?;
        ensure!(!is_good, "nothing found it");
        ensure!(!fault.says.is_empty(), "no reason is given:\n{said}");
        ensure!(
            said.contains(fault.says),
            "it was found for another reason than `{}`:\n{said}",
            fault.says
        );
        Ok(())
    }
}

fn copy_file(from: &Path, to: &Path) -> Result<()> {
    let folder = to
        .parent()
        .ok_or_else(|| eyre!("{} is no file", to.display()))?;
    fs::create_dir_all(folder)?;
    // the copy is new, so that Cargo never takes a build with a mistake in it for the right one
    fs::copy(from, to)?;
    Ok(())
}

fn copy_folder(from: &Path, to: &Path) -> Result<()> {
    for entry in fs::read_dir(from).wrap_err("`lean` has to run first")? {
        let entry = entry?;
        let to = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_folder(&entry.path(), &to)?;
        } else {
            copy_file(&entry.path(), &to)?;
        }
    }
    Ok(())
}

/// Plants every mistake with `word` in its name
pub(crate) fn run(folders: &Folders, word: &str) -> Result<()> {
    let copy = Copy::new(folders)?;
    let (mut found, mut missed) = (0, 0);
    for group in list::GROUPS {
        let wanted = |f: &&Fault| f.name.contains(word) || group.file.contains(word);
        let faults: Vec<&Fault> = group.faults.iter().filter(wanted).collect();
        if faults.is_empty() {
            continue;
        }
        // what fails anyway finds nothing
        let (is_good, said) = group.finder.look(&copy)?;
        ensure!(is_good, "{} fails without a mistake:\n{said}", group.file);
        for fault in faults {
            let start = Instant::now();
            match copy.plant(group, fault) {
                Ok(()) => {
                    found += 1;
                    let time = start.elapsed().as_secs();
                    println!("found: {} ({time} s)", fault.name);
                }
                Err(e) => {
                    missed += 1;
                    println!("MISSED: {}: {e}", fault.name);
                }
            }
        }
    }
    ensure!(
        missed == 0,
        "{missed} mistakes were not found, and {found} were"
    );
    ensure!(found > 0, "no mistake has `{word}` in its name");
    println!("all {found} mistakes were found");
    Ok(())
}
