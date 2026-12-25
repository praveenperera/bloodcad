//! Finds what belongs together on both sides by its name

use std::collections::{BTreeMap, VecDeque};

use feruscad_check::Settings;

use crate::asked::Sameness;
use crate::finding::{Finding, Value, What};

/// The places of two things of one name in their lists, or of one without the other
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pair {
    Both(usize, usize),
    First(usize),
    Second(usize),
}

/// Pairs things by their names, in the order of the first side. Of several with one name, the first belongs to the first
pub(crate) fn paired<A, B>(
    first: &[A],
    second: &[B],
    name: impl Fn(&A) -> &str,
    other: impl Fn(&B) -> &str,
) -> Vec<(String, Pair)> {
    let mut waiting: BTreeMap<&str, VecDeque<usize>> = BTreeMap::new();
    for (i, t) in second.iter().enumerate() {
        waiting.entry(other(t)).or_default().push_back(i);
    }
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let mut label = |own: &str| {
        let nth = seen.entry(own.to_owned()).or_default();
        *nth += 1;
        match nth {
            1 => own.to_owned(),
            n => format!("{own} ({n})"),
        }
    };
    let mut out = Vec::new();
    for (i, t) in first.iter().enumerate() {
        let found = waiting.get_mut(name(t)).and_then(VecDeque::pop_front);
        let pair = found.map_or(Pair::First(i), |k| Pair::Both(i, k));
        out.push((label(name(t)), pair));
    }
    for (own, left) in waiting {
        out.extend(left.into_iter().map(|k| (label(own), Pair::Second(k))));
    }
    out
}

/// The finding about something that only one side has
pub(crate) fn alone(pair: Pair, asked: Sameness) -> Finding {
    let there = || Value::Text("there".to_owned());
    let (first, second) = match pair {
        Pair::Both(..) => (there(), there()),
        Pair::First(_) => (there(), Value::Missing),
        Pair::Second(_) => (Value::Missing, there()),
    };
    Finding::same(What::There, first, second, asked)
}

/// Every setting that differs, or how many are the same when none does
pub(crate) fn settings(first: &Settings, second: &Settings, asked: Sameness) -> Vec<Finding> {
    let value = |of: &Settings, key: &str| match of.get(key) {
        Some(text) => Value::Text(text.clone()),
        None => Value::Missing,
    };
    let mut keys: Vec<&String> = first.keys().chain(second.keys()).collect();
    keys.sort();
    keys.dedup();
    let differs: Vec<Finding> = keys
        .iter()
        .filter(|&&k| first.get(k) != second.get(k))
        .map(|k| {
            Finding::same(What::Setting, value(first, k), value(second, k), asked)
                .with_key(k.as_str())
        })
        .collect();
    if !differs.is_empty() || keys.is_empty() {
        return differs;
    }
    let all = Value::Count(keys.len() as u64);
    vec![Finding::same(What::Setting, all.clone(), all, asked).with_key("all")]
}
