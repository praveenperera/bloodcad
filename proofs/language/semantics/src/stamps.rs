//! Tells when a function has changed since somebody last compared it with its model
//!
//! The programs that run on both tell when the results differ. They do not tell of a change that none of them reaches, and this does

use std::fmt::Write;
use std::fs;

use color_eyre::eyre::{Context, Result, bail};

use crate::core::home;

/// Functions with a model: the file of the model, the file of the function, and how it starts
const MODELED: &[(&str, &str, &str)] = &[
    ("Asked", "feruscad/src/design.rs", "pub fn new("),
    ("Asked", "feruscad/src/require.rs", "pub(crate) fn bind("),
    ("Asked", "feruscad/src/verify.rs", "pub fn verify("),
    (
        "Asked",
        "feruscad/src/verify.rs",
        "fn report(\n        &self,",
    ),
    ("Asked", "feruscad/src/verify.rs", "fn not_judged("),
    ("Asked", "feruscad/src/report.rs", "pub fn id("),
    ("Asked", "feruscad/src/report.rs", "pub fn open("),
    ("Asked", "feruscad/src/checks.rs", "pub(crate) fn judge("),
    (
        "Asked",
        "feruscad/src/checks/fits.rs",
        "pub(super) fn check<",
    ),
    ("Asked", "cli/src/model.rs", "fn main_build("),
    ("Asked", "cli/src/model.rs", "fn build("),
    ("Asked", "cli/src/model.rs", "fn judge("),
    ("Asked", "cli/src/model.rs", "fn take_design("),
    ("Asked", "lang/src/run.rs", "fn classify("),
    ("Asked", "cli/src/model.rs", "pub fn export(args:"),
    ("Asked", "lang/src/run.rs", "pub fn run("),
    ("Asked", "lang/src/run.rs", "fn empty(checked"),
    ("Asked", "lang/src/run.rs", "pub(crate) fn evaluate("),
    ("Settled", "lang/src/asks.rs", "pub fn lost("),
    ("Settled", "lang/src/asks.rs", "fn new(all"),
    ("Settled", "lang/src/asks.rs", "fn has(&self"),
    ("Settled", "lang/src/asks.rs", "fn key("),
    ("Settled", "lang/src/asks.rs", "pub fn keep_first("),
    ("Settled", "lang/src/asks.rs", "fn about(&self"),
    ("Settled", "lang/src/asks.rs", "fn of(part"),
    ("Settled", "lang/src/asks.rs", "fn to_held("),
    ("Settled", "lang/src/asks.rs", "pub fn given_up("),
    ("Settled", "lang/src/asks.rs", "fn give_up(ty"),
    ("Settled", "lang/src/asks.rs", "fn give_up_fields<"),
    ("Marked", "lang/src/machine/raised.rs", "pub fn into_value("),
    ("Marked", "lang/src/machine/raised.rs", "pub fn into_stop("),
    (
        "Marked",
        "lang/src/machine/raised.rs",
        "pub fn mark_answered(",
    ),
    ("Marked", "lang/src/machine/raised.rs", "fn waits_since("),
    (
        "Marked",
        "lang/src/machine/raised.rs",
        "fn add(&mut self, own: &Raised)",
    ),
    ("Marked", "lang/src/machine/raised.rs", "pub fn keep_first("),
    ("Marked", "lang/src/machine.rs", "pub fn marks("),
    ("Marked", "lang/src/machine.rs", "pub fn forget("),
    ("Marked", "lang/src/machine/raised.rs", "pub fn unanswered("),
    ("Marked", "lang/src/machine/raised.rs", "fn problems("),
    ("Marked", "lang/src/machine/raised.rs", "fn told(&self"),
    ("Marked", "lang/src/run.rs", "fn told(raised"),
    ("Core", "lang/src/check/expr.rs", "fn question_mark("),
    ("Core", "lang/src/check/expr.rs", "fn handed_on("),
    ("Core", "lang/src/run.rs", "fn build("),
    ("Core", "lang/src/run.rs", "fn steps("),
    ("Core", "lang/src/machine.rs", "pub fn step("),
    ("Core", "lang/src/machine.rs", "fn steps("),
    ("Core", "lang/src/machine.rs", "pub fn within<"),
    ("Core", "lang/src/machine.rs", "pub fn whole("),
    ("Places", "lang/src/place.rs", "pub fn next("),
    ("Places", "lang/src/place.rs", "pub fn empty("),
    (
        "Places",
        "lang/src/place.rs",
        "pub fn read<K: Kind>(self, banks",
    ),
    (
        "Places",
        "lang/src/place.rs",
        "pub fn write<K: Kind>(self, banks",
    ),
    ("Core", "lang/src/place.rs", "pub fn framed("),
    ("Core", "lang/src/check/call.rs", "fn call_with("),
    ("Core", "lang/src/check/expr.rs", "fn each<K: Kind>("),
    ("Core", "lang/src/check/expr.rs", "fn hand_on<"),
    ("Core", "lang/src/check/expr.rs", "pub(super) fn collect<"),
    ("Core", "lang/src/check.rs", "fn close_block_from("),
    ("Core", "lang/src/check.rs", "fn unread_fields("),
    ("Core", "lang/src/types.rs", "pub fn holds("),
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
pub fn run(write: bool) -> Result<usize> {
    let crates = home().join("../../../crates");
    let mut now = String::new();
    for (model, file, start) in MODELED {
        let text = fs::read_to_string(crates.join(file)).wrap_err(file)?;
        let found = function(&text, start).wrap_err_with(|| format!("in {file}"))?;
        let name = start
            .rsplit("fn ")
            .next()
            .and_then(|own| own.split(['(', '<']).next());
        let name = name.unwrap_or(start);
        writeln!(now, "{model} {file} {name} {:016x}", stamp(found))?;
    }
    let list = home().join("stamps.txt");
    if write {
        fs::write(list, now)?;
        return Ok(0);
    }
    let before = fs::read_to_string(list)?;
    let known: Vec<&str> = before.lines().collect();
    let changed: Vec<&str> = now.lines().filter(|line| !known.contains(line)).collect();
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
