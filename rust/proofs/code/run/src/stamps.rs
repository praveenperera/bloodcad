//! Tells when a function has changed since somebody last compared it with its model
//!
//! The tests that run both tell when their results differ. They do not tell of a change that their
//! inputs never reach, and this does

use std::fmt::Write;
use std::fs;
use std::path::Path;

use color_eyre::eyre::{Context, Result, bail};

/// Functions with a model: its name, the file, and how the function starts
const MODELED: [(&str, &str, &str); 15] = [
    (
        "tree",
        "crates/kernel/src/tree.rs",
        "fn new(boxes: Vec<Bounds>)",
    ),
    ("tree", "crates/kernel/src/tree.rs", "fn split("),
    ("tree", "crates/kernel/src/tree.rs", "fn turn_of("),
    ("tree", "crates/kernel/src/tree.rs", "fn collect("),
    ("tree", "crates/kernel/src/tree.rs", "fn collect_unless("),
    ("tree", "crates/kernel/src/bounds.rs", "fn touches("),
    (
        "tree",
        "crates/kernel/src/bounds.rs",
        "fn join(self, b: Self) -> Self {\n        Self {",
    ),
    (
        "sides",
        "crates/kernel/src/solid.rs",
        "fn of(points: &Table<PointId, V3>, triangles",
    ),
    (
        "sides",
        "crates/kernel/src/solid.rs",
        "fn part_fans(\n    points",
    ),
    ("joins", "crates/kernel/src/clip.rs", "fn settle_joins("),
    ("lists", "crates/feruscad/src/plates/pack.rs", "fn pack("),
    ("lists", "crates/feruscad/src/plates/pack.rs", "fn center("),
    (
        "lists",
        "crates/feruscad/src/plates.rs",
        "fn of(pieces: &[Piece], area: PrintArea, before: &Order)",
    ),
    ("lists", "crates/feruscad/src/plates.rs", "fn laid_out("),
    (
        "lists",
        "crates/feruscad/src/plates/order.rs",
        "fn followed_by(",
    ),
];

const LIST: &str = "proofs/code/stamps.txt";

/// The text of a function up to the brace that ends it, which the formatter puts below its start
fn function<'a>(text: &'a str, start: &str) -> Result<&'a str> {
    let [(at, _)] = text.match_indices(start).collect::<Vec<_>>()[..] else {
        bail!("there is not exactly one function that starts with {start:?}");
    };
    let line = text[..at].rfind('\n').map_or(0, |n| n + 1);
    let indent = text[line..].len() - text[line..].trim_start_matches(' ').len();
    let end = format!("\n{}}}\n", " ".repeat(indent));
    let Some(length) = text[at..].find(&end) else {
        bail!("the function that starts with {start:?} has no end");
    };
    Ok(&text[at..at + length + end.len()])
}

/// A short number for a text, where other spaces and line breaks change nothing
fn stamp(text: &str) -> u64 {
    let words = text.split_whitespace().flat_map(|w| w.bytes().chain(*b" "));
    words.fold(0xcbf2_9ce4_8422_2325, |n, b| {
        (n ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Compares all functions with the list, or writes it anew. Returns how many have changed
pub fn run(root: &Path, write: bool) -> Result<usize> {
    let mut now = String::new();
    for (model, file, start) in MODELED {
        let text = fs::read_to_string(root.join(file))?;
        let found = function(&text, start).wrap_err_with(|| format!("in {file}"))?;
        let name = start.split('(').next().unwrap_or(start);
        writeln!(now, "{model} {file} {name} {:016x}", stamp(found))?;
    }
    let list = root.join(LIST);
    if write {
        fs::write(list, now)?;
        return Ok(0);
    }
    let before = fs::read_to_string(list)?;
    let known: Vec<&str> = before.lines().collect();
    let changed: Vec<&str> = now.lines().filter(|l| !known.contains(l)).collect();
    for line in &changed {
        println!("out of date: {line}");
    }
    println!(
        "{} of {} functions have changed",
        changed.len(),
        MODELED.len()
    );
    Ok(changed.len())
}
