//! Runs Kani and takes its answers apart

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;

use color_eyre::eyre::{Result, bail};

use crate::is_wanted;
use crate::tools::{Said, said, target};

/// The crates that have proofs, and their folders. The last one is no member of the workspace
const CRATES: [(&str, &str); 6] = [
    ("feruscad-units", "crates/units"),
    ("feruscad-kernel", "crates/kernel"),
    ("feruscad-check", "crates/check"),
    ("feruscad-files", "crates/files"),
    ("feruscad", "crates/feruscad"),
    ("feruscad-proofs-real", "proofs/language/units/real"),
];

/// What Kani says about one proof
#[derive(Debug, PartialEq)]
pub struct Answer {
    pub name: String,
    pub holds: bool,
    /// What does not hold, line by line
    pub failed: Vec<String>,
    /// The conditions of the proof by their places, and whether an input meets each. The compiler may
    /// copy one into several paths, of which one is enough
    pub met: BTreeMap<String, bool>,
    pub time: String,
}

impl Answer {
    /// A proof whose conditions nothing meets would say nothing
    pub fn is_good(&self) -> bool {
        self.holds && self.met.values().all(|met| *met)
    }
}

/// Kani on some proofs of one crate
pub fn kani(root: &Path, package: &str, proofs: &[String], built: &str) -> Result<Said> {
    let Some((_, folder)) = CRATES.iter().find(|(name, _)| *name == package) else {
        bail!("no folder is known for the proofs of {package}");
    };
    let mut command = Command::new("cargo");
    command
        .current_dir(root.join(folder))
        .env("CARGO_TARGET_DIR", target(built))
        .args(["kani", "-Z", "stubbing"]);
    for proof in proofs {
        command.args(["--harness", proof]);
    }
    said(&mut command)
}

/// The answers in the output of Kani, in their order
pub fn answers(text: &str) -> Vec<Answer> {
    let mut all: Vec<Answer> = Vec::new();
    // about the check that the lines are in
    let (mut is_condition, mut is_met) = (false, false);
    for line in text.lines() {
        let line = line.trim();
        if let Some(name) = line.strip_prefix("Checking harness ") {
            all.push(Answer {
                name: name.trim_end_matches('.').into(),
                holds: false,
                failed: Vec::new(),
                met: BTreeMap::new(),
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
        } else if line.starts_with("Check ") {
            is_condition = line.contains(".cover.");
        } else if let Some(status) = line.strip_prefix("- Status: ") {
            is_met = status == "SATISFIED";
        } else if let Some(place) = line.strip_prefix("- Location: ").filter(|_| is_condition) {
            *last.met.entry(place.into()).or_default() |= is_met;
        }
    }
    all
}

/// The names of the proofs below a folder
fn proofs_in(folder: &Path) -> Result<Vec<String>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            found.append(&mut proofs_in(&path)?);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let text = fs::read_to_string(&path)?;
            let after = text.split("#[kani::proof]").skip(1);
            let names = after.filter_map(|t| Some(t.split_once("\nfn ")?.1.split_once('(')?.0));
            found.extend(names.map(String::from));
        }
    }
    Ok(found)
}

/// Proves everything that is wanted. Returns how much does not hold
pub fn run(root: &Path, names: &[String]) -> Result<usize> {
    let (mut count, mut bad) = (0, 0);
    for (package, folder) in CRATES {
        let mut wanted = proofs_in(&root.join(folder).join("src"))?;
        wanted.retain(|n| is_wanted(n, names));
        if wanted.is_empty() {
            continue;
        }
        let Said { text, .. } = kani(root, package, &wanted, "kani")?;
        let found = answers(&text);
        // a proof that Kani never looked at must not pass in silence
        if found.len() != wanted.len() {
            let (some, all) = (found.len(), wanted.len());
            bail!("Kani only got to {some} of {all} proofs of {package}:\n{text}");
        }
        for a in &found {
            let good = if a.is_good() { "proven" } else { "NOT PROVEN" };
            let Answer { name, time, .. } = a;
            println!("{package} {name}: {good}, {time}");
            for (place, _) in a.met.iter().filter(|(_, met)| !**met) {
                println!("  no input meets the condition at {place}");
            }
            a.failed.iter().for_each(|f| println!("  {f}"));
            count += 1;
            bad += usize::from(!a.is_good());
        }
    }
    if count == 0 {
        bail!("no proof has such a name");
    }
    println!("{count} proofs, {bad} not proven");
    Ok(bad)
}
