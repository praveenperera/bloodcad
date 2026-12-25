//! Looks for faults in the arithmetic with units, in the types of Rust and in the language
//!
//! `README.md` says what is proven, what is tested, and what is not

mod calls;
mod model;
mod orders;
mod places;
mod rules;
mod table;
#[cfg(test)]
mod tests;

use std::path::PathBuf;

use clap::{Parser, Subcommand};
use color_eyre::eyre::{Result, ensure};

use crate::places::{PAIRS, SINGLES};

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[derive(Parser)]
#[command(about)]
struct Arguments {
    #[command(subcommand)]
    what: What,
}

#[derive(Subcommand)]
enum What {
    /// Runs the cases of a file, and prints what the language says to each
    ///
    /// A case is some steps of a function, and `%%` in a line of its own ends it. Items stand above a line with `--`, and lines
    /// such as `> width=5mm` above everything are sizes of the caller
    Ask {
        /// The file
        file: PathBuf,
    },
    /// Compares every pair of types in every place with the rules
    Pairs,
    /// Tries every call of the SDK without names, and tells which values could change places
    Swaps,
    /// Makes up functions, records and cases, and calls them with values in every order
    Orders {
        /// How many calls each thread makes
        count: usize,
        /// How many threads
        threads: u64,
        /// Where the made-up numbers start, so that another start gives other calls
        start: u64,
    },
    /// Lists everything that a model can call, as it would declare it
    Calls,
}

fn main() -> Result<()> {
    color_eyre::install()?;
    match Arguments::parse().what {
        What::Ask { file } => ask(&std::fs::read_to_string(file)?),
        What::Pairs => pairs()?,
        What::Swaps => {
            let found = calls::swaps(
                bloodcad_lang::calls(None)
                    .iter()
                    .map(|call| call.signature.as_str()),
            );
            println!("{} calls ask for a name", found.refused);
            for call in found.taken.iter().chain(&found.unclear) {
                println!("asks for none: {call}");
            }
            ensure!(
                found.taken.is_empty() && found.unclear.is_empty(),
                "values can change places"
            );
        }
        What::Orders {
            count,
            threads,
            start,
        } => orders(count, threads, start)?,
        What::Calls => {
            for call in bloodcad_lang::calls(None) {
                println!("{}", call.signature);
            }
        }
    }
    Ok(())
}

fn pairs() -> Result<()> {
    let found = table::compare(PAIRS, SINGLES);
    println!("taken  refused  place");
    for (place, (taken, refused)) in &found.counts {
        println!("{taken:5}  {refused:7}  {}", place.replace('\n', ";"));
    }
    println!("codes of the refusals: {:?}", found.codes);
    for one in &found.differences {
        println!("differs: {one}");
    }
    ensure!(
        found.differences.is_empty(),
        "{} differ",
        found.differences.len()
    );
    Ok(())
}

fn ask(cases: &str) {
    for case in cases.split("\n%%\n").filter(|case| !case.trim().is_empty()) {
        let (given, rest): (Vec<&str>, Vec<&str>) =
            case.lines().partition(|line| line.starts_with("> "));
        let sizes: Vec<(&str, &str)> = given
            .iter()
            .filter_map(|line| line[2..].split_once('='))
            .collect();
        let rest = rest.join("\n");
        let (items, steps) = rest.split_once("\n--\n").unwrap_or(("", &rest));
        let answer = model::answer(items, steps, &sizes);
        println!("{}", case.trim());
        for input in &answer.inputs {
            println!(
                "   {} is {} in {:?}",
                input.name, input.default, input.range
            );
        }
        for value in &answer.values {
            println!("   = {value}");
        }
        for error in &answer.errors {
            let place = answer.source.slice(error.span);
            let hint = error.hint.as_deref().unwrap_or("no hint");
            println!(
                "   ! {} at `{place}`: {} [expected {:?}, found {:?}] {hint}",
                error.code_text(),
                error.message,
                error.expected,
                error.found
            );
        }
        println!();
    }
}

/// Prints what calls with values in every order show
fn orders(count: usize, threads: u64, start: u64) -> Result<()> {
    let look = |own| std::thread::spawn(move || orders::look(count, start + own));
    let threads: Vec<_> = (0..threads).map(look).collect();
    let mut found = orders::Found::default();
    for thread in threads {
        found.add(thread.join().expect("a thread that ends"));
    }
    println!(
        "{} calls, {} orders taken, {} refused, {} lists asked for a name without need",
        found.calls, found.taken, found.refused, found.lists
    );
    for (name, all) in [
        ("change places", &found.swapped),
        ("break the rule", &found.wrong),
        ("are refused without need", &found.strict),
    ] {
        println!("{} {name}", all.len());
        for one in all.iter().take(25) {
            println!("---\n{one}");
        }
    }
    let is_right = found.swapped.is_empty() && found.wrong.is_empty() && found.strict.is_empty();
    ensure!(is_right, "the rule does not hold");
    Ok(())
}
