//! What a model asks about how two parts go together

use feruscad::{Answer, Exceptions, Verdict};
use feruscad_lang::source::Source;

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

/// The answers about a fit in a model, with a size if it has one
fn answers(model: &str, fit: &str, size: &str) -> Vec<Answer> {
    let source = Source::new("example.fcad", around(&model.replace("FIT", fit)));
    let sizes: Vec<&str> = [size].into_iter().filter(|s| !s.is_empty()).collect();
    let outcome = run_with(&source, &sizes);
    assert!(errors(&outcome).is_empty(), "{:?}", errors(&outcome));
    let design = outcome.design.expect("a design");
    match design.verify(&Exceptions::none()) {
        Ok(verified) => verified.report().answers.to_vec(),
        Err(refused) => refused.report.answers.to_vec(),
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
    let source = Source::new("example.fcad", around(&model.replace("FIT", fit)));
    let outcome = run_with(&source, &[]);
    let [only] = &errors(&outcome)[..] else {
        panic!("one refusal of {fit}: {:?}", errors(&outcome));
    };
    only.render(&source)
}

#[test]
fn a_clearance_is_measured_on_the_sides_that_a_call_names() {
    let ask = "cup.clearance(lid, gap: 0.2mm, pulled: Z * 2mm, around: Z)?";
    let side =
        |way: &str, is_good, gap| (format!("side-gap:cup+lid/0,0,2/{way}"), is_good, Some(gap));
    let even = answers(BOX, ask, "off=0mm");
    assert_eq!(
        told("side-gap", &even),
        ["-y", "+y", "+x", "-x"].map(|way| side(way, true, 0.2))
    );
    let off = answers(BOX, ask, "off=0.05mm");
    assert_eq!(
        told("side-gap", &off),
        [
            side("-y", true, 0.2),
            side("+y", true, 0.2),
            side("+x", false, 0.15),
            side("-x", false, 0.25),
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

/// Two leaves that print side by side, with 0.3 mm between them
const HINGE: &str = "fn build() -> Result<Design> {
    let leaf = box(width: 10mm, depth: 10mm, height: 4mm, center: (5.15mm, 0mm, 2mm))?
    let both = leaf.join(leaf.moved((-10.3mm, 0mm, 0mm))?)?
    let hinge = part(\"hinge\", both, pieces: 2)?
    let left = hinge.body_at((-5mm, 0mm, 2mm))?
    let right = hinge.body_at((5mm, 0mm, 2mm))?
    design(parts: [hinge], fits: [FIT])
}";

#[test]
fn a_fit_takes_a_body_in_the_place_of_a_part() {
    for (gap, is_good) in [("0.3mm", true), ("0.4mm", false)] {
        let found = answers(HINGE, &format!("left.clearance(right, gap: {gap})?"), "");
        let id = "clearance:hinge+hinge/-5,0,2+5,0,2".to_owned();
        assert_eq!(told("clearance", &found), [(id, is_good, Some(0.3))]);
    }
    for (fit, reason) in [
        (
            "hinge.clearance(right, gap: 0.3mm)?",
            "two bodies of one part",
        ),
        (
            "left.clearance(left, gap: 0.3mm)?",
            "both points are in the same body",
        ),
        (
            "left.clearance(hinge.body_at((0mm, 0mm, 9mm))?, gap: 0.3mm)?",
            "0 of its 2 bodies have the point (0, 0, 9) in them",
        ),
    ] {
        let text = refusal(HINGE, fit);
        assert!(text.contains(reason), "{text}");
    }
    // nobody presses the bodies of one part together, so that is an error before anything runs
    let press = HINGE.replace("FIT", "press(left, right)?");
    let outcome = run_with(&Source::new("example.fcad", around(&press)), &[]);
    let codes: Vec<_> = errors(&outcome).iter().map(|e| e.code_text()).collect();
    assert_eq!(codes, ["type_mismatch"; 2]);
}

/// A beam in two halves with a clip on the second one
const BEAM: &str = "fn build() -> Result<Design> {
    let whole = box(width: 100mm, depth: 20mm, height: 10mm, center: (0mm, 0mm, 5mm))?
    let beam = split(\"beam\", whole, seams: whole.seams(along: X, pieces: 2, joint: .Pins())?)?
    let clip = part(\"clip\", box(width: 10mm, depth: 10mm, height: 10mm, center: (25mm, 0mm, 15mm))?)?
    design(parts: [beam, clip], fits: [FIT])
}";

#[test]
fn a_fit_takes_a_piece_or_a_pin_of_a_split_part() {
    for (number, is_good) in [(2, true), (1, false)] {
        let fit = format!("clip.rests_on(beam.piece({number})?)?");
        let found = told("rests-on", &answers(BEAM, &fit, ""));
        let [(id, holds, _)] = &found[..] else {
            panic!("{found:?}");
        };
        assert_eq!(
            (id.as_str(), *holds),
            (&*format!("rests-on:clip+beam-{number}"), is_good)
        );
    }
    let count = |fit: &str| {
        let all = told("clearance", &answers(BEAM, fit, ""));
        let of_pin = all
            .iter()
            .filter(|(id, ..)| id == "clearance:beam-1+beam-pin-1");
        of_pin.map(|(_, holds, _)| *holds).collect::<Vec<_>>()
    };
    // the seam asks for one of its own, so one answer carries the worst verdict of both
    let snug = "beam.piece(1)?.clearance(beam.pin(1)?, gap: .Snug)?";
    assert_eq!(count(snug), [true]);
    let loose = "fit_of(beam.piece(1)?, beam.pin(1)?, .Loose, pulled: (0mm, 0mm, 0mm))?";
    assert_eq!(count(loose), [false]);
    // parts that only touch do not overlap
    let press = told(
        "clearance",
        &answers(BEAM, "beam.piece(2)?.press(clip, overlap: 0.05mm)?", ""),
    );
    assert!(
        press.contains(&("clearance:beam-2+clip".into(), false, Some(0.0))),
        "{press:?}"
    );

    for (fit, reason) in [
        ("clip.rests_on(beam.piece(0)?)?", "the first one is 1"),
        ("clip.rests_on(beam.pin(-1)?)?", "the first one is 1"),
        (
            "beam.rests_on(clip.piece(1)?)?",
            "it is one piece without a seam",
        ),
        (
            "beam.rests_on(beam.piece(1)?)?",
            "which `piece` and `pin` name",
        ),
    ] {
        let text = refusal(BEAM, fit);
        assert!(text.contains(reason), "{text}");
    }
}

#[test]
fn a_press_fit_may_say_how_far_it_overlaps() {
    const PEG: &str = "/// Where the second block is
        input x: Length = 9.95mm in 9mm..=11mm
        fn build() -> Result<Design> {
        let block = box(width: 10mm, depth: 10mm, height: 10mm, center: (0mm, 0mm, 5mm))?
        let left = part(\"left\", block)?
        let right = part(\"right\", block.moved((x, 0mm, 0mm))?)?
        design(parts: [left, right], fits: [FIT])
    }";
    let id = || "clearance:left+right".to_owned();
    let judge = |fit: &str, x: &str| told("clearance", &answers(PEG, fit, x));
    let fit = "left.press(right, overlap: 0.05mm)?";
    assert_eq!(judge(fit, "x=9.95mm"), [(id(), true, Some(-0.05))]);
    assert_eq!(judge(fit, "x=9.98mm"), [(id(), false, Some(-0.02))]);
    let close = "left.press(right, overlap: 0.05mm, within: 0.005mm)?";
    assert_eq!(judge(close, "x=9.96mm"), [(id(), false, Some(-0.04))]);
    let hole = "left.press(right, overlap: 0.15mm, round_hole: true)?";
    assert_eq!(judge(hole, "x=9.95mm"), [(id(), true, Some(-0.05))]);
    // what the printer needs is no overlap here, and a hole that prints 0.1 mm smaller on each side
    let hole = "left.press(right, round_hole: true)?";
    assert_eq!(judge(hole, "x=10.1mm"), [(id(), true, Some(0.1))]);
    assert_eq!(judge(hole, "x=10mm"), [(id(), false, Some(0.0))]);
    for (fit, reason) in [
        (
            "left.press(right, overlap: 0.02mm)?",
            "parts that only touch would pass",
        ),
        (
            "left.press(right, within: 0.01mm)?",
            "`within` is only for a clearance, or for a press fit that says",
        ),
    ] {
        let text = refusal(PEG, fit);
        assert!(text.contains(reason), "{text}");
    }
}

#[test]
fn a_part_rests_where_its_weight_pulls_it() {
    let id = |way: &str| {
        if way.is_empty() {
            "rests-on:lid+cup".to_owned()
        } else {
            format!("rests-on:lid+cup/{way}")
        }
    };
    let judge = |fit: &str| told("rests-on", &answers(BOX, fit, "off=0mm"));
    assert_eq!(judge("lid.rests_on(cup)?"), [(id(""), true, Some(0.0))]);
    // the rim is 0.2 mm from the wall
    let aside = "lid.rests_on(cup, down: X, within: 0.25mm)?";
    assert_eq!(judge(aside), [(id("+x"), true, Some(0.2))]);
    let close = "lid.rests_on(cup, down: X)?";
    assert_eq!(judge(close), [(id("+x"), false, Some(0.2))]);
    let text = refusal(BOX, "lid.rests_on(cup, within: -1mm)?");
    assert!(
        text.contains("how far it may still go down is 0 or more"),
        "{text}"
    );
}

#[test]
fn a_fit_between_bodies_that_gets_lost_is_told() {
    // each of them is about parts that the design has, and nothing would check it
    for lost in [
        "left.clearance(right, gap: 0.3mm)?",
        "left.rests_on(right, down: X)?",
    ] {
        let shown = format!("    let fits = [{lost}]\n    dbg(fits)\n    design(");
        let model = HINGE.replace("    design(", &shown).replace("FIT", "");
        let outcome = run_with(&Source::new("example.fcad", around(&model)), &[]);
        let [only] = &errors(&outcome)[..] else {
            panic!("one problem: {:?}", errors(&outcome));
        };
        assert_eq!(only.code_text(), "lost_requirement");
        assert!(
            only.message.contains("the fit between `hinge` and `hinge`"),
            "{}",
            only.message
        );
    }
}
