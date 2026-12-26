//! What the SDK advises works in the language too

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::time::Duration;

use feruscad::{Budget, FaultCode, Point3, Solid, mm};
use feruscad_lang::{calls, hint_of, said_here};

/// Names in advice about steps that the language does not have yet, or in a panic about the engine itself
const NOT_REACHED: [&str; 9] = [
    "solid()",
    "faces_colored",
    "new",
    "with_touching",
    "PlayFrame::World",
    "PartPlay::group_along",
    "PartPlay::group_around",
    "with_group",
    "without_group",
];

fn sources(folder: &Path, found: &mut Vec<(String, String)>) {
    for entry in fs::read_dir(folder).expect("the folder of the SDK") {
        let path = entry.expect("an entry").path();
        let name = path.display().to_string();
        if path.is_dir() {
            sources(&path, found);
        } else if !name.contains("tests") {
            found.push((name, fs::read_to_string(&path).expect("a source")));
        }
    }
}

/// The names between backticks in the texts of a line, not in its comment
fn names(line: &str) -> Vec<String> {
    if line.trim_start().starts_with("//") {
        return Vec::new();
    }
    let texts = line.split('"').skip(1).step_by(2);
    texts
        .flat_map(|text| {
            let text = said_here(text);
            let names = text.split('`').skip(1).step_by(2);
            names.map(str::to_string).collect::<Vec<_>>()
        })
        .collect()
}

#[test]
fn every_name_in_a_hint_of_the_sdk_works_here() {
    let mut known = BTreeSet::new();
    for call in calls(None) {
        let words = call
            .signature
            .split(|letter: char| !letter.is_alphanumeric() && letter != '_');
        known.extend(words.map(str::to_string));
    }
    known.extend(["anew", "seconds"].map(str::to_string));

    let mut files = Vec::new();
    let sdk = Path::new(env!("CARGO_MANIFEST_DIR")).join("../feruscad/src");
    sources(&sdk, &mut files);
    let mut seen = 0;
    let mut wrong = Vec::new();
    for (file, text) in &files {
        for name in text.lines().flat_map(names) {
            if name.contains('{') || NOT_REACHED.contains(&&*name) {
                continue;
            }
            seen += 1;
            // what stands behind `::` is Rust, and a case of an enum begins with a point
            let word = name
                .split_once(": ")
                .filter(|(argument, _)| !argument.contains('('))
                .map_or(&*name, |(argument, value)| {
                    assert!(known.contains(argument), "{file}: `{name}`");
                    value
                })
                .trim_start_matches("--")
                .split('(')
                .next()
                .unwrap_or_default();
            let is_case = word.starts_with('.');
            let word = word.trim_start_matches('.');
            let is_right = known.contains(word)
                && is_case == word.starts_with(|letter: char| letter.is_uppercase());
            if !is_right {
                wrong.push(format!("{file}: `{name}`"));
            }
        }
    }
    assert!(seen > 20, "only {seen} names were found");
    assert!(
        wrong.is_empty(),
        "say in `hint.rs` what these are here:\n{}",
        wrong.join("\n")
    );
}

#[test]
fn a_run_without_time_names_the_option_that_gives_it_more() {
    let none = Budget::new().time(Duration::ZERO);
    let late = none.run(|| Solid::block(mm(1.0), mm(1.0), mm(1.0), Point3::ORIGIN));
    let fault = late.expect_err("there is no time");
    assert_eq!(fault.code, FaultCode::OverBudget);
    assert_eq!(
        hint_of(&fault).as_deref(),
        Some("give the run more time with `--seconds`, up to 3600, or make the model simpler")
    );
}
