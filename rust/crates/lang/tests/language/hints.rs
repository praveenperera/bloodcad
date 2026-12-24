//! What the SDK advises works in the language too

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use bloodcad_lang::{calls, said_here};

/// Names in advice about steps that the language does not have yet, or in a panic about the engine itself
const NOT_REACHED: [&str; 8] = [
    "voxel_repaired",
    "close_holes",
    "cut_at",
    "allow_doubt",
    "simplified",
    "solid()",
    "faces_colored",
    "new",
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
    known.insert("anew".into());

    let mut files = Vec::new();
    let sdk = Path::new(env!("CARGO_MANIFEST_DIR")).join("../bloodcad/src");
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
