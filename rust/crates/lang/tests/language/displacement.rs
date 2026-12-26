//! Clearance of parts with play, as a check and as a requirement of a design

use feruscad::{Answer, Basis, Exceptions, PlayEvidence, Subject, Verdict};
use feruscad_lang::source::Source;

use crate::model::{around, errors, printed, run_with};

/// Two blocks of 10 mm with 0.4 mm between them, and a bearing for the second one
const BLOCKS: &str =
    "let block = box(width: 10mm, depth: 10mm, height: 10mm, center: (0mm, 0mm, 0mm))?
let frame = part(\"frame\", block)?
let slide = part(\"slide\", block.moved((10.4mm, 0mm, 0mm))?)?
let bearing = Z.bearing_play(radial: 0.1mm)?
let both = assembly(\"device\", parts: [frame, slide])?
";

fn refusal_of(lines: &str) -> String {
    let source = Source::new("example.fcad", around(&format!("{BLOCKS}{lines}")));
    let outcome = run_with(&source, &[]);
    let found = errors(&outcome);
    let [only] = &found[..] else {
        panic!("one refusal: {found:?}");
    };
    only.render(&source)
}

/// The only answer about play of a design that asks for a gap with these sources
fn answer_of(least: &str, sources: &str) -> Answer {
    let model = format!(
        "fn build() -> Result<Design> {{
{BLOCKS}let _shown = both
let loose = play_of([slide], sources: [bearing, {sources}])?
let clear = [frame, slide].keeps_clear_with_play(least: {least}, play: [loose])?
design(parts: [frame, slide], requirements: [clear])
}}
"
    );
    let source = Source::new("example.fcad", model);
    let outcome = run_with(&source, &[]);
    let told: Vec<String> = errors(&outcome).iter().map(|e| e.render(&source)).collect();
    let design = outcome
        .design
        .unwrap_or_else(|| panic!("{}", told.join("\n")));
    let report = match design.verify(&Exceptions::none()) {
        Ok(done) => done.report().clone(),
        Err(refused) => refused.report,
    };
    let mut found = report.answers.into_iter();
    found
        .find(|a| a.subject == Subject::PlayClearance)
        .expect("an answer")
}

#[test]
fn a_model_asks_for_a_gap_wherever_play_lets_its_parts_go() {
    let sags = "load_displacement((-0.05mm, 0mm, 0mm))?";
    let holds = answer_of("0.2mm", sags);
    assert_eq!(holds.verdict, Verdict::Holds(Basis::Proof), "{holds}");
    assert!(matches!(holds.evidence, Some(PlayEvidence::Proven { .. })));
    assert_eq!(holds.id(), "play-clearance:frame+slide/loose:slide");

    let fails = answer_of("0.3mm", sags);
    assert_eq!(fails.verdict, Verdict::Fails(Basis::Sampled), "{fails}");
    assert!(
        fails.text.contains("slide shifted by (-0.15, 0, 0) mm"),
        "{fails}"
    );
}

#[test]
fn every_source_of_play_has_a_call() {
    let sources = [
        "X.shaft_clearance(gap: 0.1mm)?",
        "X.shaft_clearance(gap: 0.01mm, length: 8mm)?",
        "axis(through: (10.4mm, 0mm, 0mm), along: Z).shaft_clearance(gap: 0.01mm, tilt: 0.1deg)?",
        "axis(through: (10.4mm, 0mm, 0mm), along: Z).bearing_play(radial: 0.01mm, axial: 1mm, tilt: 0.1deg)?",
        "load_displacement_between(least: (-0.1mm, 0mm, 0mm), most: (3mm, 0mm, 0mm))?",
        "load_displacement((0mm, 0mm, 0mm), around: axis(through: (10.4mm, 0mm, 0mm), along: Z), turn_most: 0.2deg)?",
    ];
    for source in sources {
        let found = answer_of("0.01mm", source);
        assert_ne!(
            found.verdict,
            Verdict::Fails(Basis::Sampled),
            "{source}: {found}"
        );
    }
}

#[test]
fn a_check_stops_a_model_unless_the_gap_is_proven() {
    let lines = "let loose = play_of([slide], [bearing])?\nboth.check_play_clearance(least: 0.25mm, play: [loose])?\ndbg(loose)";
    let told = printed(&format!("{BLOCKS}{lines}"));
    assert!(
        told.iter().any(|t| t.contains("0.1mm of radial")),
        "{told:?}"
    );
    let at_once = "both.check_play_clearance(least: 0.25mm, play: [play_of([slide], sources: [Z.bearing_play(radial: 0.1mm)?])?])?";
    printed(&format!("{BLOCKS}{at_once}"));
    let told = refusal_of(
        "both.check_play_clearance(least: 0.35mm, play: [play_of([slide], [bearing])?])?",
    );
    assert!(
        told.contains("frame and slide are only 0.3mm apart"),
        "{told}"
    );
    let touching = "both.check_play_clearance(least: 0.1mm, play: [play_of([slide], [bearing])?], touching: [pair(frame, slide)])?";
    assert!(refusal_of(touching).contains("may touch"));
}

#[test]
fn a_play_that_is_none_is_refused_in_a_model() {
    let told = refusal_of("let _none = Z.bearing_play(radial: -0.1mm)?");
    assert!(told.contains("a play is 0 mm or more"), "{told}");
    let told = refusal_of("let _none = Z.shaft_clearance(gap: 0.1mm, length: 5mm, tilt: 1deg)?");
    assert!(told.contains("how far the shaft leans"), "{told}");
    let told = refusal_of("let _none = load_displacement((0mm, 0mm, 0mm), around: Z)?");
    assert!(!told.is_empty());
    let told = refusal_of(
        "both.check_play_clearance(least: 0.1mm, play: [play_of([\"lid\"], [bearing])?])?",
    );
    assert!(told.contains("a part that is not there"), "{told}");
}

#[test]
fn a_clearance_with_play_that_gets_lost_is_told() {
    let model = format!(
        "fn build() -> Result<Design> {{
{BLOCKS}let _shown = both
let clear = [frame, slide].keeps_clear_with_play(least: 0.2mm, play: [play_of([slide], [bearing])?])?
dbg(clear)
design(parts: [frame, slide])
}}
"
    );
    let source = Source::new("example.fcad", model);
    let outcome = run_with(&source, &[]);
    let told: Vec<String> = errors(&outcome).iter().map(|e| e.render(&source)).collect();
    assert!(
        told.iter()
            .any(|t| t.contains("lacks the clearance with play")),
        "{told:?}"
    );
}
