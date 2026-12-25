//! Every call that the product offers, with its values in all the ways that a program could write them
//!
//! The values are parameters of a function that nobody calls. So the types are all that matters, and nothing runs

use std::collections::BTreeSet;

use crate::answer::Case;
use crate::host::LIST;
use crate::sources::Found;

/// A call as the list has it: its name, what it takes, and what it gives
struct Listed<'a> {
    name: &'a str,
    params: Vec<(&'a str, &'a str)>,
    gives: &'a str,
}

/// The parts of a text between commas that stand in no brackets
fn parts(text: &str) -> Vec<&str> {
    let (mut all, mut open, mut start) = (Vec::new(), 0, 0);
    for (at, own) in text.char_indices() {
        match own {
            '(' | '<' => open += 1,
            ')' | '>' => open -= 1,
            ',' if open == 0 => {
                all.push(text[start..at].trim());
                start = at + 1;
            }
            _ => {}
        }
    }
    all.push(text[start..].trim());
    all.retain(|own| !own.is_empty());
    all
}

fn listed(line: &str) -> Option<Listed<'_>> {
    let (name, rest) = line.split_once('(')?;
    let (inside, gives) = match rest.rsplit_once(") -> ") {
        Some(own) => own,
        None => (rest.strip_suffix(')')?, name.split_once('.')?.0),
    };
    let params = parts(inside).into_iter().map(|own| own.split_once(": "));
    Some(Listed {
        name,
        params: params.collect::<Option<Vec<_>>>()?,
        gives,
    })
}

/// The type without the `Option` around it
fn inner(ty: &str) -> &str {
    let own = ty.strip_prefix("Option<");
    own.and_then(|own| own.strip_suffix('>')).unwrap_or(ty)
}

/// The type of a value for a parameter. One of the types that `Q` and `T` stand for
fn given(ty: &str) -> String {
    let own = inner(ty).replace("Q^2", "Area").replace("Q^3", "Volume");
    match own.as_str() {
        "Q" => "Length".into(),
        "T" => "Int".into(),
        _ => own.replace("<Q>", "<Length>").replace("<T>", "<Int>"),
    }
}

/// All programs about one call
fn about(own: &Listed<'_>) -> Vec<(String, String)> {
    let count = own.params.len();
    let named = |at: usize| format!("{}: v{at}", own.params[at].0);
    let plain = |at: usize| format!("v{at}");
    let whole = |values: Vec<String>| format!("{}({})", own.name, values.join(", "));
    let must: Vec<usize> = (0..count)
        .filter(|at| !own.params[*at].1.starts_with("Option<"))
        .collect();
    let mut all = vec![
        ("named".to_string(), whole((0..count).map(named).collect())),
        (
            "without names".into(),
            whole((0..count).map(plain).collect()),
        ),
        (
            "in reverse".into(),
            whole((0..count).rev().map(plain).collect()),
        ),
        (
            "what it needs".into(),
            whole(must.iter().map(|at| plain(*at)).collect()),
        ),
    ];
    for at in 0..count {
        let others = (0..count).filter(|own| *own != at);
        let mut values: Vec<String> = others.clone().map(named).collect();
        all.push((format!("without {at}"), whole(values.clone())));
        values.push(plain(at));
        all.push((format!("{at} without its name"), whole(values)));
        let mut values: Vec<String> = must
            .iter()
            .filter(|own| **own != at)
            .map(|own| named(*own))
            .collect();
        values.insert(0, plain(at));
        all.push((format!("{at} first"), whole(values)));
    }
    if count > 0 && !own.name.contains('.') {
        let behind = |values: Vec<String>| format!("v0.{}({})", own.name, values.join(", "));
        all.push((
            "behind a dot".into(),
            behind((1..count).map(plain).collect()),
        ));
        all.push((
            "behind a dot, named".into(),
            behind((1..count).map(named).collect()),
        ));
        for at in 1..count {
            all.push((format!("behind a dot, only {at}"), behind(vec![plain(at)])));
        }
        all.push(("a field".into(), format!("v0.{}", own.name)));
    }
    all
}

/// A function that makes the call and drops what it gives, and one that ends in it
fn program(own: &Listed<'_>, call: &str) -> Case {
    let params: Vec<String> = (0..own.params.len())
        .map(|at| format!("v{at}: {}", given(own.params[at].1)))
        .collect();
    let params = params.join(", ");
    let gives = given(own.gives);
    let text = format!(
        "//! An example\n\nfn take({params}) -> Int {{\n    let _made = {call}\n    1\n}}\n\nfn give({params}) -> {gives} {{\n    {call}\n}}\n\nfn build() -> Result<Design> {{\n    design(parts: [])\n}}\n"
    );
    Case {
        text,
        ..Case::default()
    }
}

/// The programs for all calls of the list
pub fn all() -> Vec<Found> {
    let mut all = Vec::new();
    for own in LIST.lines().filter_map(listed) {
        for (kind, call) in about(&own) {
            all.push(Found {
                name: format!("{} {kind}", own.name),
                case: program(&own, &call),
            });
        }
    }
    all
}

/// One value without its name, and all others with theirs: the call line from `calls.txt`, parameter index and parameter name
pub fn nameless() -> Vec<(String, Case)> {
    let mut all = Vec::new();
    for line in LIST.lines() {
        let Some(own) = listed(line) else {
            continue;
        };
        for (at, (name, _)) in own.params.iter().enumerate() {
            let kind = format!("{at} without its name");
            let calls = about(&own).into_iter().filter(|own| own.0 == kind);
            for (_, call) in calls {
                let what = format!("{line} :: {at} {name}");
                all.push((what, program(&own, &call)));
            }
        }
    }
    all
}
/// Which parameters of the call in a line of the list always need their names
pub fn by_name(line: &str, names: &BTreeSet<&str>) -> Vec<bool> {
    let Some(own) = listed(line) else {
        return Vec::new();
    };
    own.params
        .iter()
        .enumerate()
        .map(|(at, (name, _))| names.contains(format!("{line} :: {at} {name}").as_str()))
        .collect()
}
