//! Checks the proofs in Lean and what ties them to the code
//!
//! Only this tool needs Lean. The ties are ordinary tests of the crates

mod faults;
mod functions;
mod lean;

use std::path::{Path, PathBuf};
use std::process::Command;

use clap::{Parser, Subcommand};
use color_eyre::Result;
use color_eyre::eyre::{WrapErr, bail, ensure};
use mimalloc::MiMalloc;

#[global_allocator]
static ALLOCATOR: MiMalloc = MiMalloc;

/// The tests of the crates that tie the proofs to the code, by package
const TIES: [(&str, &[&str]); 2] = [
    (
        "bloodcad-kernel",
        &["the_proofs", "proven::", "five_volumes"],
    ),
    ("bloodcad-check", &["proven::", "the_proven_distance"]),
];

#[derive(Parser)]
#[command(about, version)]
struct Arguments {
    #[command(subcommand)]
    part: Part,
}

#[derive(Subcommand)]
enum Part {
    /// Checks all proofs and what they rest on, and works the examples out again
    Lean,
    /// Tells which functions have changed since they were compared with their proofs
    Changed,
    /// Runs the tests that compare the code with the proofs
    Ties,
    /// Puts mistakes into a copy, one after the other. A proof or a tie has to find each
    Faults {
        /// Only those with this in their name
        word: Option<String>,
    },
    /// Notes the functions as they are now, after somebody has compared them with their proofs
    Record,
}

/// The folders of the repository that matter here
struct Folders {
    /// The one of the Rust workspace
    rust: PathBuf,
    /// The one of the proofs
    proofs: PathBuf,
}

impl Folders {
    fn new() -> Result<Self> {
        let proofs = Path::new(env!("CARGO_MANIFEST_DIR")).canonicalize()?;
        let rust = proofs.ancestors().nth(2).map(Path::to_owned);
        let rust = rust.filter(|r| r.join("crates").is_dir());
        let rust = rust.ok_or_else(|| color_eyre::eyre::eyre!("no crates beside the proofs"))?;
        Ok(Self { rust, proofs })
    }

    /// Where copies and builds go. Git ignores it
    fn scratch(&self) -> PathBuf {
        self.proofs.join("target")
    }
}

/// Runs a command and gives back whether it ended well and all that it said
fn heard(command: &mut Command) -> Result<(bool, String)> {
    let out = command
        .output()
        .wrap_err_with(|| format!("cannot start {:?}", command.get_program()))?;
    let said = [out.stdout, out.stderr].concat();
    Ok((
        out.status.success(),
        String::from_utf8_lossy(&said).into_owned(),
    ))
}

/// Runs the ties of the workspace in a folder
fn ties(rust: &Path) -> Result<()> {
    for (package, words) in TIES {
        let mut run = Command::new("cargo");
        run.args(["test", "-p", package, "--lib", "--"]).args(words);
        let (is_good, said) = heard(run.current_dir(rust))?;
        ensure!(is_good, "the ties of {package} fail:\n{said}");
        let ran = said.lines().filter(|l| l.ends_with("... ok")).count();
        ensure!(ran > 0, "{package} has no ties:\n{said}");
        println!("{package}: {ran} ties hold");
    }
    Ok(())
}

fn main() -> Result<()> {
    color_eyre::install()?;
    let folders = Folders::new()?;
    match Arguments::parse().part {
        Part::Lean => lean::check(&folders),
        Part::Changed => {
            let changed = functions::changed(&folders)?;
            for c in &changed {
                println!("{c}");
            }
            if changed.is_empty() {
                println!("every function is the one that was compared with its proof");
                return Ok(());
            }
            bail!(
                "{} functions have changed. Compare each with its proof, and run `record` then",
                changed.len()
            )
        }
        Part::Ties => ties(&folders.rust),
        Part::Faults { word } => faults::run(&folders, word.as_deref().unwrap_or("")),
        Part::Record => functions::record(&folders),
    }
}
