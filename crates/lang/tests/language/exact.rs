//! Whether a call of a model gives the very solid that the SDK gives

use feruscad::{Point3, Solid, mm};
use feruscad_lang::calls;
use feruscad_lang::diagnostic::{Code, Diagnostic};
use feruscad_lang::source::Source;

use crate::model::{around, errors, printed, run_with};

/// A place in space, in millimeters
pub fn at(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(mm(x), mm(y), mm(z))
}

/// Everything that a solid is made of, down to the last bit
fn bits(solid: &Solid) -> Vec<[[u64; 3]; 3]> {
    let places = solid.kernel().places();
    places
        .map(|triangle| triangle.map(|own| [own.x, own.y, own.z].map(f64::to_bits)))
        .collect()
}

/// Runs lines whose `made` is a solid, and looks whether it is the one of the SDK, bit for bit
#[track_caller]
pub fn assert_same(lines: &str, wanted: &Solid) {
    let steps = lines.lines().map(|line| format!("    {line}\n"));
    let text = format!(
        "//! An example\n\n/// Along x\ninput width: Length = 20mm in 1mm..=90mm\n\nfn build() -> Result<Design> {{\n{}    let _width = width\n    design(parts: [part(\"made\", made)?])\n}}\n",
        steps.collect::<String>()
    );
    let source = Source::new("example.fcad", text);
    let outcome = run_with(&source, &[]);
    let problems: Vec<String> = errors(&outcome)
        .iter()
        .map(|own| own.render(&source))
        .collect();
    assert!(problems.is_empty(), "{}\n{lines}", problems.join("\n"));
    let design = outcome.design.expect("the model is right");
    let bodies = design.parts()[0].bodies();
    let [body] = bodies.as_slice() else {
        panic!("{} bodies\n{lines}", bodies.len());
    };
    let (made, wanted) = (bits(body.solid()), bits(wanted));
    assert_eq!(made.len(), wanted.len(), "the triangles of\n{lines}");
    assert!(made == wanted, "another solid than\n{lines}");
}

/// Looks whether a call gives a fault with this code, which the lines catch
#[track_caller]
pub fn assert_caught(before: &str, call: &str, code: &str) {
    let lines = format!(
        "{before}\nlet _caught = dbg(match {call} {{\n    Ok(_) => \"made\"\n    Err(own) => \"{{own.code}}\"\n}})"
    );
    let found = printed(&lines);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains(code), "{call} gives {}", found[0]);
}

/// The only problem of lines that should not get past the checker
#[track_caller]
pub fn only_problem(lines: &str) -> Diagnostic {
    let source = Source::new("example.fcad", around(lines));
    let outcome = run_with(&source, &[]);
    let found = errors(&outcome);
    let shown: Vec<String> = found.iter().map(|own| own.render(&source)).collect();
    assert_eq!(found.len(), 1, "{}\n{lines}", shown.join("\n"));
    assert!(outcome.design.is_none());
    found[0].clone()
}

/// Looks whether lines with a value of a wrong unit are refused before they run
#[track_caller]
pub fn assert_wrong_unit(lines: &str) {
    let problem = only_problem(lines);
    let is_unit = matches!(
        problem.code,
        Code::UnitMismatch | Code::MissingUnit | Code::TypeMismatch
    );
    assert!(is_unit, "{problem:?}\n{lines}");
}

/// Looks whether `feruscad calls` shows a call with each of these words in its signature, and a text
#[track_caller]
pub fn assert_listed(name: &str, words: &[&str]) {
    let all = calls(Some(name));
    let fits = |own: &str| words.iter().all(|word| own.contains(word));
    let found = all.iter().find(|own| fits(&own.signature));
    let Some(found) = found else {
        let shown: Vec<&String> = all.iter().map(|own| &own.signature).collect();
        panic!("`calls {name}` shows {shown:#?}");
    };
    assert!(found.doc.len() > 10, "{}", found.signature);
}
