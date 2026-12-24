//! What a model asks about how two parts go together

use bloodcad::{Answer, Exceptions, Verdict};
use bloodcad_lang::source::Source;

use crate::model::{around, errors, run_with};

/// A tray and a lid whose rim goes into it, off its middle by `off`. The lid lies on the walls
const BOX: &str = "/// How far the lid is off
input off: Length = 0mm in 0mm..=0.1mm
fn build() -> Result<Design> {
    let room = box(width: 36mm, depth: 26mm, height: 20mm, center: (0mm, 0mm, 12mm))?
    let cup = box(width: 40mm, depth: 30mm, height: 20mm, center: (0mm, 0mm, 10mm))?.cut(room)?
    let rim = box(width: 35.6mm, depth: 25.6mm, height: 5mm, center: (off, 0mm, 18.5mm))?
    let lid = box(width: 40mm, depth: 30mm, height: 2mm, center: (0mm, 0mm, 21mm))?.join(rim)?
    let cup = part(\"cup\", cup)?
    let lid = part(\"lid\", lid, print: turn(180deg, around: X))?
    design(parts: [cup, lid], fits: [FIT])
}";

/// The answers about a fit in a model, and its size
fn answers(model: &str, fit: &str, size: &str) -> Vec<Answer> {
    let source = Source::new("example.bcad", around(&model.replace("FIT", fit)));
    let outcome = run_with(&source, &[size]);
    assert!(errors(&outcome).is_empty(), "{:?}", errors(&outcome));
    let design = outcome.design.expect("a design");
    match design.verify(&Exceptions::none()) {
        Ok(verified) => verified.report().answers.clone(),
        Err(refused) => refused.report.answers,
    }
}

/// The name, what came of it and the number of each answer about a kind of fit
fn told(subject: &str, answers: &[Answer]) -> Vec<(String, bool, Option<f64>)> {
    let own = answers.iter().filter(|a| a.subject.as_str() == subject);
    own.map(|a| {
        let number = a.measured.map(|q| q.value);
        (a.id(), a.verdict == Verdict::Holds, number)
    })
    .collect()
}

/// The refusal of a fit
fn refusal(model: &str, fit: &str) -> String {
    let source = Source::new("example.bcad", around(&model.replace("FIT", fit)));
    let outcome = run_with(&source, &[]);
    let [only] = &errors(&outcome)[..] else {
        panic!("one refusal of {fit}: {:?}", errors(&outcome));
    };
    only.render(&source)
}

#[test]
fn a_clearance_is_measured_on_the_sides_that_a_call_names() {
    let ask = "cup.clearance(lid, gap: 0.2mm, pulled: Z * 2mm, around: Z)?";
    let side = |is_good, gap| ("side-gap:cup+lid".to_owned(), is_good, Some(gap));
    let even = answers(BOX, ask, "off=0mm");
    assert_eq!(told("side-gap", &even), [0.2; 4].map(|gap| side(true, gap)));
    let off = answers(BOX, ask, "off=0.05mm");
    assert_eq!(
        told("side-gap", &off),
        [
            side(true, 0.2),
            side(true, 0.2),
            side(false, 0.15),
            side(false, 0.25)
        ]
    );
    let along = ask.replace("around: Z", "along: Y");
    assert_eq!(told("side-gap", &answers(BOX, &along, "off=0mm")).len(), 2);
    let none = ask.replace(", around: Z", "");
    assert_eq!(told("side-gap", &answers(BOX, &none, "off=0mm")), []);
}

#[test]
fn sides_that_cannot_be_measured_are_refused() {
    let both = refusal(BOX, "cup.clearance(lid, gap: 0.2mm, along: X, around: Z)?");
    assert!(
        both.contains("`along` one direction or `around` one, and not both"),
        "{both}"
    );
    let fine = refusal(
        BOX,
        "cup.clearance(lid, gap: 0.2mm, within: 0.0001mm, along: X)?",
    );
    assert!(fine.contains("measured to 0.001mm"), "{fine}");
}
