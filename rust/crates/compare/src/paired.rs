//! Finds what belongs together on both sides by its name

use std::collections::BTreeMap;

use bloodcad_check::Settings;

use crate::asked::Sameness;
use crate::finding::{Finding, Value, What};

/// Two things of one name, or one without the other
pub(crate) enum Pair<T> {
    Both(T, T),
    First(T),
    Second(T),
}

/// Pairs things by their names, in the order of the first side. Of several with one name, the first belongs to the first
pub(crate) fn paired<'a, T>(
    first: &'a [T],
    second: &'a [T],
    name: impl Fn(&T) -> &str,
) -> Vec<(String, Pair<&'a T>)> {
    let mut waiting: BTreeMap<&str, Vec<&T>> = BTreeMap::new();
    for t in second.iter().rev() {
        waiting.entry(name(t)).or_default().push(t);
    }
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    let mut label = |own: &'a str| {
        let nth = seen.entry(own).or_default();
        *nth += 1;
        match nth {
            1 => own.to_owned(),
            n => format!("{own} ({n})"),
        }
    };
    // the closure borrows names from the slices, not from the pairs
    let name = |t: &'a T| -> &'a str { name(t) };
    let mut out = Vec::new();
    for t in first {
        let other = waiting.get_mut(name(t)).and_then(Vec::pop);
        out.push((
            label(name(t)),
            match other {
                Some(o) => Pair::Both(t, o),
                None => Pair::First(t),
            },
        ));
    }
    let left: Vec<&T> = waiting
        .into_values()
        .flat_map(|v| v.into_iter().rev())
        .collect();
    out.extend(left.into_iter().map(|t| (label(name(t)), Pair::Second(t))));
    out
}

/// The finding about something that only one side has
pub(crate) fn alone<T>(pair: &Pair<T>, asked: Sameness) -> Finding {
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
