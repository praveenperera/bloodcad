//! Many holes in a drawing with one call

use feruscad::{Drawing, Loop, mm};

use crate::exact::{assert_caught, assert_listed, assert_same, assert_wrong_unit};
use crate::model::printed;

const PLATE: &str = "let plate = rectangle(width: 40mm, height: 20mm)?.drawing().rounded(3mm)?
let screws = for x in [-14mm, 14mm] { circle(radius: 2mm, at: (x, 0mm))? }
let _known = (plate, screws)
";

fn plate() -> Drawing {
    let made = Loop::rectangle(mm(40.0), mm(20.0)).unwrap().drawing();
    made.rounded(mm(3.0)).unwrap()
}

fn disc(radius: f64, x: f64) -> Drawing {
    let made = Loop::circle(mm(radius)).unwrap();
    made.moved((mm(x), mm(0.0))).unwrap().drawing()
}

#[test]
fn a_loop_and_a_drawing_take_holes_of_both_kinds() {
    let screws = [disc(2.0, -14.0), disc(2.0, 14.0)];
    let slot = Loop::rectangle(mm(12.0), mm(6.0)).unwrap().drawing();
    let slot = slot.rounded(mm(2.0)).unwrap();
    let mixed = [&screws[..], &[slot]].concat();
    for (call, wanted) in [
        ("plate.with_holes(screws)", plate().with_holes(&screws)),
        (
            "with_holes(holes: screws, drawing: plate)",
            plate().with_holes(&screws),
        ),
        (
            "plate.with_holes([screws[0].drawing(), screws[1].drawing(), rectangle(width: 12mm, height: 6mm)?.rounded(2mm)?])",
            plate().with_holes(&mixed),
        ),
        // one step after the other works too, as the holes of the first stay
        (
            "plate.with_holes([screws[0]])?.with_holes([screws[1]])",
            plate().with_holes(&screws),
        ),
        ("plate.with_holes([])", Ok(plate())),
        (
            "circle(radius: 9mm)?.with_holes([circle(radius: 4mm)?])",
            disc(9.0, 0.0).with_holes(&[disc(4.0, 0.0)]),
        ),
    ] {
        assert_same(
            &format!("{PLATE}let made = {call}?.extrude(3mm)?"),
            &wanted.unwrap().extrude(mm(3.0)).unwrap(),
        );
    }
}

#[test]
fn the_volume_is_that_of_the_plate_without_its_holes() {
    let lines = format!(
        "{PLATE}let whole = plate.extrude(3mm)?.volume()
let one = screws[0].extrude(3mm)?.volume()
let made = plate.with_holes(screws)?.extrude(3mm)?.volume()
let _same = dbg((made - (whole - 2 * one)).abs() < 0.000001mm3)"
    );
    let found = printed(&lines);
    assert!(found[0].ends_with("true"), "{found:?}");
}

#[test]
fn a_model_can_catch_a_hole_that_does_not_fit() {
    for (holes, code) in [
        // over the edge of the plate, and into each other
        ("[circle(radius: 2mm, at: (19mm, 0mm))?]", "CrossesItself"),
        (
            "[circle(radius: 2mm)?, circle(radius: 2mm, at: (3mm, 0mm))?]",
            "CrossesItself",
        ),
        ("[circle(radius: 2mm, at: (50mm, 0mm))?]", "StrayHole"),
        ("[circle(radius: 2mm)?, circle(radius: 1mm)?]", "StrayHole"),
        (
            "[circle(radius: 6mm)?.with_holes([circle(radius: 4mm)?])?]",
            "LoosePiece",
        ),
    ] {
        assert_caught(PLATE, &format!("plate.with_holes({holes})"), code);
    }
}

#[test]
fn a_number_or_a_single_hole_does_not_run() {
    for call in [
        "plate.with_holes(2mm)",
        "plate.with_holes([2mm, 3mm])",
        "plate.with_holes(screws[0])",
    ] {
        assert_wrong_unit(&format!("{PLATE}let _made = {call}?"));
    }
}

#[test]
fn the_list_has_it_once() {
    assert_listed(
        "with_holes",
        &[
            "drawing: Drawing, holes: List<Drawing>",
            "-> Result<Drawing>",
        ],
    );
}
