//! The parts of docs/ladder.md in the language, against the frozen results of the reference

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs, thread};

use bloodcad_check::Limits;
use bloodcad_compare::{Asked, AskedOfCases, Frozen, Limit, Sameness, Verdict, against};
use tempfile::TempDir;

/// The limits that the reference sets for its own ports, in crates/compare/README.md
fn asked() -> AskedOfCases {
    AskedOfCases {
        files: Asked {
            surface: Limit::Most(0.02),
            precision: "0.001".parse().expect("a precision"),
            bounds: Limit::Most(0.01),
            center: Limit::Most(0.01),
            volume: Limit::Most(0.1),
            area: Limit::Most(0.5),
            pose: Limit::Most(0.001),
            settings: Sameness::Same,
            faces: Sameness::Any,
            bytes: Sameness::Any,
        },
        angle: Limit::Most(0.001),
        reasons: Sameness::Any,
    }
}

/// Runs the command on a model, which must end well
fn run(name: &str, command: &mut Command) {
    let output = command.output().expect("the command runs");
    assert!(
        output.status.success(),
        "{name}: {}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Checks a model at both ends of its sizes
fn check(model: &Path, name: &str) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_bloodcad"));
    run(name, command.args(["check", "--ends"]).arg(model));
}

/// Builds a model and puts its parts where the comparison looks for them
fn export(model: &Path, name: &str, out: &Path) {
    let files = out.join("files").join(name);
    let mut command = Command::new(env!("CARGO_BIN_EXE_bloodcad"));
    run(
        name,
        command.args(["export", "--out"]).arg(&files).arg(model),
    );
    let placed = out.join("placed").join(name);
    fs::create_dir_all(&placed).expect("a folder");
    for entry in fs::read_dir(files.join("assembled")).expect("the parts in their places") {
        let entry = entry.expect("a part");
        fs::copy(entry.path(), placed.join(entry.file_name())).expect("a copy");
    }
}

#[test]
fn the_ladder_agrees_with_the_reference() {
    let rust = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut models = Vec::new();
    for entry in fs::read_dir(rust.join("models/ladder")).expect("the models") {
        let path = entry.expect("a model").path();
        let name = path.file_stem().expect("a name").to_string_lossy();
        models.push((name.into_owned(), path.clone()));
    }
    assert!(models.len() >= 31, "{models:?}");

    let out = TempDir::new().expect("a folder");
    thread::scope(|scope| {
        for (name, path) in &models {
            scope.spawn(|| check(path, name));
            scope.spawn(|| export(path, name, out.path()));
        }
    });

    let frozen = Frozen::read(&rust.join("reference/ladder.json")).expect("the frozen results");
    let is_here = |id: &str| models.iter().any(|(name, _)| name == id);
    let placed = out.path().join("placed");
    let all = against(&frozen, &placed, None, is_here, &asked(), &Limits::USUAL);
    let all = all.expect("an answer");
    assert_eq!(all.cases.len(), models.len());
    for case in &all.cases {
        let agrees = matches!(case.verdict(), Verdict::Agree { .. });
        assert!(agrees, "{}: {case:#?}", case.id);
    }
}
