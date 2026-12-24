//! What an answer promises, where single looks or corners would not tell

use bloodcad_kernel::trig::tan;
use bloodcad_kernel::{Motion, MotionError, cone};

use super::super::*;

/// Parts that do not move, or that all slide along x
fn all(parts: &[(&str, &Solid)], moves: &[PartMove], to: f64) -> Motion {
    let start = Motion::new(0.0, to).unwrap();
    parts.iter().fold(start, |m, (name, solid)| {
        let moves = if *name == "floor" { &[] } else { moves };
        m.with_part(name, (*solid).clone(), moves).unwrap()
    })
}

fn joined(parts: &[Solid]) -> Solid {
    let (first, more) = parts.split_first().unwrap();
    let one = |s: Solid, p: &Solid| s.union(p).unwrap();
    more.iter().fold(first.clone(), one)
}

#[test]
fn parts_that_may_touch_are_compared_when_they_stand_still_or_move_alike() {
    let cube = span((0.0, 10.0), (0.0, 10.0), (0.0, 10.0));
    let inside = centered(2.0, 2.0, 2.0);
    let crossed = [centered(100.0, 4.0, 4.0), centered(4.0, 100.0, 4.0)];
    // half in it, the same one, one all inside of the other, and bars whose corners are all outside
    let pairs = [
        (cube.clone(), shifted(&cube, v3(5.0, 0.0, 0.0))),
        (cube.clone(), cube.clone()),
        (shifted(&cube, v3(-5.0, -5.0, -5.0)), inside),
        (crossed[0].clone(), crossed[1].clone()),
    ];
    for (one, two) in &pairs {
        for moves in [&[][..], &[ALONG_X], &[SPIN]] {
            let m = all(&[("one", one), ("two", two)], moves, 10.0);
            let m = m.with_touching("one", "two", 0.05).unwrap();
            assert_eq!(hit(&m).value, 0.0);
            assert_eq!(m.collisions().unwrap().len(), 1);
            assert!(m.sinks("one", "two", 0.05).unwrap().is_some());
        }
    }
    // 0.04 mm are less than what is allowed, and 0.06 mm are more
    for (deep, meets) in [(0.0, false), (0.04, false), (0.06, true)] {
        let near = shifted(&cube, v3(10.0 - deep, 0.0, 0.0));
        let m = all(&[("one", &cube), ("two", &near)], &[], 1.0);
        let m = m.with_touching("one", "two", 0.05).unwrap();
        assert_eq!(!m.collisions().unwrap().is_empty(), meets, "{deep}");
    }
}

#[test]
fn a_gap_that_is_a_little_too_small_is_never_enough() {
    let post = span((10.0, 11.0), (0.0, 10.0), (0.0, 10.0));
    for asked in [0.5, 10.0] {
        for share in [0.905, 0.95, 0.99, 0.999_9, 1.0, 1.001, 1.05] {
            let gap = asked * share;
            let sled = span((0.0, 1.0), (10.0 + gap, 11.0 + gap), (0.0, 1.0));
            let m = against(0.0, 100.0, ("sled", &sled, &[ALONG_X]), ("post", &post));
            for accuracy in [asked / 10.0, 0.001] {
                match m.check_clearance(asked, accuracy) {
                    Ok(()) => assert!(share >= 1.0, "{gap} for {asked}"),
                    Err(MotionError::TooClose(a)) => {
                        assert!(share < 1.0, "{gap} for {asked}");
                        assert!(a.gap >= gap - 1e-9 && a.gap <= gap + accuracy, "{a:?}");
                    }
                    Err(e) => panic!("{e}"),
                }
            }
        }
    }
}

#[test]
fn the_first_gap_of_a_part_inside_another_one_is_none() {
    let outer = centered(20.0, 20.0, 20.0);
    let inner = centered(4.0, 4.0, 4.0);
    let m = against(0.0, 5.0, ("inner", &inner, &[ALONG_X]), ("outer", &outer));
    assert_eq!(m.first_gap("inner", "outer"), Ok(Some(0.0)));
    assert_eq!(m.first_gap("outer", "inner"), Ok(Some(0.0)));
}

/// A floor of 120 mm with a gap across the way from `hole.0` to `hole.1`, and a rib
fn floor_with(hole: Option<(f64, f64)>, rib: Option<(f64, f64, f64)>) -> Solid {
    let floor = |x| span(x, (-20.0, 40.0), (-2.0, 0.0));
    let mut parts = match hole {
        Some((from, to)) => vec![
            floor((-10.0, from)),
            floor((to, 120.0)),
            // a strip beside the way holds both ends together
            span((-10.0, 120.0), (-20.0, -10.0), (-2.0, 0.0)),
        ],
        None => vec![floor((-10.0, 120.0))],
    };
    if let Some((from, to, high)) = rib {
        parts.push(span((from, to), (-4.0, 4.0), (-1.0, high)));
    }
    joined(&parts)
}

#[test]
fn a_part_falls_into_a_hole_that_no_look_has_under_it() {
    let pin = span((-0.4, 0.0), (-1.0, 1.0), (0.5, 2.5));
    let slide = |hole| {
        let floor = floor_with(Some(hole), None);
        let parts = [("pin", &pin), ("floor", &floor)];
        let m = all(&parts, &[ALONG_X], 100.0);
        m.at_rest(&["floor"], Direction::Z, 0.1)
    };
    // the hole is as wide as 0.7 mm, and the looks are 1.39 mm apart
    for from in [0.3, 40.123, 99.0] {
        match slide((from, from + 0.7)) {
            Err(MotionError::Falls { name, value }) => {
                assert_eq!(name, "pin");
                assert!(value > from + 0.4 - 1e-3 && value < from + 0.7, "{value}");
            }
            other => panic!("{other:?}"),
        }
        // one side always holds the pin over a hole that is thinner than it
        let rests = slide((from, from + 0.3)).unwrap();
        assert_near(rests[0].sinks, 0.5, 1e-9);
        assert_near(rests[0].climbs, 0.0, 1e-9);
    }
}

#[test]
fn a_deeper_floor_between_two_looks_counts_as_a_climb() {
    // the pin goes 0.3 mm deeper there, so it climbs by that much on the way out
    let pin = span((-0.4, 0.0), (-1.0, 1.0), (0.5, 2.5));
    let floor = joined(&[
        floor_with(Some((50.2, 50.9)), None),
        span((50.0, 51.0), (-20.0, 40.0), (-2.0, -0.3)),
    ]);
    let m = all(&[("pin", &pin), ("floor", &floor)], &[ALONG_X], 100.0);
    let rests = m.at_rest(&["floor"], Direction::Z, 0.1).unwrap();
    assert_near(rests[0].sinks, 0.8, 1e-9);
    assert_near(rests[0].climbs, 0.3, 1e-9);
    // that is fine for somebody who says so
    let fine = m.at_rest(&["floor"], Direction::Z, 0.35).unwrap();
    assert!(fine[0].climbs <= 0.3 + 1e-9, "{fine:?}");
}

#[test]
fn a_climb_is_proven_to_what_was_asked_for_and_not_to_twice_that() {
    let sled = span((-0.3, 0.0), (-1.0, 1.0), (1.0, 3.0));
    for high in [0.05, 0.095, 0.105, 0.15, 0.19, 0.3] {
        let floor = floor_with(None, Some((0.3, 0.8, high)));
        let m = all(&[("sled", &sled), ("floor", &floor)], &[ALONG_X], 100.0);
        match m.at_rest(&["floor"], Direction::Z, 0.1) {
            Ok(rests) if high > 0.1 => assert_near(rests[0].climbs, high, 1e-9),
            Ok(rests) => assert!(rests[0].climbs <= high + 1e-9, "{rests:?}"),
            Err(e) => panic!("{high}: {e}"),
        }
    }
    // a rib that is nearly as high as that is neither refused nor let through
    let floor = floor_with(None, Some((0.3, 0.8, 0.1 - 1e-9)));
    let m = all(&[("sled", &sled), ("floor", &floor)], &[ALONG_X], 100.0);
    match m.at_rest(&["floor"], Direction::Z, 0.1) {
        Err(MotionError::CloseClimb { name, .. }) => assert_eq!(name, "sled"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn loose_parts_in_a_chain_do_not_climb_together_unseen() {
    // each part of the chain lies on the one before it a little closer than on the floor, and the
    // last one goes over the rib
    let c = span((-1.0, 1.0), (10.0, 20.0), (0.34, 1.0));
    let b = joined(&[
        span((-1.0, 1.0), (22.0, 26.0), (0.68, 2.0)),
        span((-1.0, 1.0), (10.0, 26.0), (1.35, 2.0)),
    ]);
    let a = joined(&[
        span((-0.3, 0.0), (-2.0, 2.0), (1.0, 3.0)),
        span((-0.3, 0.0), (-2.0, 26.0), (2.33, 3.0)),
    ]);
    for high in [0.0, 0.05, 0.15, 0.45] {
        let floor = floor_with(None, (high > 0.0).then_some((0.3, 0.8, high)));
        let parts = [("floor", &floor), ("c", &c), ("b", &b), ("a", &a)];
        let m = all(&parts, &[ALONG_X], 100.0);
        let rests = m.at_rest(&["floor"], Direction::Z, 0.1).unwrap();
        let a = rests.iter().find(|r| r.name == "a").unwrap();
        assert_near(a.sinks, 1.0, 1e-9);
        if high > 0.1 {
            assert_near(a.climbs, high, 1e-9);
        } else {
            assert!(a.climbs <= high + 1e-9, "{a:?}");
        }
    }
}

#[test]
fn parts_that_hook_into_each_other_do_not_lift_each_other() {
    // the tongue of q is in a slot of p with 0.25 mm above and below, and both stand on the floor
    let beam = |y, z| span((-0.3, 0.0), y, z);
    let p = joined(&[
        beam((-2.0, 2.0), (1.0, 2.0)),
        beam((-2.0, 14.0), (1.0, 1.5)),
        beam((10.0, 14.0), (2.5, 3.0)),
        beam((8.0, 10.0), (1.0, 3.0)),
    ]);
    let q = joined(&[
        beam((16.0, 20.0), (1.0, 2.25)),
        beam((10.0, 20.0), (1.75, 2.25)),
    ]);
    for (high, most) in [(0.3, 0.1), (0.55, 0.2), (0.6, 0.1), (0.0, 0.2), (0.0, 1.0)] {
        let floor = floor_with(None, (high > 0.0).then_some((0.3, 0.8, high)));
        let parts = [("floor", &floor), ("p", &p), ("q", &q)];
        let m = all(&parts, &[ALONG_X], 100.0);
        let rests = m.at_rest(&["floor"], Direction::Z, most).unwrap();
        let p = rests.iter().find(|r| r.name == "p").unwrap();
        assert_near(p.sinks, 1.0, 1e-9);
        assert_near(p.climbs, high, 1e-9);
    }
}

#[test]
fn a_press_fit_is_allowed_at_rest_too() {
    let floor = floor_with(None, None);
    let wall = span((-10.0, 120.0), (2.0, 5.0), (-1.0, 8.0));
    let floor = floor.union(&wall).unwrap();
    for (deep, is_fine) in [(0.04, true), (0.3, false)] {
        let sled = span((-3.0, 0.0), (-2.0, 2.0 + deep), (0.5, 3.0));
        let m = all(&[("sled", &sled), ("floor", &floor)], &[ALONG_X], 100.0);
        let m = m.with_touching("sled", "floor", 0.05).unwrap();
        match m.at_rest(&["floor"], Direction::Z, 0.1) {
            Ok(rests) => assert!(is_fine && rests[0].climbs < 1e-9, "{rests:?}"),
            Err(MotionError::Collision(_)) => assert!(!is_fine),
            Err(e) => panic!("{deep}: {e}"),
        }
    }
}

#[test]
fn bars_that_cross_run_into_each_other_at_rest() {
    let floor = span((-60.0, 60.0), (-60.0, 60.0), (-2.0, 0.0));
    let held = span((-50.0, 50.0), (-2.0, 2.0), (0.0, 4.0));
    let loose = span((-2.0, 2.0), (-50.0, 50.0), (0.0, 4.0));
    let parts = [("floor", &floor), ("held", &held), ("loose", &loose)];
    let m = all(&parts, &[], 1.0)
        .with_touching("loose", "floor", 0.0)
        .and_then(|m| m.with_touching("loose", "held", 0.0))
        .unwrap();
    match m.at_rest(&["floor", "held"], Direction::Z, 0.1) {
        Err(MotionError::Collision(a)) => {
            assert_eq!((&*a.first, &*a.second), ("held", "loose"));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_tip_of_a_dent_with_many_facets_stops_a_pin() {
    // a drill of 118 degrees and 22 mm leaves a tip around which no edge turns much
    let slope = tan(59.0 * std::f64::consts::PI / 180.0);
    let options = RoundOptions {
        at: v3(0.0, 0.0, 10.0 - 11.0 / slope),
        ..RoundOptions::default()
    };
    let drill = cone(0.0, 12.0, 12.0 / slope, options).unwrap();
    let ground = centered(40.0, 40.0, 20.0).cut(&drill).unwrap();
    let tip = options.at.z;
    let down = PartMove::Slide {
        along: Direction::Z.reversed(),
        ratio: 1.0,
    };
    for (deep, wide) in [(1.0, 1.2), (0.3, 0.36), (0.02, 0.024)] {
        let above = RoundOptions {
            at: v3(0.0, 0.0, tip + 1.0),
            ..RoundOptions::default()
        };
        let pin = cylinder(wide / 2.0, 30.0, above).unwrap();
        let m = Motion::new(0.0, 11.0)
            .and_then(|m| m.with_part("pin", pin, &[down]))
            .and_then(|m| m.with_part("ground", ground.clone(), &[]))
            .and_then(|m| m.with_touching("pin", "ground", deep))
            .unwrap();
        let met = m.collisions().unwrap();
        // the ball fits once the pin is as far below the tip as the ball is wide
        assert_eq!(met.len(), 1, "{deep}");
        assert_near(met[0].value, 1.0 + deep, 0.25 * deep + 0.01);
    }
}

#[test]
fn joined_parts_that_turn_a_thousand_times_between_looks_are_torn() {
    let bars = [centered(30.0, 2.0, 2.0), centered(2.0, 30.0, 2.0)];
    let turn = |ratio| PartMove::Turn {
        around: Z_AXIS,
        ratio,
    };
    let joined = |moves: &[PartMove]| {
        Motion::new(0.0, 360.0)
            .and_then(|m| m.with_part("one", bars[0].clone(), moves))
            .and_then(|m| m.with_part("two", bars[1].clone(), &[]))
            .and_then(|m| m.with_joined("one", "two"))
            .map(|_| ())
    };
    let torn = MotionError::Torn {
        first: "one".into(),
        second: "two".into(),
    };
    for ratio in [1.0, 100.0, 1000.0, 1e6] {
        assert_eq!(joined(&[turn(ratio)]), Err(torn.clone()), "{ratio}");
    }
    // the same way there and back is no way, however fast
    assert_eq!(joined(&[turn(3.0), turn(-3.0)]), Ok(()));
}

/// A block that is moved onto a floor 0.3 mm high from its side, and its lower face at `z`
fn onto_a_floor(z: f64, from: f64, moves: &[PartMove]) -> Motion {
    let floor = span((-20.0, 20.0), (-20.0, 20.0), (0.0, 0.3));
    let top = shifted(
        &span((0.0, 10.0), (-5.0, 5.0), (0.0, 5.0)),
        v3(from, 0.0, z),
    );
    Motion::new(0.0, 60.0)
        .unwrap()
        .with_part("floor", floor, &[])
        .unwrap()
        .with_part("top", top, moves)
        .unwrap()
}

#[test]
fn parts_touch_however_the_last_digits_of_their_places_were_summed() {
    let along = [PartMove::Slide {
        along: Direction::X.reversed(),
        ratio: 1.0,
    }];
    let summed = std::hint::black_box(0.1) + 0.2;
    assert!(summed > 0.3);
    let touching = [
        0.3,
        summed,
        0.3 + 1e-17,
        0.3 - 1e-17,
        0.3 + 1e-9,
        0.3 - 1e-9,
        0.3 + 5e-5,
        0.3 - 5e-5,
        0.3 - 2e-4,
    ];
    // it comes over the edge of the floor at 5, or lies on it from the start
    let ways = [(25.0, &along, 5.0), (0.0, &along, 0.0), (0.0, &[SPIN], 0.0)];
    for z in touching {
        for (from, moves, met) in ways {
            let m = onto_a_floor(z, from, moves);
            let is_met = |a: &Approach| (a.value - met).abs() < 2e-4 && a.gap == 0.0;
            let MotionReport::Collides(first) = m.check(0.01).unwrap() else {
                panic!("free at {z}")
            };
            assert!(is_met(&first), "{z} {first:?}");
            let all = m.collisions().unwrap();
            assert!(all.len() == 1 && is_met(&all[0]), "{z} {all:?}");
            for gap in [0.0, 0.05] {
                match m.check_clearance(gap, 0.001) {
                    Err(MotionError::Collision(a)) => assert!(is_met(&a), "{z} {a:?}"),
                    other => panic!("{z} {gap} {other:?}"),
                }
            }
        }
    }
    for (from, moves, _) in ways {
        let m = onto_a_floor(0.3 + 2e-4, from, moves);
        let MotionReport::Clear { closest: Some(a) } = m.check(1e-4).unwrap() else {
            panic!("met")
        };
        assert!((a.gap - 2e-4).abs() < 1e-9, "{a:?}");
        assert!(m.collisions().unwrap().is_empty());
        m.check_clearance(0.0, 0.001).unwrap();
        m.check_clearance(1.9e-4, 0.001).unwrap();
        assert!(matches!(
            m.check_clearance(0.05, 0.001),
            Err(MotionError::TooClose(_))
        ));
    }
}
