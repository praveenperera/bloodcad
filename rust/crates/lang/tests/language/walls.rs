//! Hollows, plates and offsets

use bloodcad_lang::source::Source;
use bloodcad_trig::sin_cos_degrees;

use crate::model::{around, errors, printed, run_with};
use crate::shapes::told_with;

const BLOCK: &str =
    "let block = box(width: 60mm, depth: 40mm, height: 20mm, center: (0mm, 0mm, 10mm))?
let top = faces().facing(Z)
";

/// What stands behind the equals signs
fn values_of(lines: &str) -> Vec<String> {
    let value = |text: String| text.split_once(" = ").map(|(_, value)| value.to_string());
    printed(&format!("{BLOCK}{lines}"))
        .into_iter()
        .filter_map(value)
        .collect()
}

#[test]
fn a_box_becomes_a_tray_a_cover_and_a_plate() {
    let lines = "let tray = block.shell(open: top, wall: 2mm)?
let _tray = dbg((tray.volume() / 1mm3).round())
let _same = dbg(tray.bounds().size())
let closed = block.hollow(wall: 2mm)?
let _closed = dbg((closed.volume() / 1mm3).round())
let cover = block.shell_around(open: faces().facing(-Z), wall: 2mm)?
let _cover = dbg(cover.bounds().size())
let _found = dbg(block.shell(open: block.find_faces(top)?, wall: 2mm)?.volume() == tray.volume())
let room = block.offset(0.2mm)?
let _room = dbg((room.bounds().size().x / 1mm * 10).round())
let plate = block.thicken(top, thickness: 3mm)?
let _plate = dbg((plate.volume() / 1mm3).round())
let taller = block.move_faces(top, distance: 5mm)?
let _taller = dbg((taller.volume() / 1mm3).round())
let wider = block.move_faces(top, distance: 5mm, others: 1mm)?
let _wider = dbg((wider.volume() / 1mm3).round())";
    assert_eq!(
        values_of(lines),
        [
            // 60 * 40 * 20 without 56 * 36 * 18, and then without 56 * 36 * 16
            "11712",
            "(60mm, 40mm, 20mm)",
            "15744",
            "(64mm, 44mm, 22mm)",
            "true",
            "604",
            "7200",
            "60000",
            // 62 * 42 * 26
            "67704",
        ]
    );
}

#[test]
fn a_grid_makes_what_the_exact_way_cannot_and_says_so() {
    let lines = "let _way = dbg(match block.any_shell(open: top, wall: 2mm)?.way { .Exact => \"exact\", .Grid(cell, error, left_out) => \"grid\" })
let _solid = dbg((block.any_hollow(wall: 2mm)?.solid.volume() / 1mm3).round())
let _around = dbg(block.any_shell_around(open: top, wall: 2mm)?.solid.bounds().size())
let _offset = dbg(match block.any_offset(1mm)?.way { .Exact => 0mm, .Grid(error, ..) => error })";
    assert_eq!(
        values_of(lines),
        ["exact", "15744", "(64mm, 44mm, 22mm)", "0mm"]
    );
}

#[test]
fn a_wall_without_room_says_what_to_change() {
    let source = Source::new(
        "example.bcad",
        around(&format!("{BLOCK}dbg(block.hollow(wall: 15mm)?)")),
    );
    let outcome = run_with(&source, &[]);
    let told = errors(&outcome);
    let [problem] = &told[..] else {
        panic!("one error: {told:?}");
    };
    let text = problem.render(&source);
    assert!(text.contains("error[no_wall_room]"), "{text}");
    assert_eq!(problem.hint.as_deref(), Some("use a smaller size"));
}

/// A pipe from round to oval as other programs write it, with 12 long pairs of facets
fn jagged_pipe() -> String {
    let mut text = String::from("v 0 0 0\nv 0 0 40\n");
    for i in 0..12 {
        let (y, x) = sin_cos_degrees(30.0 * f64::from(i));
        let (low, high) = ([12.0 * x, 12.0 * y], [7.0 * x, 22.0 * y]);
        text += &format!("v {} {} 0\nv {} {} 40\n", low[0], low[1], high[0], high[1]);
    }
    for i in 0..12 {
        let (a, b) = (3 + 2 * i, 3 + 2 * ((i + 1) % 12));
        let (over, next) = (a + 1, b + 1);
        text += &format!("f 1 {b} {a}\nf 2 {over} {next}\nf {a} {b} {next}\nf {a} {next} {over}\n");
    }
    text
}

#[test]
fn an_uneven_wall_is_refused_and_a_grid_builds_it() {
    let pipe = "let pipe = file.read_obj(unit: .Millimeter)?.solid()?
let top = faces().facing(Z)
";
    let file = jagged_pipe();
    let refused = told_with(
        file.as_bytes(),
        &format!("{pipe}let _wall = dbg(pipe.shell_around(open: top, wall: 2.4mm)?)"),
    )
    .expect_err("the wall would be uneven");
    assert!(refused.contains("error[no_exact_wall]"), "{refused}");
    assert!(
        refused.contains("hint: `any_shell_around` builds it on a grid"),
        "{refused}"
    );
    let lines = "let made = pipe.any_shell_around(open: top, wall: 2.4mm)?
let _way = dbg(match made.way { .Exact => false, .Grid(cell, error, ..) => cell <= 1.2mm && error < 0.6mm })
let _solid = dbg(made.solid.grid_error() > 0mm)";
    assert_eq!(
        told_with(file.as_bytes(), &format!("{pipe}{lines}")).expect("a grid has room"),
        ["true", "true"]
    );
}
