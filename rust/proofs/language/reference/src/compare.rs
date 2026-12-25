//! Puts two answers beside each other

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::io::{BufReader, BufWriter, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::OnceLock;

use crate::answer::{Answer, Case, Problem};
use crate::host::LIST;
use crate::lexer::{Word, words};
use crate::run::{Reach, Told, measure, number};
use crate::shapes::Verdict;
use crate::show;

/// How far a corner of a shape may lie from its formula, in mm
const CORNER: f64 = 1e-6;

/// The codes for a text that is no program
const UNREADABLE: [&str; 5] = [
    "unexpected_token",
    "foreign_syntax",
    "unclosed",
    "bad_character",
    "bad_text_literal",
];

/// The codes for a value that does not go where it stands
const MISMATCHES: [&str; 10] = [
    "type_mismatch",
    "unit_mismatch",
    "missing_unit",
    "cannot_infer",
    "ignored_failure",
    "unused_value",
    "missing_value",
    "missing_argument",
    "unnamed_argument",
    "unknown_type",
];

/// Up to here brackets inside of each other are fine for the product: it refuses about 40 blocks and 80 of the others
const DEEP: usize = 25;

/// Up to here signs in one line are fine. It refuses 79 in front of a value, and 400 between values
const LONG: usize = 70;

/// What two answers differ in. The order is that of the checks, so the first one found is the one that is told
#[derive(Clone, Debug, PartialEq)]
pub struct Difference {
    /// A word for the kind, by which a program is made smaller
    pub kind: &'static str,
    /// What this evaluator says
    pub here: String,
    /// What the product says
    pub there: String,
}

impl fmt::Display for Difference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let holes = |own: &str| own.replace(show::HOLE, "?");
        write!(
            f,
            "{}\n    second evaluator: {}\n    product:          {}",
            self.kind,
            holes(&self.here),
            holes(&self.there)
        )
    }
}

/// The product in a process of its own, so that a crash of it ends nothing here
pub struct Product {
    child: Child,
    to: BufWriter<ChildStdin>,
    from: BufReader<ChildStdout>,
}

impl Product {
    /// Starts it
    pub fn start(program: &Path) -> std::io::Result<Self> {
        let mut child = Command::new(program)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let lost = || std::io::Error::other("the product has no pipes");
        let to = child.stdin.take().ok_or_else(lost)?;
        let from = child.stdout.take().ok_or_else(lost)?;
        Ok(Self {
            child,
            to: BufWriter::new(to),
            from: BufReader::new(from),
        })
    }

    /// Its answer
    pub fn ask(&mut self, case: &Case) -> std::io::Result<Answer> {
        self.to.write_all(case.write().as_bytes())?;
        self.to.flush()?;
        Answer::read(&mut self.from)
    }
}

impl Drop for Product {
    fn drop(&mut self) {
        // it ends with its input. A process that is gone already is as good
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn line_of(own: Option<&Problem>, text: &str) -> String {
    let Some(own) = own else {
        return "no error".into();
    };
    let place = match &own.size {
        Some(size) => format!("size {size}"),
        None => format!("`{}`", text.get(own.start..own.end).unwrap_or("?")),
    };
    let why = &own.message;
    format!(
        "{} at {place} ({}..{}): {why}",
        own.code, own.start, own.end
    )
}

/// The first thing in which the product says something else, if there is one
pub fn compare(case: &Case, own: &Told, other: &Answer) -> Option<Difference> {
    let text = &case.text;
    let there = other.first_error();
    let differs = |kind, here: String, there: String| Some(Difference { kind, here, there });
    if let Some(crash) = there.filter(|own| own.code == "panic") {
        return differs("crash", "no crash".into(), line_of(Some(crash), text));
    }

    // what it printed, as far as both of them got
    let shared = own.answer.log.iter().zip(&other.log).enumerate();
    for (at, (here, there)) in shared {
        let same_text = match own.log_pieces.get(at) {
            Some(pieces) => show::matches_pieces(pieces, &there.2),
            None => show::is_same(&here.2, &there.2),
        };
        if (here.0, here.1) != (there.0, there.1) || !same_text {
            return differs("log", here.2.clone(), there.2.clone());
        }
    }
    let here = own.answer.first_error();
    // what a text that nobody can read is called, and which sign of it gets the blame, is a matter of taste
    let is_unreadable = |own: Option<&Problem>| {
        own.is_some_and(|own| UNREADABLE.contains(&own.code.as_str()) && own.size.is_none())
    };
    if is_unreadable(here) && is_unreadable(there) {
        return None;
    }
    // how deep a text may go is told nowhere, so only an error at a shallow place counts
    if there.is_some_and(|own| own.code == "too_deep")
        && here.is_none_or(|own| own.code != "too_deep")
        && is_deep(text)
    {
        return None;
    }
    let (count, others) = (own.answer.log.len(), other.log.len());
    // a call that this evaluator cannot work out may have ended the run with a runtime fault there
    let is_open = own.runs
        && there.is_some_and(|own_place| {
            let span = (own_place.start, own_place.end);
            (own.open.contains(&span) && is_geometry_fault(&own_place.code))
                || (own.open_checks.contains(&span)
                    && matches!(own_place.code.as_str(), "refused" | "unanswered_check"))
        });
    // the driver has no folder, so a file declared by an input of the model is not there
    let no_file =
        own.runs && own.has_file_input && there.is_some_and(|own| own.code == "missing_file");
    if is_open || no_file {
        return None;
    }
    if own.reach == Reach::Stopped && there.is_none_or(|own| is_runtime_error(&own.code)) {
        let reached = others >= count;
        return if reached {
            None
        } else {
            differs("log", format!("{count} lines"), format!("{others} lines"))
        };
    }

    let place = |own: Option<&Problem>| {
        own.map(|own| match &own.size {
            // the size that the caller wrote is the place, wherever the product points in the text
            Some(size) => (own.code.clone(), 0, 0, Some(size.clone())),
            None => (own.code.clone(), own.start, own.end, None),
        })
    };
    let (own_place, other_place) = (place(here), place(there));
    if let (Some(here), Some(there)) = (here, there)
        && !own.runs
        && count == 0
        && others == 0
        && own_place != other_place
        && is_same_mistake(here, there, &own.answer, other)
    {
        return differs(
            "order",
            line_of(Some(here), text),
            line_of(Some(there), text),
        );
    }
    let both_deep = [here, there]
        .iter()
        .all(|own| own.is_some_and(|own| own.code == "too_deep"));
    if own_place != other_place && !both_deep {
        let kind = match (&own_place, &other_place) {
            (None, _) => "refused",
            (_, None) => "accepted",
            (Some(own), Some(other)) if own.0 == other.0 => "place",
            _ => "reason",
        };
        return differs(kind, line_of(here, text), line_of(there, text));
    }
    if count != others {
        return differs("log", format!("{count} lines"), format!("{others} lines"));
    }
    if own.answer.made != other.made {
        return differs("made", own.answer.made.to_string(), other.made.to_string());
    }
    let warnings = |own: &Answer| {
        let own = own.problems.iter().filter(|own| !own.error);
        let mut all: Vec<_> = own
            .map(|own| (own.start, own.end, own.code.clone()))
            .collect();
        all.sort();
        all
    };
    // a program with errors is not looked at to its end
    let is_refused = here.is_some() && !own.runs;
    let (here, there) = (warnings(&own.answer), warnings(other));
    if here != there && !is_refused {
        return differs("warnings", format!("{here:?}"), format!("{there:?}"));
    }

    if let Some((here, there)) = misread(own, other) {
        return differs("written", here, there);
    }

    if !own.answer.parts.is_empty() {
        for (at, here) in own.answer.parts.iter().enumerate() {
            let Some(there) = other.parts.get(at) else {
                return differs("parts", here.name.clone(), "no part".into());
            };
            let ends = here.bounds.iter().zip(there.bounds).enumerate();
            let far = |(at, (own, other)): (usize, (&f64, f64))| {
                if !other.is_finite() {
                    return true;
                }
                if !own.is_finite() {
                    return false;
                }
                // how far it lies inside of the box
                let inside = if at < 3 { other - own } else { own - other };
                inside < -CORNER || inside > CORNER + here.room
            };
            let volumes = (there.volume.0, there.volume.1);
            let room = here.volume.1.abs() * 1e-6;
            if here.name != there.name
                || ends.into_iter().any(far)
                || !volumes.0.is_finite()
                || !volumes.1.is_finite()
                || volumes.0 < here.volume.0 - room
                || volumes.1 > here.volume.1 + room
            {
                return differs("parts", format!("{here:?}"), format!("{there:?}"));
            }
        }
        if own.answer.parts.len() != other.parts.len() {
            return differs("parts", "all of them".into(), "more".into());
        }
    }
    if case.counted && other.made && own.answer.made && !own.rough {
        let there = [other.used.steps, other.used.elements, other.used.letters];
        if own.used.map(Some) != there {
            return differs(
                "used",
                format!("{:?}", own.used),
                format!("{:?}", there.map(Option::unwrap_or_default)),
            );
        }
    }
    if case.judged && other.made {
        // the answers to the model itself stand behind those that every design gets, in the order of the list
        let from = other.asked.len().saturating_sub(own.asked.len());
        for (at, (id, verdict)) in own.asked.iter().enumerate() {
            let there = other.asked[from..].get(at).map_or("nothing", |own| own);
            let (word, name) = there.split_once(' ').unwrap_or((there, ""));
            let is_same = name == *id
                && match verdict {
                    Verdict::Holds => word == "holds",
                    Verdict::Fails => word == "fails",
                    Verdict::Open => true,
                };
            if !is_same {
                return differs("asked", format!("{verdict:?} {id}"), there.into());
            }
        }
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for line in &other.asked {
            let id = line.split_once(' ').map_or("", |own| own.1);
            *counts.entry(id).or_default() += 1;
        }
        let mut own_counts: BTreeMap<&str, usize> = BTreeMap::new();
        for (id, _) in &own.asked {
            *own_counts.entry(id.as_str()).or_default() += 1;
        }
        let mut known_volume_dup = false;
        for (id, count) in counts {
            if count > 1 {
                // `volume_at_most` and `volume_at_least` on the same part share `volume:<part>`
                let expected =
                    id.starts_with("volume:") && own_counts.get(id).copied() == Some(count);
                if expected {
                    known_volume_dup = true;
                } else {
                    return differs(
                        "asked",
                        format!("one answer for {id}"),
                        format!("{count} answers for {id}"),
                    );
                }
            }
        }
        if known_volume_dup {
            return differs("known", "two answers with one ID".into(), String::new());
        }
    }
    None
}

/// A size that the product writes for a caller, if it would come back as another one than the program has
fn misread(own: &Told, other: &Answer) -> Option<(String, String)> {
    for own in &own.inputs {
        let texts: Vec<_> = other
            .written
            .iter()
            .filter(|text| text.name == own.name)
            .collect();
        if texts.is_empty() {
            continue;
        }
        let (low, high) = own.range.unzip();
        let mut end_at = 0_usize;
        for text in texts {
            let wanted = match text.which.as_str() {
                "default" => Some(own.default),
                "low" => low,
                "high" => high,
                "end" => {
                    let which = match end_at {
                        0 => low,
                        1 => high,
                        _ => None,
                    };
                    end_at += 1;
                    which
                }
                _ => None,
            };
            let read = number(&text.text, &own.ty);
            let read = read.ok().and_then(|own| measure(&own));
            if read.map(f64::to_bits) != wanted.map(f64::to_bits) {
                let line = |size: Option<f64>| format!("{} {}: {size:?}", own.name, text.which);
                return Some((line(wanted), format!("{}, that is {read:?}", text.text)));
            }
        }
        let expected_ends = if own.range.is_some() { 2 } else { 0 };
        if end_at != expected_ends {
            return Some((
                format!("{} ends: {expected_ends}", own.name),
                format!("{end_at}"),
            ));
        }
    }
    None
}

/// Whether two first errors speak of one mistake. Multi-mistake reordering on readable programs requires both sides to
/// report more than one error and mutually contain each other's first mistake; standalone span-nesting and neighbor
/// relaxations apply only when a program has an unreadable-text error
fn is_same_mistake(here: &Problem, there: &Problem, own: &Answer, other: &Answer) -> bool {
    if here.size.is_some() || there.size.is_some() {
        return false;
    }
    let place = |own: &Problem| (own.start, own.end);
    let has_no_place = |own: &Problem, of: &Problem| {
        own.code == of.code
            && match own.code.as_str() {
                "recursion" => true,
                "unnamed_argument" => own.start < of.end && of.start < own.end,
                _ => false,
            }
    };
    let exact = |own: &Problem, of: &Problem| {
        (own.code == of.code && place(own) == place(of)) || has_no_place(own, of)
    };
    if has_no_place(here, there) {
        return true;
    }
    let ours: Vec<&Problem> = own.problems.iter().filter(|own| own.error).collect();
    let errors: Vec<&Problem> = other.problems.iter().filter(|own| own.error).collect();
    // genuine multi-mistake reordering: each side's first error is also reported by the other
    if errors.iter().any(|of| exact(here, of)) && ours.iter().any(|of| exact(of, there)) {
        return true;
    }
    let is_unreadable = |own: &Problem| UNREADABLE.contains(&own.code.as_str());
    let has_unreadable =
        ours.iter().any(|own| is_unreadable(own)) || errors.iter().any(|own| is_unreadable(own));
    if is_unreadable(here) && errors.iter().any(|own| is_unreadable(own))
        || is_unreadable(there) && ours.iter().any(|own| is_unreadable(own))
    {
        return true;
    }
    let holds = |own: &Problem, of: &Problem| own.start <= of.start && of.end <= own.end;
    let is_near = |own: &Problem, of: &Problem| {
        exact(own, of)
            || (place(own) != place(of)
                && (holds(own, of) || holds(of, own))
                && [own, of]
                    .iter()
                    .all(|own| MISMATCHES.contains(&own.code.as_str())))
    };
    let is_word = |own: &Problem| {
        own.code.starts_with("unknown_")
            || ["unexpected_token", "missing_unit"].contains(&own.code.as_str())
    };
    let is_neighbor = is_word(here)
        && is_word(there)
        && here.start <= there.end + 1
        && there.start <= here.end + 1
        && place(here) != place(there);
    if has_unreadable {
        return is_neighbor || is_near(here, there);
    }
    // readable programs require both sides to have multiple errors and mutually contain a distinct match
    if ours.len() <= 1 || errors.len() <= 1 {
        return false;
    }
    let has_other_near = |target: &Problem, list: &[&Problem], skip: &Problem| {
        list.iter()
            .any(|of| !std::ptr::eq(*of, skip) && is_near(target, of))
    };
    has_other_near(here, &errors, there) && has_other_near(there, &ours, here)
}

/// Runtime fault codes that a geometry call of the product can raise
fn is_geometry_fault(code: &str) -> bool {
    if code == "geometry" {
        return true;
    }
    if code == "refused" {
        return false;
    }
    fault_codes().contains(code)
}

/// Any error code that can happen during execution rather than static checking
fn is_runtime_error(code: &str) -> bool {
    const RUNTIME: [&str; 12] = [
        "not_finite",
        "whole_too_large",
        "bad_index",
        "nothing_between",
        "unanswered_check",
        "lost_requirement",
        "refused",
        "too_many_steps",
        "list_too_long",
        "text_too_long",
        "too_much_memory",
        "geometry",
    ];
    RUNTIME.contains(&code) || fault_codes().contains(code)
}

fn fault_codes() -> &'static BTreeSet<String> {
    static CODES: OnceLock<BTreeSet<String>> = OnceLock::new();
    CODES.get_or_init(|| {
        LIST.lines()
            .filter_map(|line| line.strip_prefix("FaultCode."))
            .map(snake_case)
            .collect()
    })
}

fn snake_case(name: &str) -> String {
    let mut out = String::new();
    for letter in name.chars() {
        if letter.is_uppercase() && !out.is_empty() {
            out.push('_');
        }
        out.extend(letter.to_lowercase());
    }
    out
}

/// Whether brackets, signs or steps lie so deep in each other that the product may refuse to follow
fn is_deep(text: &str) -> bool {
    let (mut open, mut deepest, mut chain) = (0_usize, 0, 0_usize);
    let mut longest = 0;
    for own in words(text).unwrap_or_default() {
        match own.word {
            Word::Sign("(" | "[" | "{") => open += 1,
            Word::Sign(")" | "]" | "}") => open = open.saturating_sub(1),
            Word::Sign("," | "=") => chain = 0,
            Word::Sign(_) => chain += 1,
            _ => {}
        }
        deepest = deepest.max(open);
        longest = longest.max(chain);
    }
    deepest > DEEP || longest > LONG
}
