//! Faults that somebody could make, and the proof or test that has to find each of them
//!
//! A proof that no fault can break says nothing. So each one here gets a wrong version of the code
//! or of the model, and has to refuse it for the reason that is written beside it. None of them is
//! or was in the code

mod list;

use std::path::Path;
use std::process::Command;

use color_eyre::eyre::{Result, bail};

use crate::copy::Copy;
use crate::is_wanted;
use crate::kani::{answers, kani};
use crate::tools::{Said, said, target, verdict_of_verus, verus};

/// The tools and tests that look for faults. Each has a copy of the code for itself, so they can run
/// at the same time
#[derive(Clone, Copy, Debug, PartialEq, clap::ValueEnum)]
pub enum Looker {
    /// Proofs of Kani about the code itself
    Kani,
    /// Proofs of Verus about models
    Verus,
    /// Tests that compare the code with its models
    Tests,
    /// Proofs of Lean about the algebra of dimensions
    Lean,
}

/// What looks at the faulty code
#[derive(Clone, Copy)]
enum By {
    /// A proof of Kani, in a crate
    Kani(&'static str, &'static str),
    /// Verus, on a model
    Verus(&'static str),
    /// An ordinary test, in a crate, which compares the code with a model
    Test(&'static str, &'static str),
    /// A test in a file of its own beside a crate: the crate, the file and the test
    TestIn(&'static str, &'static str, &'static str),
    /// Lean, on the proofs in this folder, which have to break in this file
    Lean(&'static str, &'static str),
}

impl By {
    fn looker(self) -> Looker {
        match self {
            Self::Kani(..) => Looker::Kani,
            Self::Verus(_) => Looker::Verus,
            Self::Test(..) | Self::TestIn(..) => Looker::Tests,
            Self::Lean(..) => Looker::Lean,
        }
    }

    /// The proof, model or test
    fn name(self) -> &'static str {
        match self {
            Self::Kani(_, name)
            | Self::Verus(name)
            | Self::Test(_, name)
            | Self::TestIn(_, _, name)
            | Self::Lean(_, name) => name,
        }
    }
}

struct Fault {
    name: &'static str,
    file: &'static str,
    /// The text of the code, and the wrong one in its place
    change: (&'static str, &'static str),
    by: By,
    /// What the answer has to say, so that it is the right reason
    says: &'static str,
}

/// Why a fault was not found as it should be, or nothing when it was
fn missed(root: &Path, by: By, says: &str) -> Result<Option<String>> {
    let last = |text: &str| {
        let lines: Vec<&str> = text.lines().rev().take(60).collect();
        lines.into_iter().rev().collect::<Vec<_>>().join("\n")
    };
    Ok(match by {
        By::Kani(package, proof) => {
            let Said { text, .. } = kani(root, package, &[proof.into()], "faults")?;
            match &answers(&text)[..] {
                [one] if one.holds => Some("the proof still holds".into()),
                [one] => {
                    let found = one.failed.iter().any(|f| f.contains(says));
                    // a known fault that is repaired leaves nothing that fails
                    let is_repaired = one.failed.is_empty() && text.contains(says);
                    (!found && !is_repaired)
                        .then(|| format!("for another reason: {:?}", one.failed))
                }
                _ => Some(format!("Kani did not get to the proof:\n{}", last(&text))),
            }
        }
        By::Verus(model) => {
            let Said { text, .. } = verus(root, model)?;
            match verdict_of_verus(&text) {
                None => Some(format!("Verus did not get to the proof:\n{}", last(&text))),
                Some((_, true)) => Some("the model still holds".into()),
                Some((_, false)) => {
                    (!text.contains(says)).then(|| format!("for another reason:\n{}", last(&text)))
                }
            }
        }
        By::Lean(folder, file) => {
            let Said { text, .. } = said(
                Command::new("lake")
                    .current_dir(root.join(folder))
                    .arg("build"),
            )?;
            // a line of the build names the file, whether it holds or not
            if text.contains("Build completed successfully") {
                Some("the proofs still hold".into())
            } else {
                let place = format!("error: {file}");
                (!text.contains(&place) || !text.contains(says))
                    .then(|| format!("for another reason:\n{}", last(&text)))
            }
        }
        By::Test(package, test) | By::TestIn(package, _, test) => {
            let place = match by {
                By::TestIn(_, file, _) => vec!["--test", file],
                _ => vec!["--lib"],
            };
            let Said { text, .. } = said(
                Command::new("cargo")
                    .current_dir(root)
                    .env("CARGO_TARGET_DIR", target("tests"))
                    .args(["test", "-p", package])
                    .args(place)
                    .arg(test),
            )?;
            if text.contains("test result: ok") {
                Some("the test still passes".into())
            } else if !text.contains("test result: FAILED") {
                Some(format!("the test did not run:\n{}", last(&text)))
            } else {
                (!text.contains(says)).then(|| format!("for another reason:\n{}", last(&text)))
            }
        }
    })
}

/// Plants every fault that is wanted. Returns how many were not found
pub fn run(root: &Path, looker: Looker, names: &[String]) -> Result<usize> {
    let copy = Copy::of(root, &format!("copy-{looker:?}").to_lowercase())?;
    let (mut count, mut bad) = (0, 0);
    let wanted = |f: &&Fault| {
        let by = f.by.name();
        f.by.looker() == looker && (is_wanted(f.name, names) || is_wanted(by, names))
    };
    for f in list::FAULTS.iter().filter(wanted) {
        let why = copy.with(f.file, f.change, || missed(copy.root(), f.by, f.says))?;
        let by = f.by.name();
        count += 1;
        if let Some(why) = why {
            println!("NOT FOUND: {} ({by}): {why}", f.name);
            bad += 1;
        } else {
            println!("found: {} ({by})", f.name);
        }
    }
    if count == 0 {
        bail!("no fault has such a name");
    }
    println!("{count} faults, {bad} not found");
    Ok(bad)
}
