//! Parts that go together by mates

use crate::model::{around, errors, printed, run_with};
use bloodcad_lang::source::Source;

/// A tray with a pin, and a wheel with a hole that starts beside it
const TOY: &str = "let floor = box(width: 60mm, depth: 60mm, height: 4mm, center: (0mm, 0mm, 0mm))?
let tray_solid = floor.join(cylinder(radius: 4mm, height: 12mm, at: (5mm, 0mm, 0mm))?)?
let hole = cylinder(radius: 4.2mm, height: 8mm, at: (0mm, 0mm, -1mm))?
let wheel_solid = cylinder(radius: 20mm, height: 6mm, at: (0mm, 0mm, 0mm))?.cut(hole)?
let pin = tray_solid.find_face(faces().cylinder())?
let top = tray_solid.find_face(faces().facing(Z).at((20mm, 20mm, 2mm)))?
let bore = wheel_solid.find_face(faces().cylinder().with_radius(4.2mm))?
let under = wheel_solid.find_face(faces().facing(-Z))?
let tray = part(\"tray\", tray_solid)?
let wheel = part(\"wheel\", wheel_solid)?
let toy = assembly(\"toy\", parts: [tray, wheel])?
let turns = pin.seat(of: tray)?.concentric(bore.seat(of: wheel)?)?
let rests = top.seat(of: tray)?.distance(under.seat(of: wheel)?, gap: 0.3mm)?
";

fn values_of(lines: &str) -> Vec<String> {
    printed(&format!("{TOY}{lines}"))
        .into_iter()
        .filter_map(|text| Some(text.split_once(" = ")?.1.to_string()))
        .collect()
}

fn refusal_of(lines: &str) -> String {
    let source = Source::new("example.bcad", around(&format!("{TOY}{lines}")));
    let outcome = run_with(&source, &[]);
    let found = errors(&outcome);
    let [only] = &found[..] else {
        panic!("one refusal: {found:?}");
    };
    only.render(&source)
}

#[test]
fn mates_put_a_wheel_on_its_pin() {
    let values = values_of(
        "let mated = toy.mated([turns, rests], held: [tray])?
dbg(mated.freedom_of(wheel)?)
dbg(mated.freedom_of(\"wheel\")? == mated.freedom())
dbg(mated.assembly().place_of(wheel)?)
let placed = mated.parts()?
dbg(placed.len())
mated.assembly().check_clearance(least: 0.15mm)?
let whole = design(parts: placed, fits: [clearance(placed[0], placed[1], gap: 0.2mm)?])?
dbg(whole)",
    );
    assert_eq!(values[0], "1");
    assert_eq!(values[1], "true");
    // from the middle of the wheel to the pin, and 0.3 mm above the floor
    assert!(
        values[2].contains('5') && values[2].contains("2.3"),
        "{}",
        values[2]
    );
    assert_eq!(values[3], "2");
    assert!(values[4].contains("2 parts, 1 fits"), "{}", values[4]);
}

#[test]
fn a_wheel_that_does_not_fit_is_refused_with_both_names() {
    // it starts inside of the pin
    let text = refusal_of("toy.check_clearance(least: 0.15mm)?");
    assert!(
        text.contains("error[overlap]") && text.contains("tray, wheel"),
        "{text}"
    );
    // a pair that may touch still must not overlap
    let text = refusal_of("toy.check_clearance(least: 0.15mm, touching: [pair(tray, \"wheel\")])?");
    assert!(text.contains("error[overlap]"), "{text}");
    let text = refusal_of(
        "toy.mated([turns, rests], held: [tray])?.assembly().check_clearance(least: 0.25mm)?",
    );
    assert!(text.contains("error[too_close]"), "{text}");
    // no digits that only rounding in the computer makes
    assert!(!text.contains("0000"), "{text}");
}

#[test]
fn mates_that_cannot_hold_say_why() {
    let text = refusal_of("dbg(toy.mated([turns, rests], held: [\"trai\"])?)");
    assert!(
        text.contains("error[unknown_part]") && text.contains("tray"),
        "{text}"
    );
    let text = refusal_of("dbg(top.seat(of: tray)?.concentric(bore.seat(of: wheel)?)?)");
    assert!(text.contains("error[bad_mate]"), "{text}");
    let text = refusal_of(
        "let higher = top.seat(of: tray)?.distance(under.seat(of: wheel)?, gap: 3mm)?
dbg(toy.mated([rests, higher], held: [tray])?)",
    );
    assert!(text.contains("error[conflict]"), "{text}");
    // a face of one solid is no face of another part
    let text = refusal_of("dbg(top.seat(of: wheel)?)");
    assert!(text.contains("error[wrong_solid]"), "{text}");
}
