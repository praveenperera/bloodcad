//! The answers of a report, of which no two have the same name

use std::cmp::Ordering;
use std::collections::HashMap;
use std::ops::Deref;

use feruscad_kernel::V3;

use crate::report::{Answer, Group, Limits, Verdict};
use crate::text::{place_text, point_text};

/// All answers of a report. No two of them have the same [`Answer::id`]
///
/// A check can find several things about one question, as with a part whose loose bodies are too
/// close in two places. Those become one answer, with the verdict, the number and the place of the
/// worst one, and its text tells every other one that does not hold or is a warning. So an exception
/// is always for the whole question, and a new body or place moves none onto something that nobody has
/// seen
///
/// It reads like a slice
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answers(Vec<Answer>);

impl Answers {
    /// The only way to get any. Those about one question become one, where the first of them was.
    /// They come in the order of every report, whichever check gave them first, and in one group they
    /// stay as they are
    pub(crate) fn gather(found: impl IntoIterator<Item = Answer>) -> Self {
        let mut places: HashMap<String, usize> = HashMap::new();
        let mut questions: Vec<Vec<Answer>> = Vec::new();
        for answer in found {
            let next = questions.len();
            let place = *places.entry(answer.id()).or_insert(next);
            if place == next {
                questions.push(Vec::new());
            }
            questions[place].push(answer);
        }
        let mut all: Vec<Answer> = questions.into_iter().filter_map(as_one).collect();
        all.sort_by_key(|a| Group::of(a.subject));
        Self(all)
    }
}

impl Deref for Answers {
    type Target = [Answer];

    fn deref(&self) -> &[Answer] {
        &self.0
    }
}

impl<'a> IntoIterator for &'a Answers {
    type Item = &'a Answer;
    type IntoIter = std::slice::Iter<'a, Answer>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl IntoIterator for Answers {
    type Item = Answer;
    type IntoIter = std::vec::IntoIter<Answer>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

/// One answer for all that was found about a question. None for nothing
fn as_one(mut found: Vec<Answer>) -> Option<Answer> {
    // those that are equally bad stay in their order
    found.sort_by(|a, b| badness(b, a));
    let mut found = found.into_iter();
    let mut worst = found.next()?;
    let limits = worst.limits;
    let mut told = vec![beside(&worst, limits)];
    for other in found {
        if let (Verdict::Holds(own), Verdict::Holds(beside)) = (worst.verdict, other.verdict) {
            worst.verdict = Verdict::Holds(own.min(beside));
        }
        if other.verdict.is_open() || other.verdict == Verdict::Skipped || other.is_warning {
            let text = beside(&other, limits);
            if !told.contains(&text) {
                worst.text = format!("{}. Also, {text}", worst.text.trim_end_matches('.'));
                told.push(text);
            }
        }
        worst.is_warning |= other.is_warning;
        for assumption in other.assumptions {
            if !worst.assumptions.contains(&assumption) {
                worst.assumptions.push(assumption);
            }
        }
    }
    Some(worst)
}

/// Which of two answers to one question is worse, as the greater one
fn badness(a: &Answer, b: &Answer) -> Ordering {
    let rank = |a: &Answer| match (a.verdict, a.is_warning) {
        (Verdict::Fails(_), _) => 5,
        (Verdict::NotClear, _) => 4,
        (Verdict::NotSupported, _) => 3,
        (Verdict::Skipped, _) => 2,
        (Verdict::Holds(_), true) => 1,
        (Verdict::Holds(_), false) => 0,
    };
    rank(a)
        .cmp(&rank(b))
        .then_with(|| lack(a).total_cmp(&lack(b)))
}

/// How far a number is out of its limits, below zero for one within. One that is missing tells the
/// least
fn lack(a: &Answer) -> f64 {
    let (Some(found), Some(limits)) = (a.measured, a.limits) else {
        return f64::NEG_INFINITY;
    };
    match limits {
        Limits::AtLeast(least) => least.value - found.value,
        Limits::AtMost(most) => found.value - most.value,
        Limits::Between(least, most) => (least.value - found.value).max(found.value - most.value),
    }
}

/// What an answer says in the text of another one to the same question, which has no room for a second
/// number, limit or place. Limits that both have are not said again
fn beside(a: &Answer, known: Option<Limits>) -> String {
    let limits = a.limits.filter(|own| Some(*own) != known);
    let mut text = String::new();
    if let Some(found) = a.measured {
        text += &format!("{found} ");
    }
    if let Some(limits) = limits {
        text += &format!("({limits}) ");
    }
    text += a.text.trim_end_matches('.');
    if let Some(place) = a.place.map(V3::from)
        && ![place_text(place), point_text(place)]
            .iter()
            .any(|p| a.text.contains(p))
    {
        text += &format!(", at {}", place_text(place));
    }
    text
}

#[cfg(test)]
mod tests;
