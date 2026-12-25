//! Tells when a function has changed since somebody last compared it with its model
//!
//! The tests that run both tell when their results differ. They do not tell of a change that their
//! inputs never reach, and this does

use std::fmt::Write;
use std::fs;
use std::path::Path;

use color_eyre::eyre::{Context, Result, bail};

/// Functions with a model: its name, the file, and how the function starts
const MODELED: [(&str, &str, &str); 21] = [
    ("bend", "motion/leg.rs", "fn of_move("),
    ("bend", "motion/leg.rs", "fn frame("),
    ("bend", "motion/leg.rs", "fn bend("),
    ("decide", "motion/search.rs", "fn hunt("),
    ("decide", "motion/search.rs", "fn decide("),
    ("decide", "motion/search.rs", "fn enough("),
    ("decide", "motion/search.rs", "fn halves("),
    ("decide", "motion/search.rs", "fn step("),
    ("decide", "motion/search.rs", "fn look_into("),
    ("decide", "motion/search.rs", "fn unclear("),
    ("decide", "motion/search.rs", "fn open_up("),
    ("decide", "motion/leg.rs", "fn keeps_off("),
    ("nearest", "motion/search.rs", "fn hunt("),
    ("nearest", "motion/search.rs", "fn decide("),
    ("nearest", "motion/search.rs", "fn enough("),
    ("nearest", "motion/search.rs", "fn of_use("),
    ("pruned", "gap.rs", "fn least_gap2("),
    ("pruned", "tree.rs", "fn collect_unless("),
    ("pruned", "tree.rs", "fn collect_few("),
    ("pruned", "tree.rs", "fn any_meeting("),
    ("pruned", "tree.rs", "fn any_meeting_unless("),
];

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
pub fn run(home: &Path, write: bool) -> Result<usize> {
    let kernel = home.join("../../../crates/kernel/src");
    let mut now = String::new();
    for (model, file, start) in MODELED {
        let text = fs::read_to_string(kernel.join(file))?;
        let found = function(&text, start).wrap_err_with(|| format!("in {file}"))?;
        let name = start.trim_end_matches('(');
        writeln!(now, "{model} {file} {name} {:016x}", stamp(found))?;
    }
    let list = home.join("stamps.txt");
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
