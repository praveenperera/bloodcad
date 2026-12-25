//! Checks what is proven about joining, cutting and intersecting solids
//!
//! Only this tool needs Lean. The ties are ordinary tests of the kernel

mod faults;
#[path = "../../../../lean/src/functions.rs"]
mod functions;
#[expect(
    dead_code,
    reason = "the examples of the other folder are not needed here"
)]
#[path = "../../../../lean/src/lean.rs"]
mod lean;

use std::path::{Path, PathBuf};
use std::process::Command;

use clap::{Parser, Subcommand};
use color_eyre::Result;
use color_eyre::eyre::{WrapErr, bail, ensure, eyre};
use mimalloc::MiMalloc;

#[global_allocator]
static ALLOCATOR: MiMalloc = MiMalloc;

/// The tests of the kernel that tie the proofs to the code
const TIES: [&str; 2] = [
    "boolean::pieces::pieces_cover_a_cut_triangle_as_often_as_its_outline_does",
    "boolean::clean::merge::ties::edits_are_those_of_the_proofs_and_keep_the_surface_closed",
];

#[derive(Parser)]
#[command(about, version)]
struct Arguments {
    #[command(subcommand)]
    part: Part,
}

#[derive(Subcommand)]
enum Part {
    /// Checks all proofs and what they rest on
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
        let rust = proofs.ancestors().nth(4).map(Path::to_owned);
        let rust = rust.filter(|r| r.join("crates").is_dir());
        let rust = rust.ok_or_else(|| eyre!("no crates beside the proofs"))?;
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

/// What `cargo` needs to run one test of the kernel
fn words_of(test: &str) -> [&str; 7] {
    [
        "test",
        "-p",
        "feruscad-kernel",
        "--lib",
        "--",
        "--exact",
        test,
    ]
}

/// Runs one test of the kernel of a workspace. Fails when it is not there
fn tie(command: &mut Command, rust: &Path) -> Result<(bool, String)> {
    let (is_good, said) = heard(command.current_dir(rust))?;
    ensure!(
        said.contains("running 1 test"),
        "the test did not run:\n{said}"
    );
    Ok((is_good, said))
}

fn check_lean(folders: &Folders) -> Result<()> {
    lean::ensure_all_imported(&folders.proofs)?;
    let (is_good, said) = lean::lake(&folders.proofs, &["build", "Proofs", "Audit"])?;
    ensure!(is_good, "Lean finds a mistake:\n{said}");
    // the audit speaks only when it runs, so it is asked again
    let (is_good, rests) = lean::lake(&folders.proofs, &["env", "lean", "Audit.lean"])?;
    ensure!(is_good, "a proof rests on more than Lean itself:\n{rests}");
    print!("{rests}");
    Ok(())
}

fn main() -> Result<()> {
    color_eyre::install()?;
    let folders = Folders::new()?;
    match Arguments::parse().part {
        Part::Lean => check_lean(&folders),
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
        Part::Ties => {
            for test in TIES {
                let mut cargo = Command::new("cargo");
                let (is_good, said) = tie(cargo.args(words_of(test)), &folders.rust)?;
                ensure!(is_good, "`{test}` fails:\n{said}");
                println!("holds: {test}");
            }
            Ok(())
        }
        Part::Faults { word } => faults::run(&folders, word.as_deref().unwrap_or("")),
        Part::Record => functions::record(&folders),
    }
}
