//! Places that turn and move a part, and the maps that are none

use bloodcad_kernel::{
    Affine, Direction, ORIGIN, Placement, PlacementError, Plane, PlaneName, V3, v3,
};

/// Compares maps by where they carry the origin and two unit points
#[track_caller]
fn assert_same_place(a: Placement, b: Placement, slack: f64) {
    for p in [ORIGIN, v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0)] {
        assert!((a.point(p) - b.point(p)).len() <= slack, "{a:?} {b:?}");
    }
}

fn turned_and_moved(turn: Affine, by: V3) -> Placement {
    Placement::new(turn.then(Affine::shift(by))).unwrap()
}

#[test]
fn a_placement_turns_moves_and_leads_back() {
    let place = turned_and_moved(Affine::turn_z(90.0), v3(5.0, 0.0, 1.0));
    assert_eq!(place.point(v3(2.0, 0.0, 0.0)), v3(5.0, 2.0, 1.0));
    assert_eq!(place.direction(Direction::X), Direction::Y);
    let tipped = place.then(turned_and_moved(Affine::turn_x(37.0), v3(-3.0, 8.0, 200.0)));
    assert_same_place(tipped.then(tipped.inverse()), Placement::STILL, 1e-13);
    assert_same_place(tipped.inverse().then(tipped), Placement::STILL, 1e-13);
    let side = Plane::named(PlaneName::Yz, 4.0).unwrap();
    assert_eq!(Placement::onto(side).point(v3(1.0, 2.0, 3.0)).x, 7.0);
}

#[test]
fn a_placement_has_the_numbers_of_a_3mf_transform() {
    let place = turned_and_moved(Affine::turn_z(90.0), v3(5.0, 6.0, 7.0));
    let wanted = [0.0, 1.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 5.0, 6.0, 7.0];
    assert_eq!(place.numbers(), wanted);
}

#[test]
fn maps_that_change_the_part_are_not_placements() {
    let sheared = Affine {
        y: v3(0.001, 1.0, 0.0),
        ..Affine::IDENTITY
    };
    for (map, wanted) in [
        (
            Affine::scale(2.0, 1.0, 1.0, ORIGIN),
            PlacementError::NotRigid,
        ),
        (
            Affine::scale(-1.0, 1.0, 1.0, ORIGIN),
            PlacementError::NotRigid,
        ),
        (sheared, PlacementError::NotRigid),
        (
            Affine::shift(v3(0.0, f64::NAN, 0.0)),
            PlacementError::OutOfReach,
        ),
        (Affine::shift(v3(0.0, 0.0, 2e6)), PlacementError::OutOfReach),
    ] {
        assert_eq!(Placement::new(map).err(), Some(wanted), "{map:?}");
    }
}

#[test]
fn a_shift_out_of_reach_is_no_placement() {
    assert_eq!(
        Placement::shift(v3(1.0, 2.0, 3.0)).unwrap().point(ORIGIN),
        v3(1.0, 2.0, 3.0)
    );
    for by in [v3(0.0, f64::NAN, 0.0), v3(0.0, 0.0, 2e6)] {
        assert_eq!(Placement::shift(by), Err(PlacementError::OutOfReach));
    }
}
