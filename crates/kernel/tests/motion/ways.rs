//! Whole ways of parts that touch, past things that are thinner than any step

use feruscad_kernel::play_of;

use super::super::*;

/// A plate on a fin of 0.1 mm, whose front is at 40 mm
fn plate() -> Solid {
    span((20.0, 40.0), (5.0, 15.0), (4.0, 8.0))
        .union(&span((39.9, 40.0), (5.0, 15.0), (0.0, 5.0)))
        .unwrap()
}

/// A long floor with a wall across the way
fn floor(at: f64, thin: f64) -> Solid {
    span((-100.0, 1200.0), (-50.0, 50.0), (-5.0, 0.0))
        .union(&span((at, at + thin), (0.0, 20.0), (-1.0, 3.0)))
        .unwrap()
}

#[test]
fn a_thin_wall_stops_a_part_that_slides_along_the_floor() {
    for (at, thin) in [
        (50.03, 0.1),
        (61.27, 0.025),
        (99.85, 0.05),
        (1031.7, 0.02),
        (1031.7, 1.0),
    ] {
        let floor = floor(at, thin);
        let run = play_of(&plate(), &[("floor", &floor)], ALONG_X).unwrap();
        assert!(run.stop.is_some(), "{at} {thin}: {run:?}");
        // the fin of the plate has to be 0.02 mm deep in the wall before that shows
        assert_near(run.travel, at - 40.0, 0.021);
        let slide = Motion::new(0.0, 1000.0)
            .and_then(|m| m.with_part("floor", floor, &[]))
            .and_then(|m| m.with_part("plate", plate(), &[ALONG_X]))
            .unwrap();
        let sink = slide.sinks("plate", "floor", 0.02).unwrap().unwrap();
        assert_near(sink.value, at - 40.0, 0.021);
        assert_near(sink.place.x, at, 0.021);
        // the same for parts that may touch, and for all parts that meet
        let slide = slide.with_touching("floor", "plate", 0.0).unwrap();
        let Ok(MotionReport::Collides(hit)) = slide.check(0.01) else {
            panic!("{at} {thin}")
        };
        assert_eq!(hit.value, sink.value);
        assert_eq!(slide.collisions().unwrap(), [hit]);
    }
}

#[test]
fn a_floor_without_a_wall_in_the_way_is_proven_free() {
    let far = floor(1100.0, 0.1);
    let slide = Motion::new(0.0, 1000.0)
        .and_then(|m| m.with_part("floor", far.clone(), &[]))
        .and_then(|m| m.with_part("plate", plate(), &[ALONG_X]))
        .unwrap();
    assert_eq!(slide.sinks("floor", "plate", 0.02), Ok(None));
    // they touch from the start on, which only counts for parts that may not
    assert!(matches!(slide.check(0.01), Ok(MotionReport::Collides(_))));
    let slide = slide.with_touching("floor", "plate", 0.0).unwrap();
    assert_eq!(slide.check(0.01), Ok(MotionReport::Clear { closest: None }));
    // a wall beside the way holds nobody up either
    let beside = span((-100.0, 1200.0), (-50.0, 50.0), (-5.0, 0.0))
        .union(&span((500.0, 500.1), (15.0, 20.0), (-1.0, 3.0)))
        .unwrap();
    let run = play_of(&plate(), &[("floor", &beside)], ALONG_X).unwrap();
    assert_eq!((run.stop, run.travel), (None, 1180.0));
}

#[test]
fn a_thin_nose_stops_an_arm_that_turns_on_the_floor() {
    let arm = span((-5.0, 45.0), (-5.0, 5.0), (4.0, 8.0))
        .union(&span((38.0, 42.0), (-0.05, 0.05), (0.0, 5.0)))
        .unwrap();
    for at in [3.3, 91.7, 178.0, 179.9, 355.0] {
        let nose = span((39.0, 41.0), (-0.0125, 0.0125), (-1.0, 3.0))
            .moved(Affine::turn_z(at))
            .unwrap();
        let floor = span((-60.0, 60.0), (-60.0, 60.0), (-5.0, 0.0))
            .union(&nose)
            .unwrap();
        for (ratio, wanted) in [(1.0, at), (-1.0, 360.0 - at)] {
            let going = PartMove::Turn {
                around: Z_AXIS,
                ratio,
            };
            let run = play_of(&arm, &[("floor", &floor)], going).unwrap();
            assert!(run.stop.is_some(), "{at}: {run:?}");
            // both together are 0.0625 mm wide to each side, which is 0.09 degrees at 40 mm
            let half = 0.0625 / 40.0 * 180.0 / std::f64::consts::PI;
            assert_near(run.travel, wanted - half, 0.035);
        }
    }
}

#[test]
fn a_pin_that_fills_its_hole_turns_until_it_is_pressed_in_too_deep() {
    let round = |radius: f64| {
        let options = RoundOptions {
            tolerance: Tolerance::new(0.004, 15.0).unwrap(),
            ..RoundOptions::default()
        };
        cylinder(radius, 10.0, options).unwrap()
    };
    let ring = round(8.0).cut(&round(5.0)).unwrap();
    let turn = |pin: f64| {
        Motion::new(0.0, 360.0)
            .and_then(|m| m.with_part("pin", round(pin), &[SPIN]))
            .and_then(|m| m.with_part("ring", ring.clone(), &[]))
            .unwrap()
    };
    assert_eq!(turn(5.0).sinks("pin", "ring", 0.02), Ok(None));
    let tight = turn(5.3);
    let sink = tight.sinks("pin", "ring", 0.02).unwrap().unwrap();
    assert_eq!(sink.value, 0.0);
    let out = v3(sink.place.x, sink.place.y, 0.0).len();
    assert!(out > 5.0 && out < 5.3, "{sink:?}");
    // the pin is 0.3 mm deep in its ring, and what is nearly as deep as asked for counts too
    assert_eq!(tight.sinks("pin", "ring", 0.34), Ok(None));
    assert!(tight.sinks("pin", "ring", 0.28).unwrap().is_some());
    let pressed = tight.with_touching("ring", "pin", 0.34).unwrap();
    assert_eq!(
        pressed.check(0.01),
        Ok(MotionReport::Clear { closest: None })
    );
}

#[test]
fn a_depth_that_nobody_can_prove_is_refused() {
    let slide = Motion::new(0.0, 10.0)
        .and_then(|m| m.with_part("floor", floor(50.0, 1.0), &[]))
        .and_then(|m| m.with_part("plate", plate(), &[ALONG_X]))
        .unwrap();
    for deep in [0.0, 0.019, -1.0, f64::NAN, 1e9] {
        assert_eq!(
            slide.sinks("plate", "floor", deep),
            Err(MotionError::BadSize)
        );
    }
    assert_eq!(
        slide.sinks("plate", "plate", 0.02),
        Err(MotionError::BadSize)
    );
    let name = "ghost".to_owned();
    assert_eq!(
        slide.sinks("ghost", "floor", 0.02),
        Err(MotionError::NoSuchPart { name })
    );
}

#[test]
fn a_part_at_rest_that_runs_into_a_rib_is_told_and_one_that_is_lifted_too() {
    // the fin of the plate stands on the floor, and a wall is in its way
    let wall = |high: f64| {
        span((-100.0, 1200.0), (-50.0, 50.0), (-5.0, 0.0))
            .union(&span((431.7, 431.725), (0.0, 20.0), (-1.0, high)))
            .unwrap()
    };
    let slide = |plate: Solid, high: f64| {
        Motion::new(0.0, 1000.0)
            .and_then(|m| m.with_part("floor", wall(high), &[]))
            .and_then(|m| m.with_part("plate", plate, &[ALONG_X]))
            .and_then(|m| m.with_touching("plate", "floor", 0.0))
            .unwrap()
    };
    match slide(plate(), 1.0).at_rest(&["floor"], Direction::Z, 0.05) {
        Err(MotionError::Collision(hit)) => {
            assert_eq!((&*hit.first, &*hit.second), ("floor", "plate"));
            assert_near(hit.value, 391.7, 0.021);
            assert_near(hit.place.x, 431.7, 0.021);
        }
        other => panic!("{other:?}"),
    }
    // from 2 mm above the floor it goes down all the way, and the wall lifts it by its own height
    let above = shifted(&plate(), v3(0.0, 0.0, 2.0));
    let rests = slide(above, 1.0)
        .at_rest(&["floor"], Direction::Z, 0.05)
        .unwrap();
    assert_near(rests[0].sinks, 2.0, 1e-9);
    assert_near(rests[0].climbs, 1.0, 1e-9);
    assert_near(rests[0].value, 391.7, 0.2);
}
