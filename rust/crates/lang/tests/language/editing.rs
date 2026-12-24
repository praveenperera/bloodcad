//! Holes, pockets and bosses on a finished part, and changes of what is there

use bloodcad_lang::source::Source;

use crate::model::{around, errors, printed, run_with};

const PLATE: &str =
    "let plate = box(width: 60mm, depth: 40mm, height: 8mm, center: (0mm, 0mm, 0mm))?
let top = faces().facing(Z)
";

/// What stands behind the equals signs
fn values_of(lines: &str) -> Vec<String> {
    let value = |text: String| text.split_once(" = ").map(|(_, value)| value.to_string());
    printed(&format!("{PLATE}{lines}"))
        .into_iter()
        .filter_map(value)
        .collect()
}

#[test]
fn a_plate_gets_holes_a_pocket_and_a_boss() {
    let lines = "let sunk = plate.pocket(top, rectangle(width: 20mm, height: 10mm)?, depth: 3mm)?
let _sunk = dbg(((plate.volume() - sunk.volume()) / 1mm3).round())
let raised = plate.boss(top, circle(radius: 5mm)?, height: 6mm)?
let _raised = dbg(raised.bounds().size())
let _lies = dbg(plate.sketch_plane(faces().facing(X))?.origin())
let part = sunk.drill(at: (20mm, 0mm, 4mm), way: -Z, radius: 2.2mm, head: .Countersink(4.2mm, 90deg))?
let _mouth = dbg(match part.find_feature(features().holes())?.kind() { .Hole(radius, depth, mouth, floor) => mouth, _ => .Closed })
let blind = plate.drill(at: (0mm, 0mm, 4mm), way: -Z, radius: 2mm, depth: 5mm)?
let _blind = dbg(match blind.find_feature(features().holes())?.kind() { .Hole(radius, depth, mouth, floor) => depth, _ => 0mm })
let hills = relief([[1mm, 2mm, 1mm], [1mm, 3mm, 1mm]], width: 20mm, depth: 10mm, base: 2mm)?
let _hills = dbg(hills.bounds().size())";
    assert_eq!(
        values_of(lines),
        [
            "600",
            "(60mm, 40mm, 14mm)",
            "(30mm, 0mm, 0mm)",
            "Countersink(radius: 4.2mm, angle: 90deg)",
            "5mm",
            "(20mm, 10mm, 4mm)",
        ]
    );
}

#[test]
fn a_feature_moves_and_gets_another_size_or_edge() {
    let lines = "let drilled = plate.drill(at: (20mm, 0mm, 4mm), way: -Z, radius: 2.2mm, head: .Counterbore(radius: 4mm, depth: 2mm))?
let moved = drilled.move_feature(drilled.find_feature(features().holes())?, by: (-5mm, 0mm, 0mm))?
let wider = moved.resize_feature(moved.find_feature(features().holes())?, radius: 2.5mm)?
let hole = wider.find_feature(features().holes())?
let _hole = dbg((hole.at().x, hole.radius()))
let thicker = wider.push_faces(faces().facing(-Z), distance: 2mm)?
let _thicker = dbg(thicker.bounds().size().z)
let rounded = plate.fillet(edges().along(Z), radius: 3mm)?
let round = rounded.find_features(features().rounds())?[0]
let changed = rounded.change_edge(round, finish: .Chamfer(2mm))?
let _changed = dbg(changed.find_features(features().chamfers())?.len())";
    assert_eq!(values_of(lines), ["(15mm, Some(2.5mm))", "10mm", "1"]);
}

#[test]
fn a_part_comes_apart_and_gets_another_size() {
    let lines = "let cut = plane(at: (10mm, 0mm, 0mm), facing: X)?
let halves = plate.halved(cut)?
let front = halves.front.ok_or(\"it reaches past the cut\")?
let _front = dbg(front.bounds().size().x)
let _back = dbg(halves.back.ok_or(\"the rest\")?.bounds().size().x)
let far = plane(at: (90mm, 0mm, 0mm), facing: X)?
let _none = dbg(match plate.halved(far)?.front { Some(_) => \"some\", None => \"none\" })
let post = cylinder(radius: 5mm, height: 20mm, at: (0mm, 0mm, -10mm))?
let _pieces = dbg(plate.split_by([post])?.len())
let _one = dbg(plate.resized(x: 30mm)?.bounds().size())
let _all = dbg(plate.resized(x: 30mm, in_proportion: true)?.bounds().size())
let _two = dbg(plate.resized(y: 10mm, z: 4mm)?.bounds().size())
let _roof = dbg(rectangle(width: 10mm, height: 6mm)?.roof(45deg)?.volume())";
    assert_eq!(
        values_of(lines),
        [
            "20mm",
            "40mm",
            "none",
            "2",
            "(30mm, 40mm, 8mm)",
            "(30mm, 20mm, 4mm)",
            "(60mm, 10mm, 4mm)",
            "72mm3",
        ]
    );
    let source = Source::new(
        "example.bcad",
        around(&format!("{PLATE}let _same = plate.resized()?")),
    );
    let outcome = run_with(&source, &[]);
    let told = errors(&outcome);
    let [fault] = &told[..] else {
        panic!("one fault: {told:?}")
    };
    assert!(fault.render(&source).contains("`resized(x: 80mm)?`"));
}

#[test]
fn an_edit_without_room_names_the_place_and_changes_nothing() {
    let text = around(&format!(
        "{PLATE}let drilled = plate.drill(at: (20mm, 0mm, 4mm), way: -Z, radius: 2.2mm)?
let _far = drilled.move_feature(drilled.find_feature(features().holes())?, by: (9mm, 0mm, 0mm))?"
    ));
    let source = Source::new("example.bcad", text.as_str());
    let outcome = run_with(&source, &[]);
    let told = errors(&outcome);
    let [fault] = &told[..] else {
        panic!("one fault: {told:?}")
    };
    let told = fault.render(&source);
    assert!(
        told.contains("keep it on the face that it starts in") && told.contains("no_wall_room"),
        "{told}"
    );
}
