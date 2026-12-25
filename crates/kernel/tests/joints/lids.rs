//! Lids that screw onto a neck

use feruscad_kernel::{Axis, Hand, ORIGIN, ScrewLidSizes, ScrewLidSpec, screw_lid, screw_moves};

use super::super::*;
use super::refusals::said;

fn jar() -> ScrewLidSpec {
    ScrewLidSpec {
        pitch: 2.5,
        ..ScrewLidSpec::new(ScrewLidSizes {
            diameter: 14.0,
            height: 5.0,
        })
    }
}

#[test]
fn a_lid_goes_on_over_its_whole_thread_and_holds() {
    let j = screw_lid(jar()).unwrap();
    let [way] = j.way_in() else {
        panic!("a lid goes on in one movement");
    };
    // two turns and the gap above the flange
    assert_near(way.from, 360.0 * 5.5 / 2.5, 1e-9);
    assert_verdict(&j, "ok");
}

#[test]
fn a_lid_with_a_left_thread_goes_on_the_other_way() {
    let j = screw_lid(ScrewLidSpec {
        hand: Hand::Left,
        ..jar()
    })
    .unwrap();
    assert_near(j.way_in()[0].from, -360.0 * 5.5 / 2.5, 1e-9);
    assert_verdict(&j, "ok");
}

#[test]
fn a_lid_keeps_its_gap_and_jams_if_it_is_turned_the_wrong_way() {
    let j = screw_lid(jar()).unwrap();
    let lid = placed(&j);
    assert_near(gap(j.first(), &lid), 0.25, 1e-3);
    // a straight pull is stopped by the flanks, once the lid has closed the gap across them and what
    // facets add to it
    let up = slide(Direction::Z);
    let stopped = met(&pair(0.0, 1.0, j.first(), lid.clone(), &up)).unwrap();
    let slant = std::f64::consts::SQRT_2;
    assert!(
        stopped > 0.25 * slant && stopped < 0.261 * slant,
        "{stopped}"
    );
    let wrong = screw_moves(Axis::default(), -2.5);
    assert!(met(&pair(0.0, 360.0, j.first(), lid, &wrong)).is_some());
}

#[test]
fn a_lid_in_a_closed_box_was_never_put_there() {
    let j = screw_lid(jar()).unwrap();
    // room for the open lid above the neck, and a roof over it
    for (roof, want) in [(true, "blocked 0"), (false, "ok")] {
        let walls = boxed(40.0, 40.0, 24.0, v3(-20.0, -20.0, 0.0));
        let high = if roof { 21.0 } else { 40.0 };
        let room = boxed(36.0, 36.0, high, v3(-18.0, -18.0, 1.0));
        let own = walls.cut(&room).unwrap();
        let shut = j.join(JointHalf::First, &own).unwrap();
        assert_verdict(&shut, want);
        // straight down into the box first
        assert_eq!(shut.way_in().len(), 2);
    }
}

#[test]
fn lids_that_cannot_be_printed_or_do_not_hold_are_refused() {
    let lid = jar();
    for (spec, want) in [
        (lid, "made"),
        (
            ScrewLidSpec {
                clearance: 0.0,
                ..lid
            },
            "small clearance",
        ),
        (ScrewLidSpec { wall: 0.4, ..lid }, "small wall"),
        (ScrewLidSpec { pitch: 1.0, ..lid }, "small pitch"),
        (ScrewLidSpec { height: 3.0, ..lid }, "small height"),
        (
            ScrewLidSpec {
                diameter: f64::NAN,
                ..lid
            },
            "bad diameter",
        ),
        (
            ScrewLidSpec {
                diameter: 6.0,
                ..lid
            },
            "small opening of the neck",
        ),
        (
            ScrewLidSpec {
                diameter: 20.0,
                pitch: 10.1,
                height: 16.0,
                ..lid
            },
            "large pitch",
        ),
        // the crests would pass each other
        (
            ScrewLidSpec {
                clearance: 0.4,
                ..lid
            },
            "no hold",
        ),
    ] {
        assert_eq!(said(screw_lid(spec)), want, "{spec:?}");
    }
}

/// A round ring that stands on z = 0
fn ring(inside: f64, outside: f64, high: f64) -> Solid {
    let whole = round(outside, high, ORIGIN, Direction::Z);
    if inside == 0.0 {
        return whole;
    }
    let hole = round(inside, high + 2.0, v3(0.0, 0.0, -1.0), Direction::Z);
    whole.cut(&hole).unwrap()
}

/// Nothing of the thread gets into the floor or the wall of a lid
#[track_caller]
fn assert_whole(spec: ScrewLidSpec) {
    let (wall, tall) = (spec.wall, spec.height + spec.wall);
    let j = screw_lid(spec).unwrap();
    let lid = j.second();
    assert_on_bed(lid, "lid");
    let size = lid.bounds();
    assert_near(size.high.z, tall, 1e-9);
    // a wall around the thread, with room for the facets on both sides of it
    let edge = size.high.x;
    let inside = edge - 0.02;
    for solid in [
        ring(edge - wall + 0.03, inside, tall),
        ring(0.0, inside, wall),
    ] {
        let missing = solid.volume() - shared_volume(lid, &solid);
        assert!(
            missing < 1e-6 * solid.volume(),
            "{missing} mm³ of {} are gone: {:?}",
            solid.volume(),
            solid.cut(lid).map(|s| s.bounds())
        );
    }
    // and not a thicker floor than asked for
    let drill = boxed(1.0, 1.0, tall + 2.0, v3(-0.5, -0.5, -1.0));
    assert_near(shared_volume(lid, &drill), wall, 1e-9);
}

#[test]
fn the_floor_and_the_wall_of_a_lid_stay_whole() {
    assert_whole(jar());
    let jar = jar();
    assert_whole(ScrewLidSpec {
        diameter: 40.0,
        pitch: 6.0,
        height: 12.0,
        wall: 0.8,
        clearance: 0.4,
        ..jar
    });
    assert_whole(ScrewLidSpec {
        diameter: 100.0,
        pitch: 50.0,
        height: 75.0,
        wall: 0.8,
        ..jar
    });
}

/// What the Booleans round off once took up to 0.00001 mm of the gap, and the check then refused the
/// lid
#[test]
fn a_lid_of_any_size_keeps_all_of_the_gap_that_was_asked_for() {
    for (diameter, pitch, height, wall, clearance, hand) in [
        (61.443, 4.14, 14.03, 1.76, 0.1994, Hand::Left),
        (61.671, 2.47, 4.1, 1.36, 0.2151, Hand::Right),
        (61.552, 2.62, 9.02, 1.6, 0.0927, Hand::Left),
        (57.82172, 4.219684, 6.706991, 1.453427, 0.332662, Hand::Left),
        (
            30.322904,
            4.311122,
            9.303951,
            3.403874,
            0.200735,
            Hand::Right,
        ),
        (44.0, 3.0, 10.0, 1.6, 0.25, Hand::Right),
    ] {
        let j = screw_lid(ScrewLidSpec {
            diameter,
            pitch,
            height,
            wall,
            clearance,
            hand,
        })
        .unwrap();
        let [way] = j.way_in() else {
            panic!("a lid goes on in one movement");
        };
        // the facets of both threads meet in another way at every place of a turn
        for part in 0..12 {
            let back = f64::from(part) * 0.7 * way.from.signum();
            let lid = j.second().moved(way.at(back).map()).unwrap();
            let gap = gap(j.first(), &lid);
            assert!(
                gap >= clearance,
                "{gap} instead of {clearance}, {back} back"
            );
        }
    }
}

/// The flat ends of the cones that open the thread once left ledges of 0.01 mm there, which nothing
/// held up
#[test]
fn nothing_hangs_over_beside_the_thread_of_a_lid() {
    for (diameter, pitch, height, wall, clearance) in [
        (57.82172, 4.219684, 6.706991, 1.453427, 0.332662),
        (30.322904, 4.311122, 9.303951, 3.403874, 0.200735),
        (39.559968, 2.702074, 6.071495, 3.85636, 0.103864),
        (59.864672, 5.456002, 12.248086, 1.007997, 0.281767),
        (29.270539, 4.806236, 14.967971, 2.462584, 0.45146),
    ] {
        for hand in [Hand::Left, Hand::Right] {
            let j = screw_lid(ScrewLidSpec {
                diameter,
                pitch,
                height,
                wall,
                clearance,
                hand,
            })
            .unwrap();
            assert_prints(&j, 0.0);
        }
    }
}

#[test]
fn steep_threads_keep_their_gap_too() {
    for (diameter, pitch, clearance) in [
        (20.0, 6.0, 0.25),
        (20.0, 10.0, 0.25),
        (40.0, 12.0, 1.0),
        (40.0, 20.0, 0.25),
        (100.0, 50.0, 0.25),
    ] {
        let spec = ScrewLidSpec {
            diameter,
            pitch,
            clearance,
            height: 1.5 * pitch,
            ..jar()
        };
        let j = screw_lid(spec).unwrap();
        // and no more than what the Booleans may round off
        let gap = gap(j.first(), &placed(&j));
        assert!(gap >= clearance && gap < clearance + 1e-4, "{gap}");
    }
}
