//! Parts that move, through the calls of a model

use std::f64::consts::{PI, SQRT_2};

use feruscad::{
    Assembly, Axis, BevelOptions, Direction, FaultCode, FaultPlace, Follow, Gear, GearOptions,
    Length, Motion, Move, Part, PlanetaryBase, PlanetaryOptions, PlanetarySetOptions, Point3,
    Pushed, Quantity, Solid, StepDriveOptions, ToothLean, degrees, mm,
};
use feruscad_trig::acos;

fn at(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(mm(x), mm(y), mm(z))
}

fn block(size: [f64; 3], middle: Point3) -> Solid {
    let [x, y, z] = size.map(mm);
    Solid::block(x, y, z, middle).unwrap()
}

#[track_caller]
fn assert_near(found: Length, wanted: f64, slack: f64) {
    assert!((found - mm(wanted)).abs() < mm(slack), "{found:?}");
}

/// A gate of 40 x 2 x 20 mm that turns around z at one of its ends
fn gate() -> Solid {
    block([40.0, 2.0, 20.0], at(20.0, 0.0, 10.0))
}

#[test]
fn a_turn_is_proven_free_up_to_a_thin_wall_and_no_farther() {
    // a wall of 0.03 mm stands across x = 0, where the far corner of the gate comes by
    let wall = block([0.03, 20.0, 20.0], at(0.0, 30.0, 10.0));
    let swing = |to: f64| {
        Motion::new(degrees(0.0), degrees(to))
            .and_then(|m| m.with_moving("gate", &gate(), &[Follow::around(Direction::Z)]))
            .and_then(|m| m.with_still("wall", &wall))
            .unwrap()
    };
    assert_eq!(swing(80.0).check(mm(0.2)), Ok(()));
    let fault = swing(180.0).check(mm(0.0)).unwrap_err();
    assert_eq!(fault.code, FaultCode::Collides);
    assert_eq!(fault.subject, "gate, wall");
    // the side of the gate is 1 mm ahead of its middle, and the wall starts 20 mm from the axis
    let met = &swing(180.0).collisions().unwrap()[0];
    let wanted = 90.0 - (1.015_f64 / 20.0).to_degrees();
    assert!(
        (met.at - degrees(wanted)).abs() < degrees(0.01),
        "{:?}",
        met.at
    );
    let Some(FaultPlace::Space(place)) = fault.place else {
        panic!("{fault}")
    };
    assert_near(place.y, 20.0, 0.1);
}

#[test]
fn a_gap_that_gets_too_small_is_told_with_its_place_and_size() {
    // a drawer slides 100 mm, and a rib leaves 0.25 mm above it halfway
    let drawer = block([50.0, 30.0, 10.0], at(0.0, 0.0, 0.0));
    let rib = block([1.0, 30.0, 5.0], at(75.0, 0.0, 7.75));
    let slide = Motion::new(mm(0.0), mm(100.0))
        .and_then(|m| m.with_moving("drawer", &drawer, &[Pushed::along(Direction::X)]))
        .and_then(|m| m.with_still("rib", &rib))
        .unwrap();
    assert_eq!(slide.check(mm(0.24)), Ok(()));
    let fault = slide.check(mm(0.3)).unwrap_err();
    assert_eq!(fault.code, FaultCode::TooClose);
    assert_eq!(fault.required, Some(Quantity::from(mm(0.3))));
    let closest = slide.closest().unwrap().unwrap();
    assert_near(closest.gap, 0.25, 0.011);
    assert_eq!((&*closest.first, &*closest.second), ("drawer", "rib"));
    assert!(closest.at >= mm(49.0) && closest.at <= mm(100.0));
}

#[test]
fn a_nut_follows_the_way_that_its_screw_turns() {
    // a post at the rim of a disk goes up by 2 mm for each turn, and a shelf is 7 mm above it
    let post = block([2.0, 2.0, 2.0], at(10.0, 0.0, 0.0));
    let shelf = block([60.0, 60.0, 2.0], at(0.0, 0.0, 9.0));
    let up = Follow::Slide {
        along: Direction::Z,
        per_turn: mm(2.0),
    };
    let climb = Motion::new(degrees(0.0), degrees(1440.0))
        .and_then(|m| m.with_moving("post", &post, &[Follow::around(Direction::Z), up]))
        .and_then(|m| m.with_still("shelf", &shelf))
        .unwrap();
    let met = climb.closest().unwrap().unwrap();
    assert!(
        (met.at - degrees(3.5 * 360.0)).abs() < degrees(0.1),
        "{met:?}"
    );
    // the same the other way around: the drive is the way up, and the post turns with it
    let turn = Pushed::Turn {
        around: Axis::from(Direction::Z),
        per_turn: mm(2.0),
    };
    let climb = Motion::new(mm(0.0), mm(8.0))
        .and_then(|m| m.with_moving("post", &post, &[turn, Pushed::along(Direction::Z)]))
        .and_then(|m| m.with_still("shelf", &shelf))
        .unwrap();
    assert_near(climb.closest().unwrap().unwrap().at, 7.0, 0.001);
}

#[test]
fn a_part_on_a_path_is_followed_between_its_places() {
    // a block goes along half a wave of 10 mm, and a pin stands in its way at the top of it
    let block_there = block([4.0, 4.0, 4.0], at(0.0, 0.0, 0.0));
    let wave = |x: Length| {
        let angle = std::f64::consts::PI * x.in_mm() / 60.0;
        // a parabola through the same three points
        let high = 4.0 * angle * (PI - angle) / (PI * PI);
        Move::shift(Point3::new(x, mm(10.0 * high), mm(0.0)))
    };
    let run = |pin: f64| {
        let post = Solid::cylinder(mm(0.5), mm(10.0), at(30.0, pin, -5.0)).unwrap();
        Motion::new(mm(0.0), mm(60.0))
            .and_then(|m| m.with_path("block", &block_there, wave))
            .and_then(|m| m.with_still("pin", &post))
            .unwrap()
    };
    assert_eq!(run(13.0).check(mm(0.4)), Ok(()));
    assert_eq!(
        run(12.0).check(mm(0.0)).unwrap_err().code,
        FaultCode::Collides
    );
    let jump = |x: Length| Move::shift(at(if x > mm(20.0) { 5.0 } else { 0.0 }, 0.0, 0.0));
    let fault = Motion::new(mm(0.0), mm(60.0))
        .and_then(|m| m.with_path("block", &block_there, jump))
        .unwrap_err();
    assert_eq!(fault.code, FaultCode::BadMove);
}

#[test]
fn parts_that_slide_on_each_other_are_proven_as_well() {
    let floor = block([200.0, 40.0, 5.0], at(0.0, 0.0, -2.5));
    let sled = block([20.0, 20.0, 5.0], at(-80.0, 0.0, 2.5));
    let slide = |floor: &Solid| {
        Motion::new(mm(0.0), mm(150.0))
            .and_then(|m| m.with_moving("sled", &sled, &[Pushed::along(Direction::X)]))
            .and_then(|m| m.with_still("floor", floor))
            .and_then(|m| m.with_touching("sled", "floor", mm(0.0)))
            .unwrap()
    };
    assert_eq!(slide(&floor).check(mm(0.1)), Ok(()));
    let rests = slide(&floor)
        .check_rest(&["floor"], Direction::Z, mm(0.05))
        .unwrap();
    assert_eq!((&*rests[0].part, &*rests[0].onto), ("sled", "floor"));
    assert!(rests[0].sinks.abs() < mm(1e-9) && rests[0].climbs.abs() < mm(1e-9));
    // a rib of 0.05 mm stands up from the floor
    let ribbed = floor
        .join(&block([0.05, 40.0, 2.0], at(31.7, 0.0, 0.0)))
        .unwrap();
    let fault = slide(&ribbed).check(mm(0.1)).unwrap_err();
    assert_eq!(fault.code, FaultCode::Collides);
    let Some(FaultPlace::Space(place)) = fault.place else {
        panic!("{fault}")
    };
    assert_near(place.x, 31.7, 0.1);
}

#[test]
fn a_loose_part_that_climbs_falls_or_is_torn_away_is_told() {
    // the sled is 0.3 mm above a floor that rises by a ramp of 1 mm
    let ramp = block([200.0, 40.0, 5.0], at(0.0, 0.0, -2.5));
    let slope = feruscad::Path::start(feruscad::Point2::new(mm(0.0), mm(-1.0)))
        .and_then(|p| p.line(feruscad::Point2::new(mm(40.0), mm(1.0))))
        .and_then(|p| p.line(feruscad::Point2::new(mm(40.0), mm(-1.0))))
        .and_then(|p| p.close())
        .unwrap();
    let wedge = feruscad::Drawing::from(slope)
        .extrude(mm(40.0))
        .and_then(|s| {
            let upright = Move::turn(degrees(90.0), Direction::X);
            s.moved(upright.then(at(0.0, 20.0, 0.0)))
        })
        .unwrap();
    let floor = ramp.join(&wedge).unwrap();
    let sled = block([20.0, 20.0, 5.0], at(-80.0, 0.0, 4.0));
    let slide = |to: f64| {
        Motion::new(mm(0.0), mm(to))
            .and_then(|m| m.with_moving("sled", &sled, &[Pushed::along(Direction::X)]))
            .and_then(|m| m.with_still("floor", &floor))
            .unwrap()
    };
    // its front edge is at x = -70, and the ramp leaves the floor at x = 20
    let short = slide(80.0)
        .check_rest(&["floor"], Direction::Z, mm(0.05))
        .unwrap();
    assert_near(short[0].sinks, 1.5, 1e-6);
    let fault = slide(108.0)
        .check_rest(&["floor"], Direction::Z, mm(0.05))
        .unwrap_err();
    assert_eq!(fault.code, FaultCode::Climbs);
    assert_eq!(fault.subject, "sled, floor");
    // the front edge ends 18 mm up a slope of 1 in 20
    let climbed = fault
        .measured
        .and_then(|q| q.typed::<Length>().ok())
        .unwrap();
    assert_near(climbed, 0.9, 1e-3);
    let fault = slide(190.0)
        .check_rest(&["sled"], Direction::Z, mm(0.05))
        .unwrap_err();
    assert_eq!((fault.code, &*fault.subject), (FaultCode::Falls, "floor"));
    let fault = slide(10.0).with_joined("sled", "floor").unwrap_err();
    assert_eq!(
        (fault.code, &*fault.subject),
        (FaultCode::Torn, "sled, floor")
    );
}

#[test]
fn a_solid_tells_how_far_it_can_go() {
    let tray = block([40.0, 40.0, 10.0], at(0.0, 0.0, 0.0));
    let tray = tray
        .cut(&block([30.0, 30.0, 10.0], at(0.0, 0.0, 2.0)))
        .unwrap();
    // the lid has a skirt that reaches into the tray with 0.2 mm around it
    let lid = block([29.6, 29.6, 8.0], at(0.0, 0.0, 5.0));
    let others = [("tray", &tray)];
    let up = lid.play_along(&others, Direction::Z).unwrap();
    assert_eq!(up.stop, None);
    let side = lid.play_along(&others, Direction::X).unwrap();
    assert_near(side.travel, 0.2, 1e-3);
    assert_eq!(side.stop.unwrap().part, "tray");
    let turn = lid.play_around(&others, Direction::Z).unwrap();
    // a square of 29.6 mm turns in one of 30 mm until its corners meet the walls
    let half = 45.0 - acos(30.0 / (29.6 * SQRT_2)).to_degrees();
    assert!(
        (turn.travel - degrees(half)).abs() < degrees(0.01),
        "{:?} instead of {half}",
        turn.travel
    );
}

#[test]
fn an_assembly_moves_with_the_names_that_it_has() {
    let size = GearOptions::new(18, mm(2.0), mm(0.2));
    let small = Gear::external(&size, mm(5.0), None).unwrap();
    let lift = small.rack(8, mm(4.0)).unwrap();
    let all = lift.assembly("lift").unwrap();
    // one tooth of 18 is 20 degrees
    let run = Motion::new(degrees(0.0), degrees(20.0)).unwrap();
    let moving = [
        ("lift-first", &[Follow::around(Direction::Z)][..]),
        ("lift-second", &[lift.follow][..]),
    ];
    let run = run.with_assembly(&all, &moving).unwrap();
    assert_eq!(run.check(mm(0.17)), Ok(()));
    let missing = Motion::new(degrees(0.0), degrees(20.0))
        .unwrap()
        .with_assembly(&all, &[("lift-third", &[])]);
    assert_eq!(missing.unwrap_err().code, FaultCode::UnknownPart);
    // the drive tells the same motion. The back of the rack is at 18 + 2.5 + 4 mm, behind the front of
    // this wall
    assert_eq!(lift.check(mm(0.17)), Ok(()));
    let own = lift.motion(degrees(0.0), degrees(20.0)).unwrap();
    let wall = block([2.0, 60.0, 5.0], at(25.0, 0.0, 2.5));
    let met = own.with_still("wall", &wall).unwrap().check(mm(0.0));
    let fault = met.unwrap_err();
    assert_eq!(
        (fault.code, &*fault.subject),
        (FaultCode::Collides, "second, wall")
    );
}

#[test]
fn trains_sets_and_step_drives_prove_how_they_run() {
    let gears = PlanetaryOptions::new([18, 18], 3, mm(1.5), mm(5.0), mm(3.0));
    let train = gears.make(mm(0.2), None).unwrap();
    assert_eq!(train.check(mm(0.17)), Ok(()));
    let fault = train.check(mm(0.21)).unwrap_err();
    assert_eq!(fault.code, FaultCode::TooClose);

    let mut leaning = gears;
    leaning.lean = ToothLean::Herringbone {
        by: degrees(30.0),
        hand: feruscad::GearHand::Right,
    };
    let set = PlanetarySetOptions::new(leaning, mm(0.3)).make().unwrap();
    assert_eq!(set.check(), Ok(()));

    let steps = StepDriveOptions::new(6, mm(40.0), mm(5.0), mm(0.3))
        .make()
        .unwrap();
    assert_eq!(steps.check(mm(0.24)), Ok(()));
    assert_eq!(steps.check(mm(0.32)).unwrap_err().subject, "crank, wheel");
}

#[test]
fn motions_that_cannot_be_are_refused() {
    let part = block([1.0, 1.0, 1.0], at(0.0, 0.0, 0.0));
    let code = |made: feruscad::Result<_>| made.map(|_: Motion<Length>| ()).unwrap_err().code;
    let new = || Motion::new(mm(0.0), mm(10.0)).unwrap();
    assert_eq!(code(Motion::new(mm(1.0), mm(1.0))), FaultCode::OutOfRange);
    assert_eq!(code(Motion::new(mm(0.0), mm(1e9))), FaultCode::OutOfRange);
    let endless = Pushed::Turn {
        around: Direction::Z.into(),
        per_turn: mm(0.0),
    };
    assert_eq!(
        code(new().with_moving("a", &part, &[endless])),
        FaultCode::BadMove
    );
    let twice = new()
        .with_still("a", &part)
        .and_then(|m| m.with_still("a", &part));
    assert_eq!(code(twice), FaultCode::NameTaken);
    assert_eq!(
        code(new().with_touching("a", "b", mm(0.0))),
        FaultCode::UnknownPart
    );
    let two = new()
        .with_still("a", &part)
        .and_then(|m| m.with_still("b", &part.moved(at(3.0, 0.0, 0.0))?))
        .unwrap();
    assert_eq!(two.check(mm(-1.0)).unwrap_err().code, FaultCode::OutOfRange);
    assert_eq!(
        code(two.with_touching("a", "b", mm(-1.0))),
        FaultCode::OutOfRange
    );
    let group = Assembly::of(&Part::new("a", &part).unwrap()).unwrap();
    assert_eq!(
        code(
            new()
                .with_still("a", &part)
                .and_then(|m| m.with_assembly(&group, &[]))
        ),
        FaultCode::NameTaken
    );
}

#[test]
fn a_drive_moves_over_the_range_that_is_asked_for() {
    let size = GearOptions::new(20, mm(2.0), mm(0.2));
    let gear = Gear::external(&size, mm(6.0), None).unwrap();
    // a stop is 20 mm behind the end of a rack
    let lift = gear.rack(12, mm(4.0)).unwrap();
    let rack = lift.second.moved(lift.place).unwrap();
    let end = rack.bounds().high().y;
    let side = rack.bounds().low().x;
    let stop = Solid::block(
        mm(4.0),
        mm(5.0),
        mm(6.0),
        Point3::new(side + mm(2.0), end + mm(22.5), mm(3.0)),
    )
    .unwrap();
    let way = lift.turn_for(mm(20.0)).unwrap();
    let run = |share: f64| {
        lift.motion(degrees(0.0), way * share)
            .and_then(|m| m.with_still("stop", &stop))
            .unwrap()
    };
    assert_eq!(run(0.95).check(mm(0.1)), Ok(()));
    let met = run(1.2).check(mm(0.1)).unwrap_err();
    assert_eq!(
        (met.code, &*met.subject),
        (FaultCode::Collides, "second, stop")
    );
    // a wheel does not travel
    let pair = BevelOptions::new(16, 24, mm(2.0), mm(8.0), mm(0.2))
        .make()
        .unwrap();
    let fault = pair.drive.turn_for(mm(20.0)).unwrap_err();
    assert_eq!(fault.code, FaultCode::BadOptions);
}

#[test]
fn a_housing_stands_on_the_ring_or_on_the_carrier() {
    let train = PlanetaryOptions::new([18, 18], 3, mm(1.0), mm(4.0), mm(3.0))
        .make(mm(0.2), None)
        .unwrap();
    // a post between two planets, 18 mm from the axis
    let post = block([1.0, 1.0, 20.0], at(-18.0, 0.0, 0.0));
    let run = |base, to: f64| {
        train
            .motion(base, degrees(0.0), degrees(to))
            .and_then(|m| m.with_still("post", &post))
            .unwrap()
            .check(mm(0.1))
    };
    assert_eq!(run(PlanetaryBase::Carrier, 720.0), Ok(()));
    // the carrier goes a quarter as fast as the sun
    let fault = run(PlanetaryBase::Ring, 360.0).unwrap_err();
    assert_eq!(fault.code, FaultCode::Collides);
}

#[test]
fn the_sdk_returns_a_checkable_clearance_certificate() {
    use feruscad::motion_certificate::{Options, Outcome, verify};

    let block_at = |x, y| block([2.0; 3], at(x, y, 1.0));
    let motion = Motion::new(mm(0.0), mm(10.0))
        .unwrap()
        .with_moving(
            "slider",
            &block_at(0.0, 0.0),
            &[Pushed::along(Direction::X)],
        )
        .unwrap()
        .with_still("guide", &block_at(5.0, 4.0))
        .unwrap();
    let Outcome::Holds(certificate) = motion.certify_clearance(mm(1.5), Options::default()) else {
        panic!("expected a clearance certificate");
    };
    assert!(verify(&certificate));
    assert_eq!(certificate.claim.range, [0.0, 10.0]);
    assert_eq!(certificate.claim.gap, 1.5);
}

#[test]
fn a_split_part_with_an_internal_press_fit_can_be_certified() {
    use feruscad::motion_certificate::{Options, Outcome, verify};
    use feruscad::{Design, Fit, Joint, PartFit, Pins, Plane, Printer, Seam};

    let solid = block([60.0, 40.0, 20.0], Point3::ORIGIN);
    let pins = Pins {
        gap: Fit::Press.into(),
        ..Pins::default()
    };
    let cut = Plane::facing(Point3::ORIGIN, Direction::X).unwrap();
    let arm = Part::split(
        "arm",
        &solid,
        vec![Seam::new(cut, Joint::Pins(pins)).unwrap()],
    )
    .unwrap();
    let guide = Part::new("guide", &block([2.0; 3], at(5.0, 26.0, 0.0))).unwrap();
    let fit = PartFit::press(arm.pin(1).unwrap(), arm.piece(1).unwrap()).unwrap();
    assert_eq!(fit.parts(), [arm.name(), arm.name()]);
    let clearance = Motion::new(mm(0.0), mm(10.0))
        .unwrap()
        .with_part(&arm, &[Pushed::along(Direction::X)])
        .unwrap()
        .with_part(&guide, &[])
        .unwrap()
        .keeps_clear(mm(3.0))
        .unwrap();
    let design = Design::new(
        &Printer::unmeasured(),
        vec![arm, guide],
        vec![fit],
        vec![clearance],
    )
    .unwrap();
    let results = design.certify_motion(Options::default());
    let [result] = results.as_slice() else {
        panic!("expected one motion result");
    };
    let Outcome::Holds(certificate) = &result.outcome else {
        panic!("expected a clearance certificate, got {:?}", result.outcome);
    };
    assert!(verify(certificate));
}

#[test]
fn sampled_paths_are_outside_sdk_certification() {
    use feruscad::motion_certificate::{Options, Outcome, Unsupported};

    let motion = Motion::new(mm(0.0), mm(10.0))
        .unwrap()
        .with_path("on-path", &gate(), |x| {
            Move::shift(Point3::new(x, mm(0.0), mm(0.0)))
        })
        .unwrap()
        .with_still("fixed", &block([2.0; 3], at(0.0, 10.0, 1.0)))
        .unwrap();
    assert_eq!(
        motion.certify_clearance(mm(1.0), Options::default()),
        Outcome::Unsupported(Unsupported::Track)
    );
}
