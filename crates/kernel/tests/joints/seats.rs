//! Seats of inserts, nuts and bearings

use std::f64::consts::PI;

use feruscad_kernel::{
    Axis, BearingSpec, InsertSizes, InsertSpec, NutSpec, NutWay, ORIGIN, Pocket, bearing_seat,
    insert_pocket, nut_pocket, split_bearing_seat,
};

use super::super::*;

pub(super) fn insert() -> InsertSpec {
    InsertSpec::new(InsertSizes {
        diameter: 4.6,
        length: 5.7,
        hole: 4.0,
        thread: 3.0,
    })
}

#[test]
fn a_melted_insert_goes_all_the_way_in() {
    let p = insert_pocket(insert()).unwrap();
    assert_sound(&p.joint, 0.0);
    // it holds by what it melts, which is a ring between both diameters
    let shared = shared_volume(p.joint.first(), &placed(&p.joint));
    assert_near(shared, PI * (2.3 * 2.3 - 2.0 * 2.0) * 5.7, 1.0);
}

/// A nut in its pocket is stopped before it has turned by 20 degrees to either side
#[track_caller]
fn assert_cannot_turn(p: &Pocket, around: Axis) {
    let turn = [PartMove::Turn { around, ratio: 1.0 }];
    for to in [20.0, -20.0] {
        let m = pair(0.0, to, p.joint.first(), placed(&p.joint), &turn);
        assert!(met(&m).is_some());
    }
}

#[test]
fn nuts_slide_in_from_the_side_and_cannot_turn() {
    for screw in [3.0, 8.0] {
        for nut in [NutSpec::hex(screw), NutSpec::square(screw)] {
            let nut = nut.unwrap();
            let p = nut_pocket(nut).unwrap();
            let hole = 2.0 * EIGHTH * (screw / 2.0 + 0.15 + 0.01);
            assert_sound(&p.joint, hole * (nut.grip + nut.tip));
            let around = Axis {
                through: p.joint.place().point(ORIGIN),
                direction: Direction::Y,
            };
            assert_cannot_turn(&p, around);
        }
    }
    assert_eq!(NutSpec::hex(3.5), None);
    assert_eq!(NutSpec::square(3.5), None);
}

#[test]
fn nuts_go_in_from_behind_and_cannot_turn() {
    let (hex, square) = (NutSpec::hex(4.0).unwrap(), NutSpec::square(6.0).unwrap());
    let way = NutWay::Along;
    for nut in [
        NutSpec {
            way,
            tip: 0.0,
            ..hex
        },
        NutSpec { way, ..square },
    ] {
        let p = nut_pocket(nut).unwrap();
        assert_sound(&p.joint, 0.0);
        assert_cannot_turn(&p, Axis::default());
    }
    // an M4 nut of 7 x 3.2 mm with 0.15 mm around it and below it, over 2 mm with a hole of 4.32 mm.
    // The room is a prism of 7.3 mm across its flats
    let p = nut_pocket(NutSpec {
        way,
        tip: 0.5,
        ..hex
    })
    .unwrap();
    let b = p.joint.first().bounds();
    assert_near(b.high.z, 2.0 + 0.15 + 3.2 + 0.5, 1e-9);
    assert_near(b.high.x, 7.3 / 3.0f64.sqrt() + 1.6, 1e-9);
    let gone = 4.0 * b.high.x * b.high.x * b.high.z - p.joint.first().volume();
    let room = 7.3 * 7.3 * 3.0f64.sqrt() / 2.0 * 3.85;
    assert_near(gone, room + PI * 2.16 * 2.16 * 2.0, 0.1);
}

#[test]
fn bearings_sit_on_their_outer_ring() {
    for spec in [BearingSpec::B608, BearingSpec::B623] {
        assert_sound(&bearing_seat(spec).unwrap().joint, 0.0);
    }
}

#[test]
fn a_bearing_sits_between_two_halves_that_part_along_its_shaft() {
    let p = split_bearing_seat(BearingSpec::B608).unwrap();
    assert_sound(&p.joint, 0.0);
    // a radius of 11 mm, 0.1 mm of air, 0.01 mm for facets and 2.4 mm of wall
    let b = p.joint.first().bounds();
    assert_near(b.high.x, 13.51, 1e-9);
    assert_near(b.high.y, 7.2 + 4.8, 1e-9);
    assert_near(b.high.z, 13.51, 1e-9);
    // half of a room of 22.22 x 7.2 mm, and half of a hole of 18.5 mm through both walls
    let gone = 27.02 * 12.0 * 13.51 - p.joint.first().volume();
    let seat = 11.11 * 11.11 * 7.2 + 9.25 * 9.25 * 4.8;
    assert_near(gone, PI / 2.0 * seat, 3.0);
    // the middle of the bearing lies in the split, halfway along the seat
    let middle = p.joint.place().point(v3(0.0, 0.0, 3.5));
    assert!((middle - v3(0.0, 6.0, 13.51)).len() < 1e-9, "{middle:?}");

    // a hole of 12 mm on both sides instead
    let tight = split_bearing_seat(BearingSpec {
        hole: Some(12.0),
        ..BearingSpec::B608
    });
    let tight = tight.unwrap().cutter.volume();
    assert_near(tight, PI * (11.11 * 11.11 * 7.2 + 36.0 * 6.8), 5.0);

    // a shaft that ends here leaves the wall at +y closed, but for a recess of 0.5 mm
    let blind = split_bearing_seat(BearingSpec {
        closed: true,
        ..BearingSpec::B608
    });
    let blind = blind.unwrap().joint;
    assert_sound(&blind, 0.0);
    let is_inside = |y| blind.first().contains(v3(0.0, y, 13.4));
    assert_eq!([10.2, 10.0, 0.1].map(is_inside), [true, false, false]);
}

#[test]
fn a_bearing_seat_takes_the_hole_that_it_is_given() {
    let hole = Some(14.0);
    let j = bearing_seat(BearingSpec {
        hole,
        ..BearingSpec::B608
    });
    let j = j.unwrap().joint;
    assert_sound(&j, 0.0);
    let is_inside = |x| j.first().contains(v3(x, 0.0, 1.0));
    assert_eq!([6.9, 7.1].map(is_inside), [false, true]);
    // the floor of 2.4 mm keeps 1.9 mm under the recess
    let blind = bearing_seat(BearingSpec {
        closed: true,
        ..BearingSpec::B608
    });
    let blind = blind.unwrap().joint;
    assert_sound(&blind, 0.0);
    let inside =
        [(0.0, 1.8), (0.0, 2.0), (9.4, 2.3)].map(|(x, z)| blind.first().contains(v3(x, 0.0, z)));
    assert_eq!(inside, [true, false, true]);
}
