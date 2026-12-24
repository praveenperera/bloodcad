//! The parts of docs/ladder.md in the language, against the frozen results of the reference

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs, thread};

use bloodcad_check::{Limits, Point};
use bloodcad_compare::{
    Asked, AskedOfCases, CaseAnswer, Finding, Frozen, Held, Limit, Outcome, Sameness, Subject,
    Value, Verdict, What, against,
};
use tempfile::TempDir;

/// The limits that the reference sets for its own ports, in crates/compare/README.md
fn asked() -> AskedOfCases {
    AskedOfCases {
        files: Asked {
            surface: Limit::Most(0.02),
            precision: "0.001".parse().expect("a precision"),
            bounds: Limit::Most(USUAL),
            center: Limit::Most(USUAL),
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

/// How far a side of a box or a middle may be from the reference, in mm
const USUAL: f64 = 0.01;

/// How far a part may be from an exact value, in mm
const EXACT: f64 = 0.003;
/// How far such a value may be from the reference, in mm
const COARSE: f64 = 0.02;

/// A value that follows from the words of the request, where the reference leaves out more than it
/// may differ by
///
/// The part has to have it within [`EXACT`]. Every other number keeps its usual limit
struct Exact {
    case: &'static str,
    body: &'static str,
    value: ExactValue,
}

enum ExactValue {
    /// A side of the box around a body: x, y and z of its lowest corner, then of its highest
    Side { which: usize, at: f64 },
    /// The middle of the volume
    Center([f64; 3]),
    /// A place of the reference that is not on the surface, and how far it is from there
    Beside { place: [f64; 3], apart: f64 },
}

const TOP: usize = 5;
const BACK: usize = 4;

/// None of these numbers comes from the engine
fn exact_values() -> [Exact; 5] {
    // the tongue ends at 76 degrees. It is the inner 1.1 mm of a wall of 2.4 mm, whose outer radius
    // grows from 26 mm at 42 degrees to 34 mm at 138 degrees, around a middle that is 330 mm from
    // the axle. The facets of the reference end 0.0115 mm lower
    let outer = 26.0 + 8.0 * (76.0 - 42.0) / (138.0 - 42.0);
    let tongue = (330.0 + outer - (2.4 - 1.1)) * 76.0_f64.to_radians().sin();
    [
        Exact {
            case: "bike-fender",
            body: "front",
            value: ExactValue::Side {
                which: TOP,
                at: tongue,
            },
        },
        // the pad ends 3 mm below the ellipses of the handle, measured square to them. It reaches
        // farthest back where the round corner of its lower layer begins to turn, at z = 25.75. The
        // facets of the reference end 0.0099 mm behind it
        Exact {
            case: "tool-grip",
            body: "pad",
            value: ExactValue::Side {
                which: BACK,
                at: -0.7241,
            },
        },
        // the areas of the room and of the wall around it follow from the spiral, those of the pipe
        // from its corners, and all of them add up to this middle. The wall of the reference is
        // 0.0054 mm too thick on average, as the facets of its room lie inside of the spiral
        Exact {
            case: "blower",
            body: "housing",
            value: ExactValue::Center([11.7966, 17.1597, 9.0729]),
        },
        // the way out starts at y = 0, and below that the wall follows the spiral. The reference starts
        // it 1 mm too early, so its wall has a round corner around (45, -1) where none belongs, from
        // y = -1.67 to -1. Two places are on that corner
        Exact {
            case: "blower",
            body: "housing",
            value: ExactValue::Beside {
                place: [47.4, -1.0, 0.0],
                apart: 0.0488,
            },
        },
        Exact {
            case: "blower",
            body: "housing",
            value: ExactValue::Beside {
                place: [47.350956, -1.446408, 24.4],
                apart: 0.0293,
            },
        },
    ]
}

/// The corners of a box, or a place, as numbers
fn numbers(value: &Value) -> Vec<f64> {
    let of = |at: &Point| [at.x, at.y, at.z];
    match value {
        Value::Box([low, high]) => [of(low), of(high)].concat(),
        Value::Place(at) => of(at).to_vec(),
        other => panic!("{other:?} has no place"),
    }
}

impl ExactValue {
    fn what(&self) -> What {
        match self {
            Self::Side { .. } => What::Bounds,
            Self::Center(_) => What::Center,
            Self::Beside { .. } => What::SurfaceThere,
        }
    }

    /// Whether a finding is right by the exact value. Whatever else it holds keeps its usual limit
    fn holds(&self, finding: &Finding) -> bool {
        let sides = || {
            let [reference, own] = finding.sides.as_ref().expect("both sides");
            (numbers(reference), numbers(own))
        };
        match self {
            Self::Side { which, at } => {
                let (reference, own) = sides();
                (0..6).all(|side| {
                    let most = if side == *which { COARSE } else { USUAL };
                    (own[side] - reference[side]).abs() <= most
                }) && (own[*which] - at).abs() <= EXACT
            }
            Self::Center(at) => {
                let (reference, own) = sides();
                far(&own, at) <= EXACT && far(&own, &reference) <= COARSE
            }
            Self::Beside { apart, .. } => {
                let found = finding.apart.expect("a distance");
                (found.by - apart).abs() <= EXACT
            }
        }
    }
}

fn far(a: &[f64], b: &[f64]) -> f64 {
    let squares = a.iter().zip(b).map(|(a, b)| (a - b).powi(2));
    squares.sum::<f64>().sqrt()
}

/// The places of a body on the surface of the reference
fn places<'a>(frozen: &'a mut Frozen, case: &str, body: &str) -> &'a mut Vec<[f64; 3]> {
    let case = frozen.cases.iter_mut().find(|own| own.id.as_str() == case);
    let Some(Outcome::Built(built)) = case.map(|own| &mut own.outcome) else {
        panic!("the reference has built it");
    };
    let mut bodies = built.parts.iter_mut().flat_map(|part| &mut part.bodies);
    let body = bodies.find(|own| own.name == body);
    &mut body.expect("a body").places
}

/// The one finding of a kind about a body of a case
fn finding<'a>(all: &'a mut [CaseAnswer], case: &str, body: &str, what: What) -> &'a mut Finding {
    let case = all.iter_mut().find(|own| own.id == case);
    let groups = &mut case.expect("a case").groups;
    let group = groups
        .iter_mut()
        .find(|own| matches!(&own.about, Subject::Body { body: name, .. } if name == body));
    let findings = &mut group.expect("a body").findings;
    let mut found = findings.iter_mut().filter(|own| own.what == what);
    found.next().expect("a finding")
}

/// Compares the parts in a folder, those with exact values by these
fn compared(mut frozen: Frozen, placed: &Path, is_here: impl Fn(&str) -> bool) -> Vec<CaseAnswer> {
    let answers = |frozen: &Frozen, is_chosen: &dyn Fn(&str) -> bool| {
        let all = against(frozen, placed, None, is_chosen, &asked(), &Limits::USUAL);
        all.expect("an answer").cases
    };
    let exact = exact_values();
    // a place that is not on the surface is judged alone, so that it hides no other one
    let mut beside = Vec::new();
    for own in &exact {
        if let ExactValue::Beside { place, .. } = &own.value {
            let mut alone = frozen.clone();
            *places(&mut alone, own.case, own.body) = vec![*place];
            let mut all = answers(&alone, &|id| id == own.case);
            let found = finding(&mut all, own.case, own.body, own.value.what());
            assert!(own.value.holds(found), "{}: {found:#?}", own.case);
            beside.push((own, *place));
        }
    }
    for (own, place) in beside {
        let all = places(&mut frozen, own.case, own.body);
        let before = all.len();
        all.retain(|at| far(at, &place) > 0.0001);
        assert_eq!(all.len(), before - 1, "{}: {place:?} is there", own.case);
    }
    let mut all = answers(&frozen, &is_here);
    for own in &exact {
        if !matches!(own.value, ExactValue::Beside { .. }) {
            let found = finding(&mut all, own.case, own.body, own.value.what());
            let holds = own.value.holds(found);
            found.held = if holds { Held::Holds } else { Held::Fails };
        }
    }
    all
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
        let name = entry.file_name().into_string().expect("a name");
        // a body of several has the name of its part in front, which the reference leaves out
        let stem = name.strip_suffix(".stl").expect("a surface");
        let body = stem.rsplit('.').next().unwrap_or(stem);
        fs::copy(entry.path(), placed.join(format!("{body}.stl"))).expect("a copy");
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
    assert!(models.len() >= 36, "{models:?}");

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
    let all = compared(frozen, &placed, is_here);
    assert_eq!(all.len(), models.len());
    for case in all {
        let agrees = matches!(case.verdict(), Verdict::Agree { .. });
        assert!(agrees, "{}: {case:#?}", case.id);
    }
}
