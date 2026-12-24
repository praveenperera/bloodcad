//! The parts of docs/ladder.md in the language, against the frozen results of the reference

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs, thread};

use bloodcad_check::Limits;
use bloodcad_compare::{
    Asked, AskedOfCases, CaseAnswer, Finding, Frozen, Held, Limit, Sameness, Subject, Value,
    Verdict, What, against,
};
use tempfile::TempDir;

/// The limits that the reference sets for its own ports, in crates/compare/README.md
fn asked() -> AskedOfCases {
    AskedOfCases {
        files: Asked {
            surface: Limit::Most(0.02),
            precision: "0.001".parse().expect("a precision"),
            bounds: Limit::Most(BOUNDS),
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

/// How far a side of a box may be from the reference, in mm
const BOUNDS: f64 = 0.01;

/// The top of a body whose exact height follows from the words of the request, where the facets of
/// the reference leave out more than they may differ by
///
/// It has to be exact within 0.001 mm, and within 0.02 mm of the reference. Every other number
/// keeps its usual limit
struct ExactTop {
    case: &'static str,
    body: &'static str,
    height: fn() -> f64,
}

const EXACT_TOPS: [ExactTop; 1] = [ExactTop {
    case: "bike-fender",
    body: "front",
    // the tongue ends at 76 degrees. It is the inner 1.1 mm of a wall of 2.4 mm, whose outer radius
    // grows from 26 mm at 42 degrees to 34 mm at 138 degrees, around a middle that is 330 mm from
    // the axle. The facets of the reference end 0.0115 mm lower
    height: || {
        let outer = 26.0 + 8.0 * (76.0 - 42.0) / (138.0 - 42.0);
        (330.0 + outer - (2.4 - 1.1)) * 76.0_f64.to_radians().sin()
    },
}];

impl ExactTop {
    /// Whether a box is right in this height, and in all other sides by the usual limit
    fn holds(&self, bounds: &Finding) -> bool {
        let Some([Value::Box(reference), Value::Box(own)]) = &bounds.sides else {
            return false;
        };
        let ([low, high], [own_low, own_high]) = (reference, own);
        let others = [
            own_low.x - low.x,
            own_low.y - low.y,
            own_low.z - low.z,
            own_high.x - high.x,
            own_high.y - high.y,
        ];
        others.iter().all(|by| by.abs() <= BOUNDS)
            && (own_high.z - high.z).abs() <= 0.02
            && (own_high.z - (self.height)()).abs() <= 0.001
    }
}

/// Judges the exact tops of a case by their own limits
fn with_exact_tops(mut case: CaseAnswer) -> CaseAnswer {
    for top in EXACT_TOPS.iter().filter(|top| top.case == case.id) {
        let mut found = 0;
        for group in &mut case.groups {
            if !matches!(&group.about, Subject::Body { body, .. } if body == top.body) {
                continue;
            }
            for bounds in &mut group.findings {
                if bounds.what == What::Bounds {
                    found += 1;
                    let holds = top.holds(bounds);
                    bounds.held = if holds { Held::Holds } else { Held::Fails };
                }
            }
        }
        assert_eq!(found, 1, "{} has one box of {}", top.case, top.body);
    }
    case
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
    assert!(models.len() >= 34, "{models:?}");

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
    for case in all.cases.into_iter().map(with_exact_tops) {
        let agrees = matches!(case.verdict(), Verdict::Agree { .. });
        assert!(agrees, "{}: {case:#?}", case.id);
    }
}
