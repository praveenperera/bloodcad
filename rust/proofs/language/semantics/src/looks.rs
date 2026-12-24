//! Models with random spaces, line breaks and comments. The usual look may not change what a model means or lose a comment

use std::fmt::Write as _;
use std::ops::Range;
use std::path::PathBuf;
use std::time::Duration;

use bloodcad_lang::source::Source;
use bloodcad_lang::{Limits, format};
use color_eyre::eyre::{Result, bail};

use crate::cases::{outcome, read_all, told};
use crate::random::Random;

/// Texts that cannot be read are of no use here, but most have to be right
const MOST_BROKEN: usize = 3;

/// Goes over a text and tells what is a comment, what a text in quotes, and what the rest
fn pieces(text: &str) -> Vec<(Piece, &str)> {
    let mut all = Vec::new();
    let mut at = 0;
    let bytes = text.as_bytes();
    while at < bytes.len() {
        let rest = &text[at..];
        let (kind, length) = if rest.starts_with("//") {
            (Piece::Comment, rest.find('\n').unwrap_or(rest.len()))
        } else if rest.starts_with('"') {
            (Piece::Quoted, quoted(rest))
        } else if rest.starts_with([' ', '\t', '\n']) {
            let end = rest.find(|own: char| !own.is_whitespace());
            (Piece::Space, end.unwrap_or(rest.len()))
        } else {
            let end = rest[1..].find([' ', '\t', '\n', '"', '/', '(', ')', ',']);
            let first = rest.chars().next().map_or(1, char::len_utf8);
            (
                Piece::Code,
                end.map_or(rest.len(), |end| end + 1).max(first),
            )
        };
        all.push((kind, &rest[..length]));
        at += length;
    }
    all
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Piece {
    Comment,
    Quoted,
    Space,
    Code,
}

/// How long a text in quotes is, with the texts in its values
fn quoted(text: &str) -> usize {
    let mut depth = 0;
    let mut is_escaped = false;
    for (at, letter) in text.char_indices().skip(1) {
        if is_escaped {
            is_escaped = false;
            continue;
        }
        match letter {
            '\\' => is_escaped = true,
            '{' => depth += 1,
            '}' => depth -= 1,
            '"' if depth == 0 => return at + 1,
            _ => {}
        }
    }
    text.len()
}

/// The comments of a text in their order, without the spaces that the usual look changes
fn comments(text: &str) -> Vec<String> {
    let own = pieces(text)
        .into_iter()
        .filter(|(kind, _)| *kind == Piece::Comment);
    own.map(|(_, text)| text.split_whitespace().collect::<Vec<_>>().join(""))
        .collect()
}

fn respaced(random: &mut Random, text: &str) -> String {
    let mut out = String::new();
    let mut last = Piece::Space;
    for (number, (kind, piece)) in pieces(text).into_iter().enumerate() {
        match kind {
            Piece::Space => {
                let breaks = piece.matches('\n').count();
                if breaks == 0 {
                    out.push_str(random.one(&[" ", "  ", "\t", "     "]));
                } else {
                    if last != Piece::Comment && random.once_in(12) {
                        let _ = write!(out, "{}// c{number}", random.one(&["", " ", "   "]));
                    }
                    let more = if random.once_in(6) {
                        random.below(4)
                    } else {
                        0
                    };
                    out.push_str(&"\n".repeat(breaks.min(2) + more));
                    if random.once_in(20) {
                        let _ = writeln!(out, "{}//   own {number}  ", random.one(&["", "      "]));
                    }
                    out.push_str(random.one(&["", " ", "    ", "\t"]));
                }
            }
            Piece::Code => {
                // around a bracket or a comma a space means nothing, but `f (x)` would be a new value
                let is_loose = piece.starts_with([')', ',']) || out.ends_with(['(', ',']);
                if is_loose && random.once_in(4) {
                    out.push(' ');
                }
                if out.ends_with('(') && random.once_in(10) {
                    out.push_str(random.one(&["\n", "\n\n\n", " // in\n"]));
                }
                out.push_str(piece);
            }
            Piece::Comment | Piece::Quoted => out.push_str(piece),
        }
        last = kind;
    }
    out
}

/// A line of `dbg` without the spaces of its left side, which has the text of the model as it stands there
fn without_spaces(line: String) -> String {
    match line.rsplit_once(" = ") {
        Some((text, value)) if line.starts_with("dbg ") => {
            let text: String = text.split_whitespace().collect();
            format!("{text} = {value}")
        }
        _ => line,
    }
}

/// What a text means, without its places
fn meaning(text: &str) -> Vec<String> {
    let source = Source::new("look.bcad", text);
    let limits = Limits {
        time: Duration::from_secs(20),
        ..Limits::default()
    };
    let outcome = outcome(&source, &[], limits);
    let lines = told(&source, &outcome).into_iter();
    let mut all: Vec<String> = lines
        .map(|line| {
            let is_problem = line.starts_with("error ") || line.starts_with("warning ");
            match line.rsplit_once(' ') {
                Some((start, _)) if is_problem => start.into(),
                _ => without_spaces(line),
            }
        })
        .collect();
    all.extend(outcome.design.map(|design| design.digest().to_string()));
    all.push(outcome.checked.about);
    all.extend(outcome.checked.inputs.iter().map(|own| format!("{own:?}")));
    all
}

/// Goes through the models with one new look for each seed. Returns how many change
pub fn run(files: &[PathBuf], seeds: Range<u64>) -> Result<usize> {
    let cases = read_all(files)?;
    if cases.is_empty() {
        bail!("there is no model in these files");
    }
    let (mut bad, mut broken, mut all) = (0, 0, 0);
    for seed in seeds {
        let mut random = Random::new(seed);
        let case = &cases[seed as usize % cases.len()];
        let text = respaced(&mut random, &case.text);
        all += 1;
        let Ok(once) = format(&Source::new("look.bcad", text.clone())) else {
            broken += 1;
            continue;
        };
        let twice = format(&Source::new("look.bcad", once.clone()));
        let problem = if twice.as_ref().ok() != Some(&once) {
            Some(format!(
                "a second time changes it to\n{}",
                twice.unwrap_or_else(|_| "nothing".into())
            ))
        } else if comments(&text) != comments(&once) {
            Some(format!(
                "its comments were {:?} and are {:?}",
                comments(&text),
                comments(&once)
            ))
        } else {
            let (before, after) = (meaning(&text), meaning(&once));
            (before != after).then(|| format!("it meant {before:?} and means {after:?}"))
        };
        if let Some(problem) = problem {
            bad += 1;
            println!(
                "{} with seed {seed}: {problem}\nfrom\n{text}\nto\n{once}",
                case.name
            );
        }
    }
    println!("{all} texts, {broken} of them cannot be read, {bad} bad");
    if broken * MOST_BROKEN > all {
        bail!("too many texts cannot be read, so this says little");
    }
    Ok(bad)
}
