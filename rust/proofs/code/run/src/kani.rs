//! Runs Kani and takes its answers apart

use std::path::Path;
use std::process::Command;

use color_eyre::eyre::{Result, bail};

use crate::is_wanted;
use crate::tools::{Said, said, target};

/// The crates that have proofs
const CRATES: [&str; 5] = [
    "bloodcad-units",
    "bloodcad-kernel",
    "bloodcad-check",
    "bloodcad-files",
    "bloodcad",
];

/// What Kani says about one proof
#[derive(Debug, PartialEq)]
pub struct Answer {
    pub name: String,
    pub holds: bool,
    /// What does not hold, line by line
    pub failed: Vec<String>,
    /// How many of the conditions can be met, and how many should be
    pub met: Option<(usize, usize)>,
    pub time: String,
}

impl Answer {
    /// A proof whose conditions nothing meets would say nothing
    pub fn is_good(&self) -> bool {
        self.holds && self.met.is_none_or(|(met, all)| met == all)
    }
}

/// Kani on some proofs of one crate, or on all of them
pub fn kani(root: &Path, package: &str, proof: Option<&str>, built: &str) -> Result<Said> {
    let mut command = Command::new("cargo");
    command
        .current_dir(root)
        .env("CARGO_TARGET_DIR", target(built))
        .args(["kani", "-p", package, "-Z", "stubbing"]);
    if let Some(proof) = proof {
        command.args(["--harness", proof]);
    }
    said(&mut command)
}

/// The answers in the output of Kani, in their order
pub fn answers(text: &str) -> Vec<Answer> {
    let mut all: Vec<Answer> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some(name) = line.strip_prefix("Checking harness ") {
            all.push(Answer {
                name: name.trim_end_matches('.').into(),
                holds: false,
                failed: Vec::new(),
                met: None,
                time: String::new(),
            });
        }
        let Some(last) = all.last_mut() else {
            continue;
        };
        if let Some(what) = line.strip_prefix("Failed Checks: ") {
            last.failed.push(what.into());
        } else if let Some(time) = line.strip_prefix("Verification Time: ") {
            last.time = time.into();
        } else if line.starts_with("VERIFICATION:- SUCCESSFUL") {
            last.holds = true;
        } else if let Some(met) = line.strip_suffix(" cover properties satisfied") {
            let mut numbers = met.split_whitespace().filter_map(|w| w.parse().ok());
            last.met = numbers.next().zip(numbers.next());
        }
    }
    all
}

/// Proves everything that is wanted. Returns how much does not hold
pub fn run(root: &Path, names: &[String]) -> Result<usize> {
    let (mut count, mut bad) = (0, 0);
    for package in CRATES {
        let asked: Vec<Option<&str>> = if names.is_empty() {
            vec![None]
        } else {
            names.iter().map(|n| Some(n.as_str())).collect()
        };
        for proof in asked {
            let Said { text, .. } = kani(root, package, proof, "kani")?;
            let found = answers(&text);
            if found.is_empty() && !text.contains("no harnesses matched") {
                bail!("Kani did not get to the proofs of {package}:\n{text}");
            }
            for a in found.iter().filter(|a| is_wanted(&a.name, names)) {
                let good = if a.is_good() { "proven" } else { "NOT PROVEN" };
                let Answer { name, time, .. } = a;
                println!("{package} {name}: {good}, {time}");
                if let Some((met, all)) = a.met.filter(|(met, all)| met != all) {
                    println!("  only {met} of {all} conditions can be met");
                }
                a.failed.iter().for_each(|f| println!("  {f}"));
                count += 1;
                bad += usize::from(!a.is_good());
            }
        }
    }
    if count == 0 {
        bail!("no proof has such a name");
    }
    println!("{count} proofs, {bad} not proven");
    Ok(bad)
}
