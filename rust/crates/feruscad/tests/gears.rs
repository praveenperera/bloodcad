//! Gears and drives as a model asks for them, and what it hears when they cannot run

use feruscad::{
    BevelOptions, Fault, FaultCode, Follow, Gear, GearHand, GearOptions, Length, PlanetaryOptions,
    PlanetarySetOptions, Quantity, Result, StepDriveOptions, ToothLean, Torque, Undercut,
    WormOptions, degrees, mm,
};

/// 2 modules, 0.2 mm of backlash
fn size(teeth: usize) -> GearOptions {
    GearOptions::new(teeth, mm(2.0), mm(0.2))
}

fn gear(teeth: usize) -> Gear {
    Gear::external(&size(teeth), mm(6.0), None).unwrap()
}

#[track_caller]
fn fault<T>(made: Result<T>, code: FaultCode) -> Fault {
    let fault = made.err().expect("a fault");
    assert_eq!(fault.code, code, "{fault}");
    fault
}

/// What was found and what would work, as numbers
fn numbers(f: &Fault) -> [f64; 2] {
    let number = |q: Option<Quantity>| q.expect("a number").value;
    [number(f.measured), number(f.required)]
}

fn assert_near(a: f64, b: f64, tolerance: f64) {
    assert!((a - b).abs() < tolerance, "{a} instead of {b}");
}

#[test]
fn a_pair_of_gears_runs_with_the_backlash_that_was_asked_for() {
    let first = Gear::external(&size(20), mm(6.0), Some(mm(8.0))).unwrap();
    let second = first.mate(40, None).unwrap();
    let pair = first.mesh(&second).unwrap();
    // 20 and 40 teeth of 2 mm
    assert_near(pair.center_distance.in_mm(), 60.0, 1e-9);
    assert_near(pair.ratio, -0.5, 1e-12);
    // 0.2 mm along the pitch circle are 0.2 cos 20 degrees across the flanks
    assert_near(pair.gap.in_mm(), 0.18794, 1e-4);
    assert!(pair.contact > 1.6 && pair.contact < 1.7);
    assert_near(first.pitch_diameter().in_mm(), 40.0, 1e-9);
    assert_near(first.tip_diameter().in_mm(), 44.0, 1e-9);
    assert_near(first.root_diameter().in_mm(), 35.0, 1e-9);
    let moved = second.solid().moved(pair.place).unwrap();
    let shared = first.solid().common(&moved);
    assert_eq!(shared.unwrap_err().code, FaultCode::NothingLeft);
}

#[test]
fn a_ring_gets_teeth_that_pass_the_feet_of_the_gear_inside() {
    let sun = gear(20);
    let full = Gear::ring(&size(50), mm(6.0), mm(3.0)).unwrap();
    let ring = sun.ring_around(50, mm(3.0)).unwrap();
    let pair = sun.mesh(&ring).unwrap();
    assert_near(pair.center_distance.in_mm(), 30.0, 1e-9);
    assert_near(pair.ratio, 0.4, 1e-12);
    assert!(pair.gap > mm(0.18));
    // the outside is the rim behind the roots, 2.5 mm beyond the pitch circle
    let outside = ring.solid().bounds().high().x;
    assert_near(outside.in_mm(), 50.0 + 2.5 + 3.0, 0.02);
    let f = fault(sun.mesh(&full), FaultCode::TeethCollide);
    let [found, required] = numbers(&f);
    assert_eq!(found, 0.0);
    // rounded up, so that it works as it is written
    let cut = ring.options().tip_cut;
    assert!((cut..cut + 1e-4).contains(&required), "{required}");
    // only four more teeth cannot pass each other, and the number that is told can
    let f = fault(sun.ring_around(24, mm(3.0)), FaultCode::TeethCollide);
    assert_eq!(f.hints, ["give the ring 26 teeth"]);
    assert_eq!(numbers(&f), [24.0, 26.0]);
    let closest = sun.ring_around(26, mm(3.0)).unwrap();
    assert!(sun.mesh(&closest).unwrap().gap > mm(0.0));
}

#[test]
fn a_gear_that_would_break_or_jam_is_refused_with_the_size_that_works() {
    let made = |o: &GearOptions| Gear::external(o, mm(6.0), None);
    let f = fault(made(&size(3)), FaultCode::BadTeeth);
    assert_eq!(numbers(&f), [3.0, 4.0]);
    // a rack at 20 degrees cuts into the feet of fewer than 17.1 teeth
    let f = fault(made(&size(10)), FaultCode::Undercut);
    let [found, needed] = numbers(&f);
    assert_eq!(found, 0.0);
    // 1 - 10 sin² 20° / 2, and a bit less for flanks that start lower for the play
    assert!(needed > 0.41 && needed < 0.45, "{needed}");
    assert!(f.hints[1].contains("18 teeth"), "{:?}", f.hints);
    let shifted = GearOptions {
        shift: needed,
        ..size(10)
    };
    made(&shifted).unwrap();
    made(&size(18)).unwrap();
    let allowed = GearOptions {
        undercut: Undercut::Allowed,
        ..size(10)
    };
    made(&allowed).unwrap();

    // the roots of 20 teeth are 35 mm wide
    let bored = |bore: f64| Gear::external(&size(20), mm(6.0), Some(mm(bore)));
    let f = fault(bored(34.0), FaultCode::ThinRim);
    assert_near(
        f.measured.unwrap().typed::<Length>().unwrap().in_mm(),
        0.5,
        1e-9,
    );
    assert_eq!(f.required, Some(mm(0.8).into()));
    assert!(f.hints[0].contains("33.4mm"), "{:?}", f.hints);
    bored(33.4).unwrap();
    let ring = |rim: f64| Gear::ring(&size(40), mm(6.0), mm(rim));
    fault(ring(0.7), FaultCode::ThinRim);
    ring(0.8).unwrap();
    let loose = GearOptions::new(20, mm(2.0), mm(-0.1));
    fault(made(&loose), FaultCode::OutOfRange);
}

#[test]
fn gears_that_do_not_belong_together_are_refused() {
    let lean = ToothLean::Herringbone {
        by: degrees(25.0),
        hand: GearHand::Right,
    };
    let leaning = |thickness: f64| {
        let options = GearOptions { lean, ..size(20) };
        Gear::external(&options, mm(thickness), None).unwrap()
    };
    let first = leaning(6.0);
    let pair = first.mesh(&first.mate(25, None).unwrap()).unwrap();
    assert!(pair.gap > mm(0.15));
    // the same hand, straight teeth, and teeth that turn back at another height
    fault(first.mesh(&first), FaultCode::BadPair);
    fault(first.mesh(&gear(20)), FaultCode::BadPair);
    let thick = leaning(8.0).mate(25, None).unwrap();
    let f = fault(first.mesh(&thick), FaultCode::BadPair);
    assert_eq!(f.required, Some(mm(6.0).into()));
    // tips that nearly miss each other let go before the next tooth comes
    let short = GearOptions {
        tip_cut: 0.75,
        ..size(20)
    };
    let short = Gear::external(&short, mm(6.0), None).unwrap();
    let f = fault(short.mesh(&short), FaultCode::LosesTouch);
    assert_eq!(numbers(&f)[1], 1.0);
}

#[test]
fn racks_bevels_and_worms_come_as_two_parts_in_place() {
    let lift = gear(20).rack(8, mm(4.0)).unwrap();
    let Follow::Slide { per_turn, .. } = lift.follow else {
        panic!("{:?}", lift.follow)
    };
    // the pitch circle rolls off once
    assert_near(per_turn.in_mm(), 125.663_706, 1e-5);
    let tree = lift.assembly("lift").unwrap();
    tree.check_clearance(mm(0.15), &[]).unwrap();
    assert_eq!(tree.parts().unwrap()[1].name().as_str(), "lift-second");
    fault(gear(20).rack(8, mm(0.5)), FaultCode::ThinRim);

    let bevel = BevelOptions::new(16, 24, mm(2.0), mm(8.0), mm(0.2));
    let made = bevel.make().unwrap();
    // atan 16/24 and what is left of a right angle
    assert_near(made.cones[0].in_degrees(), 33.690_067, 1e-5);
    let tree = made.drive.assembly("corner").unwrap();
    tree.check_clearance(mm(0.1), &[]).unwrap();
    let bored = BevelOptions {
        bore: Some(mm(60.0)),
        ..bevel
    };
    fault(bored.make(), FaultCode::ThinRim);
    let long = BevelOptions {
        tooth_length: mm(30.0),
        ..bevel
    };
    fault(long.make(), FaultCode::BadSize);

    let worm = WormOptions::new(24, mm(2.0), mm(0.2), [mm(16.0), mm(30.0)], mm(10.0));
    let made = worm.make().unwrap();
    assert_near(made.reduction, 24.0, 1e-12);
    // asin 2/16
    assert_near(made.lead_angle.in_degrees(), 7.180_756, 1e-5);
    let tree = made.drive.assembly("crane").unwrap();
    tree.check_clearance(mm(0.1), &[]).unwrap();
    let [a, b] = made.halves().unwrap();
    let both = (a.volume() + b.volume()).in_mm3();
    assert_near(both, made.drive.second.volume().in_mm3(), 1e-3);
    // 11 mm at the root, so 9.4 mm leave a rim
    let bored = |bore: f64| {
        let worm_bore = Some(mm(bore));
        WormOptions { worm_bore, ..worm }.make()
    };
    let f = fault(bored(9.6), FaultCode::ThinRim);
    assert!(f.hints[0].contains("9.4mm"), "{:?}", f.hints);
    bored(9.4).unwrap();
}

#[test]
fn a_throated_wheel_is_asked_for_and_turns_with_its_worm() {
    let usual = WormOptions::new(24, mm(2.0), mm(0.2), [mm(16.0), mm(30.0)], mm(10.0));
    assert!(!usual.throated);
    let throated = WormOptions {
        throated: true,
        ..usual
    };
    let [usual, made] = [usual, throated].map(|own| own.make().unwrap());
    let volume = |own: &feruscad::Solid| own.volume().in_mm3();
    // the worm is the same, and the wheel has more to wrap around it
    assert_near(
        volume(&usual.drive.second),
        volume(&made.drive.second),
        1e-9,
    );
    assert!(volume(&made.drive.first) > volume(&usual.drive.first) + 10.0);
    assert_eq!(made.reduction, usual.reduction);
    let tree = made.drive.assembly("crane").unwrap();
    tree.check_clearance(mm(0.1), &[]).unwrap();
}

#[test]
fn a_planetary_gear_comes_in_place_with_its_numbers() {
    let options = PlanetaryOptions::new([18, 18], 3, mm(1.5), mm(6.0), mm(3.0));
    let gears = options.make(mm(0.2), None).unwrap();
    assert_eq!(gears.ring.options().teeth, 54);
    assert_near(gears.reduction, 4.0, 1e-12);
    assert_near(gears.center_distance.in_mm(), 27.0, 1e-9);
    assert!(gears.gap > mm(0.18) && gears.stress.is_none());
    let tree = gears.assembly("slow").unwrap();
    tree.check_clearance(mm(0.15), &[]).unwrap();
    assert_eq!(tree.parts().unwrap().len(), 5);
    // what the train tells about its gears is what each pair tells
    let pair = gears.sun.mesh(&gears.planet).unwrap();
    assert_near(pair.contact, gears.sun_contact, 1e-12);
    let loaded = options.make(mm(0.2), Some(Torque::newton_meters(1.0)));
    let stress = loaded.unwrap().stress.unwrap();
    assert!(stress.sun.bending > stress.ring.bending && !stress.ignores_shift);

    let odd = PlanetaryOptions {
        planets: 5,
        ..options
    };
    fault(odd.make(mm(0.2), None), FaultCode::BadCount);
    let crowded = PlanetaryOptions {
        planets: 6,
        ..options
    };
    fault(crowded.make(mm(0.2), None), FaultCode::TeethCollide);
    let small = PlanetaryOptions {
        sun_teeth: 12,
        ..options
    };
    let f = fault(small.make(mm(0.2), None), FaultCode::Undercut);
    assert_eq!(f.subject, "sun of a planetary gear");
}

#[test]
fn a_planetary_set_prints_in_one_part_that_comes_apart() {
    let lean = ToothLean::Herringbone {
        by: degrees(30.0),
        hand: GearHand::Right,
    };
    let gears = PlanetaryOptions {
        lean,
        undercut: Undercut::Allowed,
        ..PlanetaryOptions::new([12, 12], 3, mm(1.5), mm(8.0), mm(3.0))
    };
    let set = PlanetarySetOptions::new(gears, mm(0.3)).make().unwrap();
    assert!(set.gears.gap >= mm(0.3) && set.play > mm(0.3));
    let tree = set.gears.assembly("set").unwrap();
    tree.check_clearance(mm(0.3), &[]).unwrap();
    let ring = set.gears.ring.solid().bounds().high().x;
    assert_near(
        ring.in_mm(),
        set.gears.ring.root_diameter().in_mm() / 2.0 + 3.0,
        0.03,
    );
    let part = set.part("fidget").unwrap();
    let solid = part.bodies()[0].solid().clone();
    assert_eq!(solid.summary().unwrap().bodies, 5);

    let fused = PlanetarySetOptions::new(gears, mm(0.1));
    let f = fault(fused.make(), FaultCode::OutOfRange);
    assert_eq!(f.required, Some(mm(0.2).into()));
    let straight = PlanetaryOptions {
        lean: ToothLean::Straight,
        ..gears
    };
    let loose = PlanetarySetOptions::new(straight, mm(0.3));
    fault(loose.make(), FaultCode::BadOptions);
}

#[test]
fn a_step_drive_turns_its_wheel_by_one_step_a_turn() {
    let options = StepDriveOptions::new(6, mm(40.0), mm(5.0), mm(0.3));
    let drive = options.make().unwrap();
    assert_near(drive.wheel_turn(degrees(360.0)).in_degrees(), -60.0, 1e-9);
    // the disk holds the wheel for more than half of the turn
    assert_eq!(drive.wheel_turn(degrees(100.0)).in_degrees(), 0.0);
    let tree = drive.assembly("counter").unwrap();
    tree.check_clearance(mm(0.25), &[]).unwrap();
    let thick = StepDriveOptions {
        pin: mm(30.0),
        ..options
    };
    let f = fault(thick.make(), FaultCode::OutOfRange);
    let most: Length = f.required.unwrap().typed().unwrap();
    assert!(most > mm(5.0) && most < mm(30.0));
    let steps = StepDriveOptions {
        steps: 2,
        ..options
    };
    fault(steps.make(), FaultCode::BadSize);
}
