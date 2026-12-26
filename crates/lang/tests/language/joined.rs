//! Many drawings joined and cut in one step

use feruscad::{Drawing, Loop, mm};

use crate::exact::{assert_caught, assert_listed, assert_same, assert_wrong_unit};

fn plate() -> Drawing {
    let made = Loop::rectangle(mm(40.0), mm(10.0)).unwrap();
    made.drawing()
}

/// Eight circles in a row, 4.5 mm apart
fn row(radius: f64) -> Vec<Drawing> {
    let at = |i: u8| (mm(4.5 * f64::from(i) - 15.75), mm(0.0));
    let circle = Loop::circle(mm(radius)).unwrap();
    let all = (0..8).map(|i| circle.moved(at(i)).unwrap().drawing());
    all.collect()
}

/// The same as a model writes them. A list of loops does wherever one of drawings does
const ROWS: &str =
    "let holes = for i in 0..8 { circle(radius: 1mm, at: (4.5mm * i - 15.75mm, 0mm))? }
let beads = for i in 0..8 { circle(radius: 3mm, at: (4.5mm * i - 15.75mm, 0mm))? }
let plate = rectangle(width: 40mm, height: 10mm)?.drawing()
let _known = (holes, beads, plate)
";

#[test]
fn many_drawings_join_and_cut_in_one_step() {
    let with = |all: Vec<Drawing>| Drawing::join_all(&[vec![plate()], all].concat()).unwrap();
    for (call, wanted) in [
        ("plate.cut_all(holes)", plate().cut_all(&row(1.0)).unwrap()),
        (
            "plate.cut_all(for own in beads { own.drawing() })",
            plate().cut_all(&row(3.0)).unwrap(),
        ),
        ("join_all(beads)", Drawing::join_all(&row(3.0)).unwrap()),
        ("plate.join_all(beads)", with(row(3.0))),
        ("beads[0].join_all(beads)", {
            Drawing::join_all(&[row(3.0)[..1].to_vec(), row(3.0)].concat()).unwrap()
        }),
        // one stays as it is, and so does one without anything to cut
        ("join_all([plate])", plate()),
        ("plate.cut_all([])", plate()),
    ] {
        assert_same(
            &format!("{ROWS}let made = {call}?.extrude(3mm)?"),
            &wanted.extrude(mm(3.0)).unwrap(),
        );
    }
}

#[test]
fn a_drawing_without_material_is_a_fault() {
    let none = format!("{ROWS}let none: List<Drawing> = []");
    assert_caught(&none, "join_all(none)", "NothingLeft");
    let all = "plate.cut_all([rectangle(width: 50mm, height: 20mm)?])";
    assert_caught(ROWS, all, "NothingLeft");
}

#[test]
fn a_wrong_unit_does_not_run() {
    for call in ["plate.cut_all(2mm)", "plate.join_all([2mm, 3mm])"] {
        assert_wrong_unit(&format!("{ROWS}let _made = {call}?"));
    }
}

#[test]
fn the_lists_show_every_call() {
    assert_listed("join_all", &["join_all(drawings: List<Drawing>)"]);
    assert_listed("join_all", &["drawing: Drawing", "others: List<Drawing>"]);
    assert_listed("cut_all", &["drawing: Drawing", "-> Result<Drawing>"]);
}
