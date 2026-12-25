//! The largest round that fits on edges, and what limits it

use feruscad_kernel::{EdgeError, FilletRoom, LargestEdge, NoEdgeRoom, Solid, V3, v3};

use super::support::{STANDARD, assert_near, assert_no_room, cornered, round, sound, stood};
use super::walls::sharp_prism;

/// The largest round on some edges, and where it has no more room
#[track_caller]
fn limit_on(s: &Solid, places: &[V3], most: f64) -> (f64, V3) {
    let edges = s.edges_at(places).unwrap();
    match s.fillet_room(&edges, most, STANDARD).unwrap() {
        FilletRoom::Limited { radius, at } => (radius, at),
        FilletRoom::Enough => panic!("{most} mm have room"),
    }
}

/// Whether a place lies on the line along x at this y and z, from x = `from` to `to`
fn lies_on(p: V3, [y, z]: [f64; 2], [from, to]: [f64; 2]) -> bool {
    (p.y - y).abs() < 3e-5 && (p.z - z).abs() < 3e-5 && p.x > from - 3e-5 && p.x < to + 3e-5
}

#[test]
fn the_room_for_a_round_on_one_edge_is_the_smaller_face_beside_it() {
    let part = stood(20.0, 10.0, 6.0);
    let edge = [v3(10.0, 0.0, 6.0)];
    // the round may take the whole side, which is 6 mm high
    let (radius, at) = limit_on(&part, &edge, 9.0);
    assert_near(radius, 6.0, 0.07);
    assert!(lies_on(at, [0.0, 6.0], [0.0, 20.0]), "{at:?}");
    // what it names works, and 0.1 mm more does not
    sound(round(&part, &edge, radius));
    assert_no_room(round(&part, &edge, radius + 0.1));
    let edges = part.edges_at(&edge).unwrap();
    let room = part.fillet_room(&edges, 5.0, STANDARD).unwrap();
    assert_eq!(room, FilletRoom::Enough);
}

#[test]
fn two_rounds_share_the_face_between_them() {
    // 10 mm for both, so 5 mm for each, although one alone could have 6
    let edges = [v3(10.0, 0.0, 6.0), v3(10.0, 10.0, 6.0)];
    let (radius, at) = limit_on(&stood(20.0, 10.0, 6.0), &edges, 5.9);
    assert_near(radius, 5.0, 0.06);
    let is_on = |y| lies_on(at, [y, 6.0], [0.0, 20.0]);
    assert!(is_on(0.0) || is_on(10.0), "{at:?}");
}

#[test]
fn the_place_of_the_tight_edge_is_found_among_edges_with_room() {
    // a step of 2 mm on a block with much room elsewhere
    let part = stood(40.0, 30.0, 20.0)
        .union(&cornered(10.0, 10.0, 2.0, v3(15.0, 10.0, 20.0)))
        .unwrap();
    let edges = [
        v3(0.0, 0.0, 10.0),
        v3(40.0, 0.0, 10.0),
        v3(20.0, 10.0, 22.0),
        v3(0.0, 30.0, 10.0),
        v3(40.0, 30.0, 10.0),
    ];
    let (radius, at) = limit_on(&part, &edges, 8.0);
    assert_near(radius, 2.0, 0.03);
    assert!(lies_on(at, [10.0, 22.0], [15.0, 25.0]), "{at:?}");
}

#[test]
fn two_rounds_that_stop_each_other_name_their_corner() {
    // both rounds stay on the triangle until their lines meet on its short side: a quarter of its
    // height of 38.73
    let part = sharp_prism();
    let tip = v3(0.0, 1500.0_f64.sqrt(), 30.0);
    let sides = [-5.0, 5.0].map(|x| v3(x, 0.5 * tip.y, 30.0));
    let (radius, at) = limit_on(&part, &sides, 15.0);
    assert_near(radius, 0.25 * tip.y, 0.11);
    assert!(at.distance_to(tip) < 1e-9, "{at:?}");
}

#[test]
fn a_room_that_cannot_be_is_refused() {
    let part = stood(20.0, 10.0, 6.0);
    let edge = part.edges_at(&[v3(10.0, 0.0, 6.0)]).unwrap();
    for most in [0.0, -1.0, 0.01, f64::INFINITY, f64::NAN] {
        let room = part.fillet_room(&edge, most, STANDARD);
        assert_eq!(room, Err(EdgeError::BadSize), "{most}");
    }
    // no round of 0.01 mm fits on a sheet half as thick
    let sheet = stood(20.0, 10.0, 0.005);
    let edge = sheet.edges_at(&[v3(10.0, 0.0, 0.005)]).unwrap();
    let room = sheet.fillet_room(&edge, 1.0, STANDARD);
    let is_refused = matches!(
        room,
        Err(EdgeError::NoRoom(NoEdgeRoom {
            largest: LargestEdge::NotFound,
            ..
        }))
    );
    assert!(is_refused, "{room:?}");
}
