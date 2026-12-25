//! The warnings of all sizes that were built, each told once with the sizes where it is worst

use std::fmt::Write as _;

use bloodcad::{Answer, Limits, Quantity};
use bloodcad_lang::json::Json;
use bloodcad_lang::without_noise;

use super::{EndBuild, answer_at, written};
use crate::show::counted;

/// What the sizes are called from which the others start
const AS_GIVEN: &str = "as given";

pub struct Warnings {
    all: Vec<Repeated>,
    /// The builds that came to a design
    judged: usize,
}

/// A warning with the sizes that have it
struct Repeated {
    /// As the first of these sizes has it, and the name of that size
    first: (Answer, String),
    /// The one farthest beyond its limit, if another one is worse than the first
    worst: Option<(Answer, String)>,
    /// How many sizes have it
    times: usize,
    /// The number of the last of these builds. One can have the same warning at two places
    last: usize,
}

impl Warnings {
    /// Starts with the sizes as given
    pub fn new(first: Vec<Answer>) -> Self {
        let mut own = Self {
            all: Vec::new(),
            judged: 0,
        };
        own.note(&first, AS_GIVEN);
        own
    }

    /// Takes what a build warns about. No build comes twice
    pub fn add(&mut self, build: &EndBuild) {
        if let Some(warned) = &build.warnings {
            self.note(warned, &written(&build.moved));
        }
    }

    fn note(&mut self, warned: &[Answer], sizes: &str) {
        self.judged += 1;
        for answer in warned {
            let same = |own: &&mut Repeated| is_same_warning(&own.first.0, answer);
            let Some(own) = self.all.iter_mut().find(same) else {
                self.all.push(Repeated {
                    first: (answer.clone(), sizes.into()),
                    worst: None,
                    times: 1,
                    last: self.judged,
                });
                continue;
            };
            if own.last != self.judged {
                own.times += 1;
                own.last = self.judged;
            }
            let (before, _) = own.worst.as_ref().unwrap_or(&own.first);
            if is_worse(answer, before) {
                own.worst = Some((answer.clone(), sizes.into()));
            }
        }
    }

    /// Each warning once, as it came first
    pub fn all(&self) -> impl Iterator<Item = &Answer> {
        self.all.iter().map(|own| &own.first.0)
    }

    /// Unique warnings that appeared only at range ends, not on the sizes as given
    pub fn new_at_ends(&self) -> usize {
        self.all
            .iter()
            .filter(|own| own.first.1 != AS_GIVEN)
            .count()
    }

    /// A line for each. One that only the sizes as given have stands in their report already
    pub fn text(&self, out: &mut String) {
        for own in &self.all {
            let (answer, sizes) = &own.first;
            let is_as_given = sizes == AS_GIVEN;
            if is_as_given && own.times == 1 {
                continue;
            }
            let _ = write!(
                out,
                "warns {} at {} of {} {}",
                answer.id(),
                own.times,
                self.judged,
                counted(self.judged, "size", "sizes")
            );
            if !is_as_given {
                let _ = write!(out, ", first with {sizes}");
            }
            if let Some((worst, sizes)) = &own.worst {
                let measured = worst.measured.map(told).unwrap_or_default();
                let limit = worst.limits.map(wanted).unwrap_or_default();
                let _ = write!(
                    out,
                    ", worst with {sizes}, where it is {measured} and should be {limit}"
                );
            }
            if is_as_given {
                out.push_str(", as above\n");
            } else {
                let _ = writeln!(out, ": {}", without_noise(&answer.text));
            }
        }
    }

    pub fn json(&self) -> Json {
        let all = self.all.iter().map(|own| {
            let (first, sizes) = &own.first;
            let worst = own.worst.as_ref().map(|(own, sizes)| (own, sizes));
            let (worst, at) = worst.unwrap_or((first, sizes));
            Json::Object(vec![
                ("id", first.id().into()),
                ("times", own.times.into()),
                ("of", self.judged.into()),
                ("first", answer_at(first, sizes)),
                ("worst", answer_at(worst, at)),
            ])
        });
        Json::List(all.collect())
    }
}

fn told(value: Quantity) -> String {
    without_noise(&value.to_string())
}

fn wanted(limits: Limits) -> String {
    match limits {
        Limits::AtLeast(low) => format!("at least {}", told(low)),
        Limits::AtMost(high) => format!("at most {}", told(high)),
        Limits::Between(low, high) => format!("from {} to {}", told(low), told(high)),
    }
}

/// Whether both warn about the same thing. The numbers and places in it change with nearly every size
pub fn is_same_warning(a: &Answer, b: &Answer) -> bool {
    let kind = |own: &Answer| own.measured.map(|own| own.dimension);
    a.subject == b.subject
        && a.parts == b.parts
        && kind(a) == kind(b)
        && first_words(&a.text) == first_words(&b.text)
}

/// The first sentence without its numbers. Those in a name, which has quotes around it, stay
fn first_words(text: &str) -> String {
    let sentence = text.split_once(". ").map_or(text, |(first, _)| first);
    let pieces = sentence.split('"').enumerate().map(|(at, piece)| {
        if at % 2 == 0 {
            without_numbers(piece)
        } else {
            piece.into()
        }
    });
    pieces.collect::<Vec<_>>().join("\"")
}

pub fn without_numbers(text: &str) -> String {
    let is_kept = |c: &char| !(c.is_ascii_digit() || matches!(c, '.' | '-'));
    text.chars().filter(is_kept).collect()
}

/// How far it is beyond its limit, which can change with the sizes too
fn excess(answer: &Answer) -> Option<f64> {
    let found = answer.measured?.value;
    let below = |low: Quantity| low.value - found;
    let above = |high: Quantity| found - high.value;
    Some(match answer.limits? {
        Limits::AtLeast(low) => below(low),
        Limits::AtMost(high) => above(high),
        Limits::Between(low, high) => below(low).max(above(high)),
    })
}

/// Whether it is farther beyond its limit, by more than files round a point
fn is_worse(a: &Answer, b: &Answer) -> bool {
    /// Points are kept in single precision, with about seven digits
    const NOISE: f64 = 1e-6;
    let (Some(own), Some(other)) = (excess(a), excess(b)) else {
        return false;
    };
    let size = a.measured.map_or(0.0, |own| own.value.abs());
    own - other > NOISE * size.max(own.abs())
}
