//! Parts that go together by mates

use crate::model::{around, errors, printed, run_with};
use feruscad_lang::source::Source;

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
    let source = Source::new("example.fcad", around(&format!("{TOY}{lines}")));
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

/// A plate with a pin and a nut under it, bound together, beside a base
const BOUND: &str =
    "let block = box(width: 20mm, depth: 20mm, height: 4mm, center: (0mm, 0mm, 2mm))?
let base = part(\"base\", block)?
let plate = part(\"plate\", block)?
let pin = part(\"pin\", cylinder(radius: 2mm, height: 8mm, at: (0mm, 0mm, 0mm))?, place: Z * 4mm)?
let nut = part(\"nut\", box(width: 6mm, depth: 6mm, height: 2mm, center: (0mm, 0mm, -1mm))?)?
let held = rigid_group(\"held\", parts: [nut])?
let carrier = rigid_group(\"carrier\", parts: [plate, pin], groups: [held], place: Z * 30mm)?
let all = assembly(\"all\", parts: [base], groups: [carrier])?
let up = plane(at: (0mm, 0mm, 0mm), facing: Z)?
";

#[test]
fn a_rigid_group_moves_and_mates_as_one() {
    let lines = "dbg(carrier)
dbg(carrier.parts()?.len())
dbg(carrier.move_group(X * 5mm)?.place_of(pin)?)
dbg(all.place_of(pin)?)
let lift = up.seat(of: base).distance(up.seat(of: pin), gap: 14mm)?
let mated = all.mated([lift], held: [base])?
dbg(mated.rigid_group(carrier)?.place_of(nut)?)
dbg(mated.assembly().place_of(nut)?)
mated.assembly().check_clearance(least: 3mm)?
mated.assembly().check_inter_group_clearance(least: 3mm)?
carrier.check_clearance(least: 0.2mm, touching: [pair(plate, pin), pair(plate, nut)])?
dbg(carrier.assembly()?.parts()?.len())
let group = mated.rigid_group(\"carrier\")?
dbg(design(parts: mated.parts()?)?.with_rigid_group(group)?)";
    let values: Vec<String> = printed(&format!("{BOUND}{lines}"))
        .into_iter()
        .filter_map(|text| Some(text.split_once(" = ")?.1.to_string()))
        .collect();
    assert_eq!(values[0], "RigidGroup(carrier: plate, pin, nut)");
    assert_eq!(values[1], "3");
    let has = |i: usize, parts: &[&str]| {
        for part in parts {
            assert!(values[i].contains(part), "no {part} in {}", values[i]);
        }
    };
    has(2, &["5", "34"]);
    has(3, &["34"]);
    // the pin is 14 mm above the ground now, and the nut 4 mm below its foot
    has(4, &["10"]);
    assert_eq!(values[4], values[5]);
    assert_eq!(values[6], "3");
    has(7, &["4 parts"]);
}

#[test]
fn a_rigid_group_is_not_taken_apart() {
    let refusal = |lines: &str| {
        let source = Source::new("example.fcad", around(&format!("{BOUND}{lines}")));
        let outcome = run_with(&source, &[]);
        let found = errors(&outcome);
        let [only] = &found[..] else {
            panic!("one refusal: {found:?}");
        };
        only.render(&source)
    };
    let text = refusal(
        "let ground = up.seat(of: base)
let mates = [ground.distance(up.seat(of: plate), gap: 6mm)?, ground.distance(up.seat(of: pin), gap: 6mm)?]
dbg(all.mated(mates, held: [base])?)",
    );
    assert!(
        text.contains("error[torn]") && text.contains("plate, pin") && text.contains("carrier"),
        "{text}"
    );
    // the pin touches its plate, and the base is 26 mm away from the nut
    let text = refusal("all.check_clearance(least: 26mm)?");
    assert!(
        text.contains("error[too_close]") && text.contains("base, nut"),
        "{text}"
    );
    let text = refusal("carrier.check_clearance(least: 0.2mm, touching: [pair(plate, nut)])?");
    assert!(text.contains("plate, pin"), "{text}");
    let text = refusal("dbg(rigid_group(\"none\", parts: [])?)");
    assert!(text.contains("error[bad_count]"), "{text}");
    let text = refusal("dbg(rigid_group(\"more\", parts: [pin], groups: [carrier])?)");
    assert!(text.contains("error[name_taken]"), "{text}");
    // a loose part and a plain assembly are no rigid groups, and the advice is in the words of a model
    for of in ["base", "\"all\""] {
        let text = refusal(&format!("dbg(all.rigid_group({of})?)"));
        assert!(
            text.contains("error[unknown_part]")
                && text.contains("`rigid_group`")
                && text.contains("`groups` of an `assembly`"),
            "{text}"
        );
        assert!(!text.contains("with_rigid_group"), "{text}");
    }
}
