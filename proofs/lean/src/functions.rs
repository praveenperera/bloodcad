//! Which functions the proofs are about, and whether they are still the same

use std::collections::BTreeMap;
use std::fs;

use color_eyre::Result;
use color_eyre::eyre::{ContextCompat, ensure, eyre};

use crate::Folders;

/// One line of `proven.txt`: a function, what it looked like, and the theorems about it
struct Proven<'a> {
    file: &'a str,
    /// Its name, or `name#2` for the second one with that name in the file
    item: &'a str,
    seen: &'a str,
    theorems: Vec<&'a str>,
}

impl<'a> Proven<'a> {
    fn read(line: &'a str) -> Result<Self> {
        let words: Vec<&str> = line.split_whitespace().collect();
        let [file, item, seen, theorems @ ..] = &words[..] else {
            return Err(eyre!("`{line}` is no line of `proven.txt`"));
        };
        ensure!(!theorems.is_empty(), "`{line}` names no theorem");
        Ok(Self {
            file,
            item,
            seen,
            theorems: theorems.to_vec(),
        })
    }
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// The code of a line without the comment at its end
fn code_of(line: &str) -> &str {
    let code = line.find("//").map_or(line, |at| &line[..at]);
    code.trim_end()
}

/// The text of a function or constant without its comments, whose changes do not matter
fn text_of(source: &str, item: &str) -> Result<String> {
    let (name, which) = match item.split_once('#') {
        Some((name, which)) => (name, Some(which.parse::<usize>()?)),
        None => (item, None),
    };
    let lines: Vec<&str> = source.lines().map(code_of).collect();
    let starts = |line: &str| {
        ["fn ", "const "].iter().any(|kind| {
            line.split_once(kind).is_some_and(|(before, after)| {
                let is_named = after.strip_prefix(name).is_some_and(|rest| {
                    !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_')
                });
                let is_item = before.split_whitespace().all(|w| {
                    w.starts_with("pub") || w == "const" || w == "super)" || w == "crate)"
                });
                is_named && is_item
            })
        })
    };
    let found: Vec<usize> = (0..lines.len()).filter(|&i| starts(lines[i])).collect();
    ensure!(!found.is_empty(), "there is no `{name}`");
    ensure!(
        which.is_some() || found.len() == 1,
        "there are {} of `{name}`, so say which",
        found.len()
    );
    let which = which.unwrap_or(1);
    ensure!(which > 0, "the first `{name}` is number 1");
    let first = *found
        .get(which - 1)
        .wrap_err_with(|| format!("there are only {} of `{name}`", found.len()))?;
    let deep = indent(lines[first]);
    let is_last =
        |line: &&&str| indent(line) == deep && (line.ends_with('}') || line.ends_with(';'));
    let last = lines[first..]
        .iter()
        .position(|line| is_last(&line))
        .wrap_err_with(|| format!("`{name}` has no end"))?;
    let kept: Vec<&str> = lines[first..=first + last]
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();
    Ok(kept.join("\n"))
}

/// A short number for a text that is another one after nearly every change (FNV-1a)
fn digest(text: &str) -> String {
    let start = 0xcbf2_9ce4_8422_2325_u64;
    let n = text.bytes().fold(start, |n, b| {
        (n ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    });
    format!("{n:016x}")
}

/// Every line of the table with what its function looks like now
fn compared<T>(
    folders: &Folders,
    mut look: impl FnMut(Option<Proven>, &str, &str) -> Option<T>,
) -> Result<Vec<T>> {
    let table = fs::read_to_string(folders.proofs.join("proven.txt"))?;
    let mut sources: BTreeMap<String, String> = BTreeMap::new();
    let mut out = Vec::new();
    for line in table.lines() {
        if line.is_empty() || line.starts_with('#') {
            out.extend(look(None, line, ""));
            continue;
        }
        let proven = Proven::read(line)?;
        if !sources.contains_key(proven.file) {
            let text = fs::read_to_string(folders.rust.join(proven.file))?;
            sources.insert(proven.file.to_owned(), text);
        }
        for theorem in &proven.theorems {
            has_theorem(folders, theorem)?;
        }
        let text = text_of(&sources[proven.file], proven.item)
            .map_err(|e| eyre!("{}: {e}", proven.file))?;
        out.extend(look(Some(proven), line, &digest(&text)));
    }
    Ok(out)
}

/// Fails unless `Proofs/Float/Even.lean` has the theorem of `Float.Even:even_rounds`
fn has_theorem(folders: &Folders, theorem: &str) -> Result<()> {
    let (module, name) = theorem
        .split_once(':')
        .wrap_err_with(|| format!("`{theorem}` is no theorem"))?;
    let file = format!("Proofs/{}.lean", module.replace('.', "/"));
    let text = fs::read_to_string(folders.proofs.join(&file))?;
    let is_there = text.lines().any(|l| {
        l.strip_prefix("theorem ")
            .and_then(|l| l.strip_prefix(name))
            .is_some_and(|rest| rest.starts_with([' ', ':']) || rest.is_empty())
    });
    ensure!(is_there, "{file} has no theorem `{name}`");
    Ok(())
}

/// What is no longer as it was when it was compared with its proof
pub(crate) fn changed(folders: &Folders) -> Result<Vec<String>> {
    compared(folders, |proven, _, now| {
        let p = proven?;
        let theorems = p.theorems.join(" and ");
        (p.seen != now).then(|| format!("{}: `{}` has changed since {theorems}", p.file, p.item))
    })
}

/// Writes the table with the functions as they are
pub(crate) fn record(folders: &Folders) -> Result<()> {
    let lines = compared(folders, |proven, line, now| {
        Some(match proven {
            None => line.to_owned(),
            Some(p) => format!("{} {} {now} {}", p.file, p.item, p.theorems.join(" ")),
        })
    })?;
    let count = lines.iter().filter(|l| l.starts_with("crates")).count();
    fs::write(folders.proofs.join("proven.txt"), lines.join("\n") + "\n")?;
    println!("noted {count} functions");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE: &str = "
/// a fn half
const HALF: f64 = 0.5; // of one

impl A {
    /// Its half
    pub(crate) fn half(self) -> f64 {
        // why
        self.x * HALF
    } // done

    fn halves(&self) -> [f64; 2] {
        [self.half(); 2]
    }
}

impl B {
    fn half(self) -> f64 {
        let x = {
            self.y
        };
        x * HALF
    }
}
";

    #[test]
    fn a_function_is_found_by_its_whole_name_and_without_comments() {
        assert_eq!(text_of(SOURCE, "HALF").unwrap(), "const HALF: f64 = 0.5;");
        let first = "pub(crate) fn half(self) -> f64 {\nself.x * HALF\n}";
        assert_eq!(text_of(SOURCE, "half#1").unwrap(), first);
        let second = "fn half(self) -> f64 {\nlet x = {\nself.y\n};\nx * HALF\n}";
        assert_eq!(text_of(SOURCE, "half#2").unwrap(), second);
        assert!(text_of(SOURCE, "half").is_err());
        assert!(text_of(SOURCE, "half#0").is_err());
        assert!(text_of(SOURCE, "half#3").is_err());
        assert!(text_of(SOURCE, "hal").is_err());
        assert_ne!(digest(first), digest(second));
    }
}
