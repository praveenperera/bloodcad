//! The core of the language in Lean: its proofs, and programs that run on both

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use color_eyre::eyre::{Context, Result, bail, ensure};

use crate::Seeds;
use crate::cases;

/// The folder of this package
pub fn home() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

/// Runs the build tool of Lean, with two threads to keep memory low. Gives whether it went well, stdout, and stderr apart
fn lake_output(folder: &Path, words: &[&str]) -> Result<(bool, String, String)> {
    let out = Command::new("lake")
        .args(words)
        .env("LEAN_NUM_THREADS", "2")
        .current_dir(folder)
        .output()
        .wrap_err("`lake` does not run, it comes with Lean")?;
    Ok((
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    ))
}

/// Runs the build tool of Lean, with two threads to keep memory low. Gives whether it went well with all that it said
pub fn lake(folder: &Path, words: &[&str]) -> Result<(bool, String)> {
    let (ok, stdout, stderr) = lake_output(folder, words)?;
    Ok((ok, format!("{stdout}{stderr}")))
}

/// Checks all proofs and what they rest on
pub fn prove() -> Result<usize> {
    let folder = home().join("lean");
    // nobody would look at a part that is not imported
    let imports = fs::read_to_string(folder.join("Semantics.lean"))?;
    for entry in fs::read_dir(folder.join("Semantics"))? {
        let path = entry?.path();
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let line = format!("import Semantics.{name}");
        ensure!(
            imports.lines().any(|own| own == line),
            "`Semantics.lean` has no `{line}`"
        );
    }
    let (is_good, said) = lake(&folder, &["build", "Semantics", "Audit"])?;
    ensure!(is_good, "Lean finds a mistake:\n{said}");
    // the audit is a part of the build and speaks only when it runs, so that it is asked again
    let (is_good, rests) = lake(&folder, &["env", "lean", "Audit.lean"])?;
    ensure!(is_good, "a proof rests on more than Lean itself:\n{rests}");
    print!("{rests}");
    Ok(0)
}

/// A model in Lean that writes programs with what it makes of them
#[derive(Clone, Copy)]
pub enum Model {
    /// The core of the language, with the steps that each program has. Without them it is a random number
    Core { steps: Option<u64> },
    /// The marks of failures that nobody answered
    Marks,
}

/// Lets Lean write programs
pub fn programs(seeds: Seeds, model: Model) -> Result<String> {
    let (name, steps) = match model {
        Model::Core { steps } => ("programs", steps),
        Model::Marks => ("marks", None),
    };
    let mut words = vec![
        "exe".into(),
        name.into(),
        seeds.from.to_string(),
        seeds.count.to_string(),
    ];
    words.extend(steps.map(|steps| steps.to_string()));
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let (is_good, stdout, stderr) = lake_output(&home().join("lean"), &words)?;
    ensure!(is_good, "Lean writes no programs:\n{stdout}{stderr}");
    let Some(start) = stdout.find("//# case ") else {
        bail!("Lean wrote no cases:\n{stdout}{stderr}");
    };
    Ok(stdout[start..].into())
}

/// Runs fresh programs on the real checker and the real machine. Returns how many come out in another way than in the model
pub fn agree(seeds: Seeds, model: Model) -> Result<usize> {
    let folder = tempfile::tempdir()?;
    let file = folder.path().join("programs.fcad");
    fs::write(&file, programs(seeds, model)?)?;
    cases::run_files(&[file], None, false, 1)
}
