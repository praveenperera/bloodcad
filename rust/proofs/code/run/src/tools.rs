//! Starts the tools and reads what they say

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use color_eyre::eyre::{Context, Result, bail};

use crate::is_wanted;

/// What a tool wrote, and how long it took
pub struct Said {
    /// Both of its outputs, one after the other
    pub text: String,
    /// In seconds
    pub time: f64,
}

/// Runs a command to its end, whatever comes of it
pub fn said(command: &mut Command) -> Result<Said> {
    let start = Instant::now();
    let out = command
        .output()
        .wrap_err_with(|| format!("could not start {command:?}"))?;
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    Ok(Said {
        text,
        time: start.elapsed().as_secs_f64(),
    })
}

/// Where the tools put what they build, apart from the builds of the workspace
pub fn target(of: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(of)
}

/// Verus on one model
pub fn verus(root: &Path, model: &str) -> Result<Said> {
    let file = root.join("proofs/code/verus").join(model);
    said(
        Command::new("verus")
            .args(["--crate-type=lib", "--triggers-mode", "silent"])
            .arg(file.with_extension("rs")),
    )
}

/// The line that tells how many functions of a model hold, and whether all of them do
pub fn verdict_of_verus(text: &str) -> Option<(&str, bool)> {
    let line = text
        .lines()
        .find(|l| l.starts_with("verification results::"))?;
    Some((line, line.ends_with(" 0 errors")))
}

/// Proves every model that is wanted. Returns how many do not hold
pub fn prove_models(root: &Path, names: &[String]) -> Result<usize> {
    let mut models: Vec<String> = std::fs::read_dir(root.join("proofs/code/verus"))?
        .map(|e| {
            Ok(e?
                .path()
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned())
        })
        .collect::<Result<_>>()?;
    models.retain(|m| is_wanted(m, names));
    models.sort();
    if models.is_empty() {
        bail!("no model has such a name");
    }
    let mut bad = 0;
    for model in models {
        let Said { text, time } = verus(root, &model)?;
        match verdict_of_verus(&text) {
            Some((line, true)) => println!("{model}: {line}, {time:.1} s"),
            _ => {
                println!("{model}: NOT PROVEN\n{text}");
                bad += 1;
            }
        }
    }
    Ok(bad)
}
