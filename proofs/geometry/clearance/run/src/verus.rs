//! Starts Verus and reads what it says

use std::path::Path;
use std::process::Command;
use std::time::Instant;

use color_eyre::eyre::{Context, Result, bail};

use crate::is_wanted;

/// What came of a model
pub enum Verdict {
    /// All of it holds, and how many functions Verus counted
    Holds { count: usize, seconds: f64 },
    /// So many functions do not hold, and what Verus wrote
    Fails { count: usize, text: String },
}

/// Verus on one file, with a limit on its effort, so that a proof that does not come to an end fails
pub fn verus(file: &Path) -> Result<Verdict> {
    let start = Instant::now();
    let out = Command::new("verus")
        .args(["--crate-type=lib", "--triggers-mode", "silent"])
        .args(["--num-threads", "2", "--rlimit", "5"])
        .arg(file)
        .output()
        .wrap_err("could not start verus")?;
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    let Some((holds, fails)) = counts(&text) else {
        bail!(
            "Verus did not get to the proofs of {}:\n{text}",
            file.display()
        );
    };
    // nothing to prove is no proof
    if fails == 0 && holds > 0 && out.status.success() {
        let seconds = start.elapsed().as_secs_f64();
        return Ok(Verdict::Holds {
            count: holds,
            seconds,
        });
    }
    Ok(Verdict::Fails { count: fails, text })
}

/// The numbers in `verification results:: 7 verified, 0 errors`
fn counts(text: &str) -> Option<(usize, usize)> {
    let line = text
        .lines()
        .find_map(|l| l.strip_prefix("verification results::"))?;
    let (holds, fails) = line.split_once(',')?;
    let number = |s: &str| s.split_whitespace().next()?.parse().ok();
    Some((number(holds)?, number(fails)?))
}

/// What a model is called, without its folder
fn name_of(file: &Path) -> String {
    let stem = file.file_stem().unwrap_or_default();
    stem.to_string_lossy().into_owned()
}

/// Proves every model that is wanted. Returns how many do not hold
pub fn prove(folder: &Path, names: &[String]) -> Result<usize> {
    let mut files: Vec<_> = std::fs::read_dir(folder)?
        .map(|e| Ok(e?.path()))
        .collect::<Result<_>>()?;
    files.retain(|f| {
        let is_model = f.extension().is_some_and(|e| e == "rs");
        is_model && is_wanted(&name_of(f), names)
    });
    files.sort();
    if files.is_empty() {
        bail!("no model has such a name");
    }
    let mut bad = 0;
    for file in files {
        let name = name_of(&file);
        match verus(&file)? {
            Verdict::Holds { count, seconds } => println!("{name}: {count} hold, {seconds:.1} s"),
            Verdict::Fails { text, .. } => {
                println!("{name}: NOT PROVEN\n{text}");
                bad += 1;
            }
        }
    }
    Ok(bad)
}
