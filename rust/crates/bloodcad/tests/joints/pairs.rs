//! Two halves with parts of your own

use bloodcad::{
    BallJointOptions, BallJointSizes, BayonetOptions, BayonetSizes, BoltLatchOptions,
    BoltLatchSizes, BoxHingeOptions, BoxHingeSizes, Direction, DovetailOptions, DovetailSizes,
    FaultCode, FlatHingeOptions, FlatHingeRange, FlatHingeSizes, Force, HingeOptions, HingePin,
    HingeSizes, Length, Motion, Move, Pressure, Pushed, Quantity, ScrewLidOptions, ScrewLidSizes,
    SnapFitOptions, SnapFitSizes, SnapLatchOptions, SnapLatchSizes, SnapRingOptions, SnapRingSizes,
    SnapTongueOptions, SnapTongueSizes, SpringMaterial, degrees, mm,
};

use super::super::*;

fn hinge(length: f64, pin: f64, leaf: f64, thickness: f64) -> HingeOptions {
    HingeOptions::new(HingeSizes {
        length: mm(length),
        pin: mm(pin),
        leaf: mm(leaf),
        thickness: mm(thickness),
    })
}

/// The last place of a movement
fn end(j: &JointPair) -> Move {
    let [_, end] = j.travel().unwrap().ends();
    end
}

#[test]
fn a_case_prints_in_one_piece_and_folds() {
    let j = HingeOptions {
        clearance: mm(0.3),
        ..hinge(40.0, 5.0, 8.0, 2.4)
    }
    .print_in_place()
    .unwrap();
    let floor = boxed([40.0, 30.0, 2.4], [0.0, -36.0, 0.0]);
    let lid = boxed([40.0, 30.0, 2.4], [0.0, 6.0, 0.0]);
    let whole = j
        .join_first(&floor)
        .and_then(|j| j.join_second(&lid))
        .unwrap();
    whole.check().unwrap();
    assert_made(&whole, [40.0, 40.1, 8.2]);
    assert!(whole.is_in_place() && whole.extra().is_none());
    assert_near(whole.clearance(), 0.3, 1e-12);
    // the lid ends over the floor, 30 mm in front of the leaf
    let shut = whole.second().moved(end(&whole)).unwrap();
    assert_near(shut.bounds().low().y, -36.0, 0.01);
    let way = whole.travel().unwrap().turn().unwrap();
    assert_eq!(way.range(), [degrees(0.0), degrees(180.0)]);
    let nearest = whole.motion(&way).unwrap().closest().unwrap().unwrap();
    assert!((mm(0.289)..mm(0.31)).contains(&nearest.gap), "{nearest:?}");
}

#[test]
fn a_cabinet_opens_on_a_pin_that_is_glued() {
    let j = hinge(30.0, 3.0, 10.0, 2.0).with_glued_pin().unwrap();
    let door = boxed([30.0, 40.0, 2.0], [0.0, 8.0, 0.0]);
    let whole = j.join_second(&door).unwrap();
    whole.check().unwrap();
    assert_made(&whole, [30.0, 51.36, 6.72]);
    assert!(whole.extra().unwrap().way_in.is_some());
    let parts = whole.assembly("door").unwrap().parts().unwrap();
    let names: Vec<&str> = parts.iter().map(|p| p.name().as_str()).collect();
    assert_eq!(names, ["door-first", "door-second", "door-extra"]);
}

#[test]
fn a_chest_for_pens_opens_on_a_pin_that_snaps_in() {
    let held = HingePin::Snaps {
        allowed_strain: 0.02,
    };
    let sizes = BoxHingeSizes {
        length: mm(60.0),
        height: mm(60.0),
        lid: mm(2.0),
        pin: mm(4.0),
    };
    let j = BoxHingeOptions::new(sizes, held).make().unwrap();
    let chest = boxed([70.0, 40.0, 60.0], [-5.0, -40.0, 0.0])
        .cut(&boxed([66.0, 36.0, 60.0], [-3.0, -38.0, 2.0]))
        .unwrap();
    let lid = boxed([70.0, 40.0, 2.0], [-5.0, 0.0, 0.0]);
    let whole = j
        .join_first(&chest)
        .and_then(|j| j.join_second(&lid))
        .unwrap();
    whole.check().unwrap();
    assert_made(&whole, [70.0, 48.7, 8.12]);
    // the prongs give way by 0.3 mm and the clearance, within the strain
    let bend = whole.bend().unwrap();
    assert_near(bend.by, 0.55, 1e-9);
    assert!(bend.strain > 0.001 && bend.strain <= 0.02);
    // shut, the lid covers the whole box
    let shut = whole.second().moved(whole.place()).unwrap().bounds();
    assert_near(shut.low().y, -40.0, 1e-9);
    assert_near(shut.high().z, 62.25, 1e-9);
}

#[test]
fn an_arm_folds_by_80_degrees() {
    let sizes = FlatHingeSizes {
        pin: mm(16.0),
        neck: mm(6.0),
        width: mm(10.0),
        reach: mm(20.0),
        thickness: mm(8.0),
    };
    let range = FlatHingeRange {
        from: degrees(0.0),
        to: degrees(80.0),
        at: degrees(0.0),
    };
    let j = FlatHingeOptions {
        clearance: mm(0.3),
        ..FlatHingeOptions::new(sizes, range)
    };
    let foot = boxed([40.0, 10.0, 8.0], [-55.0, -5.0, 0.0]);
    let arm = boxed([60.0, 10.0, 8.0], [15.0, -5.0, 0.0]);
    let whole = j
        .make()
        .and_then(|j| j.join_first(&foot))
        .and_then(|j| j.join_second(&arm))
        .unwrap();
    whole.check().unwrap();
    assert_made(&whole, [83.85, 19.41, 8.0]);
    // the pin would slip out of a socket that is open for 150 degrees
    let wide = FlatHingeRange {
        from: degrees(-75.0),
        to: degrees(75.0),
        ..range
    };
    let fault = FlatHingeOptions { range: wide, ..j }.make().unwrap_err();
    assert_eq!(fault.code, FaultCode::NoHold);
}

#[test]
fn a_battery_door_snaps_shut() {
    let j = SnapFitOptions::new(SnapFitSizes {
        length: mm(18.0),
        thickness: mm(1.6),
        width: mm(6.0),
        grip: mm(1.0),
        allowed_strain: 0.02,
    });
    let door = boxed([30.0, 8.0, 6.0], [-31.0, -3.0, 0.0]);
    let case = boxed([20.0, 8.0, 6.0], [23.0, -3.0, 0.0]);
    let whole = j
        .make()
        .and_then(|j| j.join_first(&door))
        .and_then(|j| j.join_second(&case))
        .unwrap();
    whole.check().unwrap();
    assert_made(&whole, [27.2, 8.78, 6.0]);
    // the hook goes aside by its grip and the clearance: 1.5 x 1.6 x 1.2 / 18^2 of strain
    let bend = whole.bend().unwrap();
    assert_near(bend.by, 1.2, 1e-9);
    assert!((bend.strain - 1.5 * 1.6 * 1.2 / 324.0).abs() < 1e-9);
    let [bent, _] = whole.forced().unwrap();
    let tip = boxed([8.0, 20.0, 6.0], [17.0, -10.0, 0.0]);
    let low = |s: &Solid| s.common(&tip).unwrap().bounds().low().y;
    assert!(low(&whole.first()) - low(&bent) > mm(1.2));
}

#[test]
fn a_box_clicks_onto_its_plate_with_two_tongues() {
    let snap = SnapTongueOptions::new(SnapTongueSizes {
        length: mm(13.0),
        thickness: mm(1.4),
        width: mm(8.0),
        wall: mm(2.0),
        grip: mm(1.2),
        allowed_strain: 0.02,
    })
    .make()
    .unwrap();
    snap.joint.check().unwrap();
    // the box sits 0.2 mm above the plate, whose top is at z = 0
    let mut shell = boxed([60.0, 40.0, 25.0], [-30.0, -20.0, 0.2])
        .cut(&boxed([56.0, 36.0, 24.0], [-28.0, -18.0, -0.8]))
        .unwrap();
    let mut plate = boxed([60.0, 40.0, 2.0], [-30.0, -20.0, -2.0]);
    for turn in [0.0, 180.0] {
        let place = Move::shift(at(0.0, 18.0, 0.0)).then(Move::turn(degrees(turn), Direction::Z));
        plate = plate.join(&snap.tongue.moved(place).unwrap()).unwrap();
        shell = shell.cut(&snap.window.moved(place).unwrap()).unwrap();
    }
    assert_clean(&shell.moved(at(0.0, 0.0, -0.2)).unwrap());
    assert_clean(&plate.moved(at(0.0, 0.0, 2.0)).unwrap());
    let gap = shell.kernel().gap_to(plate.kernel()).unwrap().unwrap();
    assert!((gap - 0.2).abs() < 1e-3, "{gap}");
    // 0.2 mm up and down, and 0.3 mm to the sides
    for (along, play) in [
        (Direction::Z, 0.25),
        (-Direction::Z, 0.25),
        (Direction::X, 0.35),
        (-Direction::X, 0.35),
        (Direction::Y, 0.35),
        (-Direction::Y, 0.35),
    ] {
        let pull = Motion::new(mm(0.0), mm(play))
            .and_then(|m| m.with_still("plate", &plate))
            .and_then(|m| m.with_moving("shell", &shell, &[Pushed::along(along)]))
            .unwrap();
        let fault = pull.check(Length::ZERO).unwrap_err();
        assert_eq!(fault.code, FaultCode::Collides);
    }
}

#[test]
fn a_cap_snaps_onto_a_tube_and_turns() {
    let sizes = SnapRingSizes {
        diameter: mm(20.0),
        grip: mm(0.5),
        height: mm(12.0),
        allowed_strain: 0.08,
    };
    let j = SnapRingOptions::new(sizes).make().unwrap();
    j.check().unwrap();
    assert_made(&j, [25.4, 25.4, 13.6]);
    assert!(j.travel().unwrap().turn().is_some());
}

#[test]
fn a_holder_slides_onto_its_plate_and_off_to_one_side() {
    let sizes = DovetailSizes {
        length: mm(30.0),
        neck: mm(8.0),
        height: mm(3.0),
    };
    let j = DovetailOptions::new(sizes).make().unwrap();
    let wall = boxed([32.2, 50.0, 2.0], [0.0, -25.0, 0.0]);
    let holder = boxed([32.2, 40.0, 2.0], [0.0, -20.0, 0.0]);
    let whole = j
        .join_first(&wall)
        .and_then(|j| j.join_second(&holder))
        .unwrap();
    whole.check().unwrap();
    assert_made(&whole, [32.2, 40.0, 5.0]);
    // it is held on every side but the one that it came from
    let holds = whole.holds();
    assert_eq!(holds.len(), 5);
    assert!(holds.iter().all(|h| h.along != Direction::X));
}

#[test]
fn a_bolt_slides_into_its_keeper() {
    let sizes = BoltLatchSizes {
        travel: mm(8.0),
        width: mm(8.0),
        height: mm(5.0),
    };
    let j = BoltLatchOptions::new(sizes).make().unwrap();
    let door = boxed([25.0, 30.0, 3.0], [0.0, 8.5, 0.0]);
    let whole = j.join_first(&door).unwrap();
    whole.check().unwrap();
    assert_made(&whole, [22.95, 13.4, 9.0]);
    let way = whole.travel().unwrap().slide().unwrap();
    assert_eq!(way.range(), [mm(0.0), mm(8.0)]);
}

#[test]
fn a_lamp_swings_in_its_socket() {
    let sizes = BallJointSizes {
        ball: mm(10.0),
        stem: mm(4.0),
        grip: mm(0.4),
        reach: mm(12.0),
        allowed_strain: 0.05,
    };
    let j = BallJointOptions::new(sizes).make().unwrap();
    let head = boxed([2.5, 2.5, 20.0], [-1.25, -1.25, 14.0]);
    let whole = j.join_second(&head).unwrap();
    whole.check().unwrap();
    assert_made(&whole, [10.0, 10.0, 34.0]);
}

#[test]
fn a_jar_locks_with_a_short_turn() {
    let sizes = BayonetSizes {
        diameter: mm(30.0),
        grip: mm(1.5),
        height: mm(10.0),
    };
    let j = BayonetOptions::new(sizes).make().unwrap();
    j.check().unwrap();
    assert_made(&j, [38.12, 38.12, 12.0]);
    // straight down, and then a turn
    let ways = j.way_in();
    assert_eq!(ways.len(), 2);
    let turn = ways[1].clone().turn().unwrap();
    let [from, to] = turn.range();
    assert!((to - from).abs() <= degrees(30.0 + 1e-9) && ways[0].clone().slide().is_some());
}

fn latch(thickness: f64) -> SnapLatchOptions {
    let sizes = SnapLatchSizes {
        length: mm(26.0),
        thickness: mm(thickness),
        height: mm(12.4),
        lid: mm(2.0),
        grip: mm(0.9),
    };
    let material = SpringMaterial {
        allowed_strain: 0.02,
        modulus: Pressure::mpa(2400.0),
    };
    SnapLatchOptions::new(sizes, material)
}

#[test]
fn a_box_for_cards_opens_with_a_finger_and_stays_shut() {
    let j = HingeOptions {
        wall: mm(2.2),
        knuckles: 5,
        clearance: mm(0.3),
        ..hinge(92.0, 8.0, 12.0, 2.0)
    }
    .print_in_place()
    .unwrap();
    let tray = boxed([92.0, 61.0, 10.1], [0.0, -69.0, 0.0])
        .cut(&boxed([88.0, 57.0, 10.0], [2.0, -67.0, 2.0]))
        .unwrap();
    let lid = boxed([92.0, 61.0, 2.0], [0.0, 8.0, 0.0]);
    let latch = latch(1.6).make().unwrap();
    let whole = j
        .join_first(&tray)
        .and_then(|j| j.join_second(&lid))
        .and_then(|j| j.with_latch(&latch, at(17.0, -69.0, 0.0)))
        .unwrap();
    whole.check().unwrap();
    assert_made(&whole, [92.0, 75.2, 12.4]);
    // box and lid come off the bed as two bodies
    let both = whole.first().join(&whole.second()).unwrap();
    assert_eq!(both.kernel().bodies().unwrap().len(), 2);
    // the nose goes aside by its grip and the clearance
    assert_near(latch.joint.bend().unwrap().by, 1.1, 1e-9);
    let newtons = [latch.force, latch.tab_force].map(Force::in_newtons);
    for (found, wanted) in newtons.into_iter().zip([2.2, 1.2]) {
        assert!((found - wanted).abs() < 0.05, "{found}");
    }
}

#[test]
fn a_latch_that_no_finger_opens_is_refused() {
    let fault = latch(3.2).make().unwrap_err();
    assert_eq!(
        (fault.code, fault.subject.as_str()),
        (FaultCode::WrongForce, "snap latch")
    );
    let Some(found) = fault.measured else {
        panic!("{fault}")
    };
    let less = found
        .compare(Quantity::from(Force::newtons(17.58)))
        .unwrap();
    let more = found
        .compare(Quantity::from(Force::newtons(17.60)))
        .unwrap();
    assert!(less.unwrap().is_gt() && more.unwrap().is_lt(), "{found}");
    assert_eq!(fault.required, Some(Quantity::from(Force::newtons(10.0))));
}

#[test]
fn a_lamp_on_a_ball_keeps_clear_of_everything_around_it_or_is_refused() {
    let sizes = BallJointSizes {
        ball: mm(14.0),
        stem: mm(6.0),
        grip: mm(0.4),
        reach: mm(16.0),
        allowed_strain: 0.04,
    };
    let j = BallJointOptions::new(sizes).make().unwrap();
    // no single way tells all that it does
    assert!(j.travel().is_none());
    let swing = j.swing().unwrap();
    assert!(swing.most() > degrees(35.0));
    // a post of 4 x 4 x 34 mm on a bar under the socket
    let with_post = |x: f64| {
        let bar = boxed([x + 2.0, 4.0, 1.0], [0.0, -2.0, 0.0]);
        let post = boxed([4.0, 4.0, 34.0], [x - 2.0, -2.0, 0.0]);
        j.join_first(&bar.join(&post).unwrap()).unwrap()
    };
    let fault = with_post(14.0).check().unwrap_err();
    assert_eq!(fault.code, FaultCode::Collides);
    assert!(fault.reason.contains("the stem leans by"), "{fault}");
    let far = with_post(17.0);
    far.check().unwrap();
    // a lamp that is long to one side comes there once somebody turns it
    let top = far.second().bounds().high().z.in_mm();
    let lamp = boxed([2.0, 28.0, 2.0], [-1.0, -14.0, top - 0.5]);
    let fault = far.join_second(&lamp).unwrap().check().unwrap_err();
    assert_eq!(fault.code, FaultCode::Collides);
    let short = boxed([2.0, 6.0, 2.0], [-1.0, -3.0, top - 0.5]);
    far.join_second(&short).unwrap().check().unwrap();
}

#[test]
fn a_jar_shuts_with_a_lid_that_screws_on() {
    let sizes = ScrewLidSizes {
        diameter: mm(24.0),
        height: mm(7.5),
    };
    let j = ScrewLidOptions::new(sizes).make().unwrap();
    // a jar around the neck, which begins above its bottom
    let jar = boxed([40.0, 40.0, 1.6], [-20.0, -20.0, 0.0]);
    let hole = boxed([12.0, 12.0, 4.0], [-6.0, -6.0, -1.0]);
    let whole = j.join_first(&jar.cut(&hole).unwrap()).unwrap();
    whole.check().unwrap();
    // two and a half turns and the gap above the flange
    let ways = whole.way_in();
    let [from, to] = ways[0].clone().turn().unwrap().range();
    assert_eq!(ways.len(), 1);
    assert!((from - degrees(360.0 * 8.0 / 3.0)).abs() <= degrees(1e-9) && to == degrees(0.0));

    let thin = ScrewLidSizes {
        diameter: mm(6.0),
        ..sizes
    };
    let fault = ScrewLidOptions::new(thin).make().unwrap_err();
    assert_eq!(fault.code, FaultCode::OutOfRange);
}
