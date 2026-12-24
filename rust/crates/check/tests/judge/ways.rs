//! Distances and movements between parts

use std::f64::consts::PI;

use crate::asking::{cup, expect_right, expect_told, expect_wrong, lathe, shifted, told, wrongs};
use crate::shapes::{Shape, all, block, moved};

const CUBE: [f64; 3] = [10.0; 3];

fn cube(x: f64, y: f64) -> Shape {
    block(CUBE, [x, y, 0.0])
}

#[test]
fn distances_and_movements_between_parts() {
    // a pin of 7.6 mm in the hole of the cup, 0.5 mm above its floor
    let pin = lathe(&[(0.0, 0.0), (3.8, 0.0), (3.8, 20.0), (0.0, 20.0)]);
    let parts = [("cup", cup()), ("pin", shifted(&pin, [0.0, 0.0, 3.5]))];
    expect_right(
        &parts,
        "gap cup pin 0.2
gap all min 0.15
free pin slide 0 0 30
free pin turn 360 around z 0 0 min 0.1
stopped pin slide +-3 0 0
stopped pin slide 0 0 -2 after 0.5
gap cup pin min 1 when pin slide 0 0 20
part pin
bounds -3.8 -3.8 3.5 to 3.8 3.8 23.5
part cup, pin
bodies 1
part cup + pin
air at 0 0 from 3 to 3.5
volume 3300 to 4300",
    );
    expect_wrong(
        &parts,
        &[
            (
                "gap cup pin 0.4",
                "cup and pin are 0.2 mm apart at 3.694, 1.25, 12",
            ),
            (
                "gap cup pin max 0.1",
                "cup and pin are 0.2 mm apart at 3.694, 1.25, 12",
            ),
            (
                "free pin slide 0 0 -2",
                "pin slide 0, 0, -2: pin runs into cup after 0.55 mm, at 3.742, -0.618, 2.995",
            ),
            (
                "free pin turn 360 around z 0 0 min 0.3",
                "pin turn 360: pin and cup are 0.2 mm apart after 0 degrees, at 3.694, 1.25, 12",
            ),
            (
                "stopped pin slide 0 0 30",
                "pin slide 0, 0, 30: nothing stops it",
            ),
            (
                "stopped pin slide 0 0 -2 after 1",
                "pin slide 0, 0, -2: pin runs into cup after 0.51 mm, at 3.742, -0.618, 2.995",
            ),
            (
                "gap all min 0 when pin slide 3 0 0",
                "cup and pin overlap at 6.734, -0.67, 11.995",
            ),
        ],
    );
}

#[test]
fn a_gap_that_no_pair_keeps_is_wrong() {
    let parts = [
        ("a", block([1.0; 3], [0.0; 3])),
        ("b", block([1.0; 3], [11.0, 0.0, 0.0])),
    ];
    expect_wrong(
        &parts,
        &[
            ("gap all max 1", "a and b are more than 2 mm apart"),
            ("gap all 1", "a and b are more than 2.05 mm apart"),
            ("gap all 1 to 3", "a and b are more than 4 mm apart"),
        ],
    );
    expect_right(&parts, "gap all min 9\ngap all 9 to 11\ngap all max 10.1");
}

#[test]
fn each_body_of_a_part_counts_where_parts_meet() {
    // one body touches the wall of the block b, or stays away from it, and the other one lies inside of b
    let b = block([40.0, 30.0, 30.0], [10.0, -10.0, -10.0]);
    for x in [0.0, -2.0] {
        let parts = [
            ("a", all(&[cube(x, 0.0), cube(30.0, 0.0)])),
            ("b", b.clone()),
        ];
        for line in ["gap a b min 0", "gap b a min 0"] {
            expect_told(&parts, line, &["FAIL ", " overlap at 3"]);
        }
        expect_told(
            &parts,
            "free a slide -1 0 0",
            &["FAIL ", " runs into b after 0 mm, at 3"],
        );
    }
    expect_right(
        &[("a", cube(0.0, 0.0)), ("b", b)],
        "gap a b 0\nfree a slide -1 0 0",
    );
}

#[test]
fn a_part_with_open_edges_is_not_measured_also_where_no_name_says_that_it_is_in_the_way() {
    let mut open = cube(30.0, 0.0);
    open.truncate(11);
    let said = told(
        &[("a", cube(0.0, 0.0)), ("b", open)],
        "free a slide 25 0 0\ngap a b min 0",
    );
    for line in ["1 free a slide 25 0 0", "2 gap a b min 0"] {
        assert!(
            said.contains(&format!("FAIL    {line}\n          b has open edges")),
            "{said}"
        );
    }
}

#[test]
fn how_far_a_part_slides_has_the_tolerance_of_a_length() {
    let parts = [("a", cube(0.0, 0.0)), ("b", cube(15.0, 0.0))];
    expect_right(
        &parts,
        "stopped a slide 20 0 0 after 5
stopped a slide 20 0 0 after 5.5 within 0.6
within 0.6
stopped a slide 20 0 0 after 5.5",
    );
    for line in [
        "stopped a slide 20 0 0 after 4.1",
        "stopped a slide 20 0 0 after 5.9",
        "within 0.05\nstopped a slide 20 0 0 after 5.5",
    ] {
        expect_told(&parts, line, &["FAIL "]);
    }
    expect_told(
        &parts,
        "gap a b 5 when a slide 2 0 0, a slide 0 1 0",
        &["`a` moves twice here"],
    );
}

fn slab(x: (f64, f64), y: (f64, f64), z: (f64, f64)) -> Shape {
    block([x.1 - x.0, y.1 - y.0, z.1 - z.0], [x.0, y.0, z.0])
}

fn spun(shape: &Shape, degrees: f64) -> Shape {
    let (s, c) = (degrees * PI / 180.0).sin_cos();
    moved(shape, |[x, y, z]| [x * c - y * s, x * s + y * c, z])
}

/// An arm that turns around z above a floor, with a fin of 0.1 mm that goes down to `low`
///
/// Its two bodies leave a gap between them, since a clean file has no faces that cross
fn arm(low: f64) -> Shape {
    all(&[
        slab((-5.0, 50.0), (-5.0, 5.0), (5.0, 10.0)),
        slab((42.0, 48.0), (-0.05, 0.05), (low, 4.9)),
    ])
}

/// A floor with a nose of 0.1 mm at an angle, which is 1 mm high
fn floor_with_nose(degrees: f64) -> Shape {
    let nose = slab((44.0, 46.0), (-0.05, 0.05), (0.1, 1.0));
    all(&[
        slab((-100.0, 100.0), (-100.0, 100.0), (-5.0, 0.0)),
        spun(&nose, degrees),
    ])
}

#[test]
fn a_turn_finds_a_thin_nose_anywhere_on_its_way() {
    // the fin and the nose share a place for a quarter of a degree, which steps of some degrees go over
    for at in [3.3, 47.1, 91.7, 178.0, 179.9] {
        for low in [0.0, 0.4] {
            let parts = [("arm", arm(low)), ("floor", floor_with_nose(at))];
            let (from, to) = (at - 0.2, at - 0.1);
            expect_right(
                &parts,
                &format!("stopped arm turn 180 around z 0 0 after {from} to {to}"),
            );
            expect_told(
                &parts,
                "free arm turn 180 around z 0 0",
                &["arm runs into floor after"],
            );
            // the other way around, and far beyond it
            let (least, most) = (360.0 - at - 0.2, 360.0 - at - 0.1);
            expect_right(
                &parts,
                &format!(
                    "stopped arm turn -360 around z 0 0 after {least} to {most}\nfree arm turn {from} around z 0 0"
                ),
            );
        }
    }
    expect_wrong(
        &[("arm", arm(1.05)), ("floor", floor_with_nose(91.7))],
        &[
            (
                "stopped arm turn 180 around z 0 0",
                "arm turn 180: nothing stops it",
            ),
            (
                "stopped arm turn 720 around z 0 0",
                "arm turn 720: nothing stops it",
            ),
        ],
    );
}

#[test]
fn a_turn_tells_how_close_it_comes_to_a_thin_nose() {
    let parts = [("arm", arm(1.05)), ("floor", floor_with_nose(91.7))];
    expect_right(&parts, "free arm turn 180 around z 0 0 min 0.04");
    expect_told(
        &parts,
        "free arm turn 180 around z 0 0 min 0.1",
        &["FAIL ", "arm and floor are 0.0"],
    );
    // a gap that is too small by a hair counts too
    let parts = [("arm", arm(1.099)), ("floor", floor_with_nose(91.7))];
    let said = "arm and floor are 0.099 mm apart after 91.";
    expect_told(
        &parts,
        "free arm turn 180 around z 0 0 min 0.1",
        &["FAIL ", said],
    );
    expect_right(&parts, "free arm turn 180 around z 0 0 min 0.0985");
}

#[test]
fn a_part_that_begins_slowly_and_gets_faster_is_not_lost() {
    // the slide takes back what the turn does at first, so the sled stands almost still and then leaves
    let sled = slab((9999.95, 10000.05), (-0.05, 0.05), (0.0, 1.0));
    let bed = all(&[
        slab((9999.0, 10001.0), (-1.0, 1.0), (-5.0, 0.0)),
        slab((9999.5, 9999.7), (-0.2, 0.2), (0.1, 0.9)),
    ]);
    let parts = [("sled", sled), ("bed", bed)];
    let way = "sled turn 180 around z 0 0 slide 0 -31415.92653589793 0";
    expect_right(&parts, &format!("stopped {way} after 0.4 to 0.5"));
    let said = wrongs(&parts, &format!("free {way}"));
    assert!(said.contains("sled runs into bed after 0.4"), "{said}");
}

#[test]
fn a_slide_finds_a_thin_nose_anywhere_on_its_way() {
    let sled = all(&[
        slab((0.0, 20.0), (-5.0, 5.0), (4.0, 8.0)),
        slab((19.9, 20.0), (-5.0, 5.0), (0.0, 3.9)),
    ]);
    for at in [21.03, 97.41, 219.0, 319.9] {
        let bed = all(&[
            slab((-10.0, 400.0), (-20.0, 20.0), (-5.0, 0.0)),
            slab((at, at + 0.1), (0.0, 10.0), (0.1, 3.0)),
        ]);
        let parts = [("sled", sled.clone()), ("bed", bed)];
        let (far, half) = (at - 20.0, (at - 20.0) / 2.0);
        expect_right(
            &parts,
            &format!(
                "stopped sled slide 300 0 0 after {far} within 0.05\nfree sled slide {far} 0 0"
            ),
        );
        expect_told(
            &parts,
            "free sled slide 300 0 0",
            &["sled runs into bed after"],
        );
        // both move, and meet in the middle
        expect_right(
            &parts,
            &format!("free sled slide {half} 0 0, bed slide {} 0 0", -half),
        );
        expect_told(
            &parts,
            "free sled slide 200 0 0, bed slide -200 0 0",
            &["sled runs into bed after"],
        );
        // it goes over the nose
        expect_right(&parts, "free sled slide 300 0 0 when sled slide 0 0 3.2");
    }
}
