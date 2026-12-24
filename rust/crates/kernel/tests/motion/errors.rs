use bloodcad_kernel::{Affine, Direction, screw_moves, v3};
use bloodcad_kernel::{Motion, MotionError, PartMove, PartPath, PlacementError, placement_at};

use super::super::*;

fn refused<T: std::fmt::Debug>(r: Result<T, MotionError>) -> MotionError {
    r.unwrap_err()
}

#[test]
fn a_motion_that_makes_no_sense_is_refused() {
    let cube = centered(10.0, 10.0, 10.0);
    for (from, to) in [
        (1.0, 1.0),
        (0.0, f64::INFINITY),
        (f64::NAN, 1.0),
        (-1e9, 0.0),
    ] {
        assert_eq!(refused(Motion::new(from, to)), MotionError::BadRange);
    }
    let one = Motion::new(0.0, 1.0)
        .and_then(|m| m.with_part("a", cube.clone(), &[]))
        .unwrap();
    let again = one.clone().with_part("a", cube.clone(), &[]);
    assert_eq!(refused(again), MotionError::SameName { name: "a".into() });
    for ratio in [f64::NAN, f64::INFINITY, 1e9] {
        let along = Direction::X;
        let lost = one
            .clone()
            .with_part("b", cube.clone(), &[PartMove::Slide { along, ratio }]);
        assert_eq!(refused(lost), MotionError::BadRatio);
    }
    let ghost = MotionError::NoSuchPart { name: "b".into() };
    assert_eq!(refused(one.clone().with_touching("a", "b", 0.05)), ghost);
    assert_eq!(refused(one.clone().with_joined("a", "b")), ghost);
    let two = one.with_part("b", cube, &[]).unwrap();
    for deep in [-0.1, f64::NAN] {
        let pressed = two.clone().with_touching("a", "b", deep);
        assert_eq!(refused(pressed), MotionError::BadSize);
    }
    for clearance in [-0.1, f64::NAN] {
        assert_eq!(told(&two, clearance), "bad size");
    }
    for accuracy in [0.0, 20.0, f64::NAN] {
        assert_eq!(refused(two.check(accuracy)), MotionError::BadSize);
    }
}

#[test]
fn a_place_beyond_the_reach_is_none() {
    let there = placement_at(&screw_moves(Z_AXIS, 3.0), 120.0).unwrap();
    let wanted = v3(-1.0, 3.0f64.sqrt(), 1.0);
    assert!((there.point(v3(2.0, 0.0, 0.0)) - wanted).len() < 1e-12);
    for lost in [f64::NAN, 1e9] {
        assert_eq!(
            placement_at(&[ALONG_X], lost),
            Err(PlacementError::OutOfReach)
        );
    }
}

#[test]
fn a_path_that_no_part_can_take_is_refused() {
    let brick = span((0.0, 10.0), (0.0, 10.0), (0.0, 10.0));
    let size = brick.bounds();
    let step = |v: f64| if v < 5.05 { 0.0 } else { 1.0 };
    let jump = PartPath::new(0.0, 10.0, size, |v| Affine::shift(v3(step(v), 0.0, 0.0)));
    match refused(jump) {
        MotionError::BadPath { value } => assert_near(value, 5.05, 0.01),
        e => panic!("{e}"),
    }
    let stretched = PartPath::new(0.0, 10.0, size, |v| {
        Affine::scale(1.0 + v, 1.0, 1.0, ORIGIN)
    });
    assert!(matches!(refused(stretched), MotionError::BadPath { .. }));
    let path = PartPath::new(0.0, 10.0, size, |v| Affine::shift(v3(v, 0.0, 0.0))).unwrap();
    // it belongs to another range
    let short = Motion::new(0.0, 5.0).unwrap();
    let other = short.with_path("a", brick, path);
    assert_eq!(refused(other), MotionError::BadRange);
    let none = PartPath::new(1.0, 1.0, size, |_| Affine::IDENTITY);
    assert_eq!(refused(none), MotionError::BadRange);
}

#[test]
fn joined_parts_move_alike() {
    let brick = span((0.0, 10.0), (0.0, 10.0), (0.0, 10.0));
    let size = brick.bounds();
    let start = || Motion::new(0.0, 10.0).unwrap();
    let slide = PartPath::new(0.0, 10.0, size, |v| Affine::shift(v3(v, 0.0, 0.0))).unwrap();
    let beside = shifted(&brick, v3(0.0, 20.0, 0.0));
    let torn = start()
        .with_path("a", brick.clone(), slide.clone())
        .and_then(|m| m.with_part("b", beside, &[]))
        .and_then(|m| m.with_joined("a", "b"));
    let (first, second) = ("a".to_owned(), "b".to_owned());
    assert_eq!(refused(torn), MotionError::Torn { first, second });
    // the same slide written in two ways is one motion, and so is a turn
    start()
        .with_path("a", brick.clone(), slide)
        .and_then(|m| m.with_part("b", brick.clone(), &[ALONG_X]))
        .and_then(|m| m.with_joined("a", "b"))
        .unwrap();
    let uneven = PartPath::new(0.0, 10.0, size, |v| Affine::turn_z(v * v)).unwrap();
    let whole = PartMove::Turn {
        around: Z_AXIS,
        ratio: 36.0,
    };
    let turns = start()
        .with_path("a", brick.clone(), uneven.clone())
        .and_then(|m| m.with_path("b", brick.clone(), uneven))
        .and_then(|m| m.with_part("c", brick.clone(), &[]))
        .and_then(|m| m.with_part("d", brick, &[whole]))
        .unwrap();
    turns.clone().with_joined("a", "b").unwrap();
    // a whole turn more is none, though it ends alike
    let around = turns.with_joined("c", "d");
    assert!(matches!(refused(around), MotionError::Torn { .. }));
}

#[test]
fn an_error_says_what_met_and_where_and_when() {
    let base = centered(10.0, 10.0, 10.0);
    let ring = around(v3(20.0, 0.0, 0.0), 2.0, 2.0, 2.0);
    let coming = against(0.0, -40.0, ("ring", &ring, &[ALONG_X]), ("base", &base));
    let words = |m: &Motion, clearance| {
        let e = m.check_clearance(clearance, FINE).unwrap_err();
        e.to_string()
    };
    let met = words(&coming, 0.0);
    assert!(met.starts_with("ring and base meet at (5, "), "{met}");
    assert!(met.ends_with(" when the drive is at -14"), "{met}");
    let beside = shifted(&ring, v3(0.0, 7.0, 0.0));
    let passing = against(0.0, -40.0, ("ring", &beside, &[ALONG_X]), ("base", &base));
    let near = words(&passing, 1.5);
    assert!(
        near.starts_with("ring and base are only 1 mm apart at ("),
        "{near}"
    );
    assert!(near.contains(", 5.5, "), "{near}");
    let long = MotionError::BadPath { value: 1200.0 }.to_string();
    assert!(long.ends_with(" 1200"), "{long}");
    let nothing = MotionError::BadPath { value: -0.00001 }.to_string();
    assert!(nothing.ends_with(" 0"), "{nothing}");
    let short = MotionError::BadPath { value: -0.25 }.to_string();
    assert!(short.ends_with(" -0.25"), "{short}");
}
