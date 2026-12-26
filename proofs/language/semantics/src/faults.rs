//! Mistakes that a proof or a tie has to find, each in a copy of the proofs or of the code
//!
//! All mistakes in the code are planted at once and sleep until a variable of the environment names one of them, so one build is enough

mod list;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use color_eyre::eyre::{Context, Result, ensure};

use self::list::{CODE, PROOFS};
use crate::core::{home, lake};

/// Names the mistake that is awake
const AWAKE: &str = "FERUSCAD_MISTAKE";
/// Stands in the text of a mistake for the question whether it is awake
const IS_AWAKE: &str = "IS_AWAKE";

struct Fault {
    /// What is wrong
    name: &'static str,
    /// The file, from the folder of the proofs in Lean or of the crates
    file: &'static str,
    /// A text that the file has once
    right: &'static str,
    /// The text in its place
    wrong: &'static str,
    /// The words of this program that have to find it. The proofs need none
    looks: &'static [&'static str],
    /// What has to be said then, so that nothing else counts as finding it
    says: &'static str,
}

impl Fault {
    fn plant(&self, folder: &Path, wrong: &str) -> Result<String> {
        let path = folder.join(self.file);
        let text = fs::read_to_string(&path).wrap_err(self.file)?;
        let times = text.matches(self.right).count();
        ensure!(
            times == 1,
            "{} has `{}` {times} times, so the mistake has no place",
            self.file,
            self.right
        );
        fs::write(&path, text.replacen(self.right, wrong, 1))?;
        Ok(text)
    }

    /// Tells what a look said. Returns whether it found the mistake, for the right reason
    fn judge(&self, is_quiet: bool, said: &str) -> bool {
        let is_found = !is_quiet && said.contains(self.says);
        println!(
            "{}: {}",
            if is_found { "found" } else { "NOT FOUND" },
            self.name
        );
        if !is_found {
            let start = said.len().saturating_sub(1500);
            println!("{}", said.get(start..).unwrap_or(said));
        }
        is_found
    }
}

/// Names the statement around each error that Lean told, as `breaks NAME`
fn broken(folder: &Path, said: &str) -> String {
    let around = |line: &str| -> Option<String> {
        let mut place = line.strip_prefix("error: ")?.split(':');
        let text = fs::read_to_string(folder.join(place.next()?)).ok()?;
        let row: usize = place.next()?.parse().ok()?;
        let above: Vec<&str> = text.lines().take(row).collect();
        let heads = ["theorem ", "example "];
        let head = above
            .into_iter()
            .rev()
            .find(|line| heads.iter().any(|own| line.starts_with(own)))?;
        Some(format!("breaks {}\n", head.split_whitespace().nth(1)?))
    };
    let mut names: Vec<String> = said.lines().filter_map(around).collect();
    names.dedup();
    names.concat()
}

fn copy_folder(from: &Path, to: &Path, leaves: &[&str]) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        copy_entry(&entry?, to, leaves)?;
    }
    Ok(())
}

fn copy_entry(entry: &fs::DirEntry, to: &Path, leaves: &[&str]) -> Result<()> {
    let name = entry.file_name();
    if name == ".git" || leaves.iter().any(|own| name == *own) {
        return Ok(());
    }
    let kind = entry.file_type()?;
    let to = to.join(name);
    if kind.is_dir() {
        copy_folder(&entry.path(), &to, leaves)?;
    } else if kind.is_file() {
        fs::copy(entry.path(), to)?;
    }
    Ok(())
}

fn copy_inputs(from: &Path, to: &Path, inputs: &[&str], leaves: &[&str]) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        if inputs.iter().any(|name| entry.file_name() == *name) {
            copy_entry(&entry, to, leaves)?;
        }
    }
    Ok(())
}

/// Copies the inputs needed to build the proof runner and the product
fn copy_workspace(from: &Path, to: &Path) -> Result<()> {
    copy_inputs(
        from,
        to,
        &[
            "Cargo.toml",
            "Cargo.lock",
            "crates",
            "docs",
            "fonts",
            "models",
        ],
        &["target"],
    )?;

    // The product workspace resolves the reference evaluator as a dev dependency of the language
    let proofs = from.join("proofs");
    let language = proofs.join("language");
    if proofs.symlink_metadata()?.is_dir() && language.symlink_metadata()?.is_dir() {
        copy_inputs(
            &language,
            &to.join("proofs/language"),
            &["reference", "semantics"],
            &["target", ".lake"],
        )?;
    }
    Ok(())
}

/// Plants the mistakes in the proofs, in two copies at the same time. Returns how many stay hidden
pub fn proofs() -> Result<usize> {
    let (left, right) = PROOFS.split_at(PROOFS.len() / 2);
    let (left, right) = rayon::join(|| in_proofs(left), || in_proofs(right));
    let hidden = left? + right?;
    println!("{} mistakes in the proofs, {hidden} hidden", PROOFS.len());
    Ok(hidden)
}

fn in_proofs(faults: &[Fault]) -> Result<usize> {
    let scratch = tempfile::tempdir()?;
    let folder = scratch.path().join("lean");
    copy_folder(&home().join("lean"), &folder, &[])?;
    let mut hidden = 0;
    for fault in faults {
        let before = fault.plant(&folder, fault.wrong)?;
        let (is_quiet, said) = lake(&folder, &["build", "Semantics"])?;
        let said = format!("{said}\n{}", broken(&folder, &said));
        hidden += usize::from(!fault.judge(is_quiet, &said));
        fs::write(folder.join(fault.file), before)?;
    }
    Ok(hidden)
}

/// The copy of the workspace with all mistakes in it
fn copy() -> PathBuf {
    home().join("target/copy")
}

/// Plants all mistakes in a copy of the code and builds it. This takes about 7 GB
pub fn build() -> Result<usize> {
    let rust = copy();
    let whole = home().join("../../..");
    if rust.exists() {
        // the built files lie elsewhere and stay
        fs::remove_dir_all(&rust)?;
    }
    copy_workspace(&whole, &rust)?;
    let own = rust.join("proofs/language/semantics");
    for fault in CODE {
        let question = format!(
            "std::env::var({AWAKE:?}).is_ok_and(|own| own == {:?})",
            fault.name
        );
        ensure!(
            fault.wrong.contains(IS_AWAKE),
            "`{}` would never sleep",
            fault.name
        );
        fault.plant(
            &rust.join("crates"),
            &fault.wrong.replace(IS_AWAKE, &question),
        )?;
    }
    let done = Command::new("cargo")
        .args(["build", "--locked", "--bin", "semantics"])
        .env("CARGO_TARGET_DIR", home().join("target/planted"))
        .current_dir(&own)
        .status()?;
    ensure!(done.success(), "the code with the mistakes does not build");
    Ok(0)
}

/// Wakes the mistakes in the code, one after the other. Returns how many stay hidden
pub fn code() -> Result<usize> {
    let program = home().join("target/planted/debug/semantics");
    let look = |words: &[&str], awake: &str| -> Result<(bool, String)> {
        let out = Command::new(&program)
            .args(words)
            .env(AWAKE, awake)
            .current_dir(home())
            .output()
            .wrap_err("`faults build` has to run first")?;
        let said = [out.stdout, out.stderr].concat();
        Ok((
            out.status.success(),
            String::from_utf8_lossy(&said).into_owned(),
        ))
    };
    // without a mistake each look has to be quiet, or it would find just anything
    let mut looks: Vec<&[&str]> = CODE.iter().map(|fault| fault.looks).collect();
    looks.sort_unstable();
    looks.dedup();
    for words in looks {
        let (is_quiet, said) = look(words, "")?;
        ensure!(
            is_quiet,
            "{words:?} finds something without a mistake:\n{said}"
        );
    }
    let mut hidden = 0;
    for fault in CODE {
        let (is_quiet, said) = look(fault.looks, fault.name)?;
        hidden += usize::from(!fault.judge(is_quiet, &said));
    }
    println!("{} mistakes in the code, {hidden} hidden", CODE.len());
    Ok(hidden)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_workspace_inputs_only() -> Result<()> {
        let fixture = tempfile::tempdir()?;
        let from = fixture.path().join("source");
        let to = fixture.path().join("copy");
        for folder in [
            "crates",
            "crates/.git",
            "proofs/language/reference",
            "proofs/language/semantics",
            "proofs/models",
            "_scratch",
            "out",
            "node_modules",
        ] {
            fs::create_dir_all(from.join(folder))?;
            fs::write(from.join(folder).join("file"), b"source")?;
        }
        fs::write(from.join("Cargo.toml"), b"manifest")?;
        fs::write(from.join(".git"), b"gitdir: elsewhere")?;
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(from.join("_scratch"), from.join("docs"))?;
            std::os::unix::fs::symlink(from.join("Cargo.toml"), from.join("crates/link"))?;
        }
        copy_workspace(&from, &to)?;

        assert_eq!(fs::read(to.join("Cargo.toml"))?, b"manifest");
        assert!(to.join("crates/file").is_file());
        assert!(to.join("proofs/language/reference/file").is_file());
        assert!(to.join("proofs/language/semantics/file").is_file());
        for omitted in [
            "_scratch",
            "out",
            "node_modules",
            ".git",
            "crates/.git",
            "docs",
            "crates/link",
            "proofs/models",
        ] {
            assert!(to.join(omitted).symlink_metadata().is_err(), "{omitted}");
        }
        Ok(())
    }
}
