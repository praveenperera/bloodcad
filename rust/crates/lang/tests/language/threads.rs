//! Screw threads, on rods, in holes and on round walls

use bloodcad::{Hand, Point3, RidgeOptions, Solid, ThreadOptions, ThreadSize, mm};

use crate::exact::{assert_caught, assert_listed, assert_same, assert_wrong_unit};
use crate::model::printed;

fn size() -> ThreadSize {
    ThreadSize {
        diameter: mm(12.0),
        pitch: mm(2.0),
        length: mm(10.0),
        clearance: mm(0.4),
    }
}

/// The same as a model writes it
const WRITTEN: &str = "diameter: 12mm, pitch: 2mm, length: 10mm, clearance: 0.4mm";

#[test]
fn a_rod_and_its_hole_have_their_thread() {
    let usual = ThreadOptions::default();
    let other = ThreadOptions {
        crest: 0.2,
        root: 0.3,
        depth: Some(mm(0.8)),
        hand: Hand::Left,
        lead_in: !usual.lead_in,
    };
    let options = [
        (String::new(), usual),
        (
            format!(
                ", crest: 0.2, root: 0.3, depth: 0.8mm, hand: .Left, lead_in: {}",
                other.lead_in
            ),
            other,
        ),
    ];
    for (written, options) in options {
        assert_same(
            &format!("let made = threaded_rod({WRITTEN}{written})?"),
            &Solid::threaded_rod(size(), &options).unwrap(),
        );
        assert_same(
            &format!("let made = thread_cutter({WRITTEN}{written})?"),
            &Solid::thread_cutter(size(), &options).unwrap(),
        );
    }
}

#[test]
fn a_nut_does_not_touch_its_screw() {
    let block = Solid::block(
        mm(20.0),
        mm(20.0),
        mm(10.0),
        Point3::new(mm(0.0), mm(0.0), mm(5.0)),
    );
    let cutter = Solid::thread_cutter(size(), &ThreadOptions::default()).unwrap();
    let before = format!(
        "let block = box(width: 20mm, depth: 20mm, height: 10mm, center: (0mm, 0mm, 5mm))?
let made = block.cut(thread_cutter({WRITTEN})?)?"
    );
    assert_same(&before, &block.unwrap().cut(&cutter).unwrap());
    assert_caught(
        &format!("{before}\nlet rod = threaded_rod({WRITTEN})?"),
        "made.common(rod)",
        "NothingLeft",
    );
    // half a pitch further on they do meet
    let found = printed(&format!(
        "{before}\nlet off = threaded_rod({WRITTEN})?.moved(by: (0mm, 0mm, 1mm))?\nlet _meets = dbg(made.common(off)?.volume() > 10mm3)"
    ));
    assert!(found[0].ends_with("= true"), "{found:?}");
}

#[test]
fn a_ridge_winds_on_a_round_wall() {
    let ridge = |options| Solid::thread_ridge(mm(8.0), mm(3.0), mm(6.0), &options).unwrap();
    let written = "radius: 8mm, pitch: 3mm, height: 6mm";
    assert_same(
        &format!("let made = thread_ridge({written})?"),
        &ridge(RidgeOptions::default()),
    );
    assert_same(
        &format!(
            "let made = thread_ridge({written}, depth: 1mm, half_width: 1.2mm, crest: 0.2mm, hand: .Left, inward: true)?"
        ),
        &ridge(RidgeOptions {
            depth: Some(mm(1.0)),
            half_width: Some(mm(1.2)),
            crest: mm(0.2),
            hand: Hand::Left,
            inward: true,
        }),
    );
}

#[test]
fn a_thread_that_cannot_be_is_a_fault() {
    let rod = "threaded_rod(diameter: 12mm, pitch: 2mm, length: 0mm, clearance: 0.4mm)";
    assert_caught("", rod, "BadSize");
    let cutter = "thread_cutter(diameter: 12mm, pitch: 0mm, length: 10mm, clearance: 0.4mm)";
    assert_caught("", cutter, "BadSize");
    let ridge = "thread_ridge(radius: 8mm, pitch: 3mm, height: 0mm)";
    assert_caught("", ridge, "BadSize");
}

#[test]
fn a_wrong_unit_does_not_run() {
    for call in [
        "threaded_rod(diameter: 12mm, pitch: 2deg, length: 10mm, clearance: 0.4mm)",
        "threaded_rod(diameter: 12mm, pitch: 2mm, length: 10mm, clearance: 0.4mm, crest: 0.2mm)",
        "thread_cutter(diameter: 12mm, pitch: 2mm, length: 10mm2, clearance: 0.4mm)",
        "thread_cutter(diameter: 12mm, pitch: 2mm, length: 10mm, clearance: 0.4mm, depth: 1deg)",
        "thread_ridge(radius: 8mm, pitch: 3mm, height: 6deg)",
        "thread_ridge(radius: 8mm, pitch: 3mm, height: 6mm, crest: 0.2deg)",
    ] {
        assert_wrong_unit(&format!("let _made = {call}?"));
    }
}

#[test]
fn the_lists_show_every_thread() {
    for (name, words) in [
        (
            "threaded_rod",
            ["clearance: Length", "lead_in: Option<Bool>"],
        ),
        ("thread_cutter", ["pitch: Length", "hand: Option<Hand>"]),
        (
            "thread_ridge",
            ["half_width: Option<Length>", "inward: Option<Bool>"],
        ),
        ("Hand", ["Hand.Left", ""]),
    ] {
        assert_listed(name, &words);
    }
}
