use feruscad_kernel::{
    GearWarning, GivesWay, Meeting, ORIGIN, PlanetaryGear, PlanetaryGearOptions, PlanetaryLayout,
    PlanetarySetSpec, PlanetarySpec, planetary_gear, planetary_layout, print_in_place_planetary,
    v3, validate_planetary,
};

use super::super::*;

/// 15, 12 and 39 teeth of module 3 with three planets
fn train() -> PlanetarySpec {
    PlanetarySpec::new(3.0, 15, 12, 3)
}

fn made(options: PlanetaryGearOptions) -> PlanetaryGear {
    planetary_gear(options).unwrap()
}

#[test]
fn a_planetary_train_meets_its_assembly_condition_and_ratio() {
    let layout = planetary_layout(train()).unwrap();
    assert_eq!(layout.ring_teeth(), 39);
    assert_near(layout.reduction(), 3.6, 1e-12);
    assert_near(layout.center_distance(), 40.5, 1e-12);
    assert_near(layout.working_angle(), TWENTY, 1e-15);
    let places = layout.planet_placements();
    // 12 teeth need half a tooth, then 120 degrees around the sun turn a planet by
    // 120 (1 + 15 / 12)
    let turns: Vec<_> = places.iter().map(|p| p.degrees).collect();
    assert_eq!(turns.len(), 3);
    for (turn, wanted) in turns.into_iter().zip([15.0, 285.0, 555.0]) {
        assert_near(turn, wanted, 1e-12);
    }
    let second = v3(-20.25, 40.5 * 0.75_f64.sqrt(), 0.0);
    for (p, wanted) in places.iter().zip([v3(40.5, 0.0, 0.0), second]) {
        assert!((p.center - wanted).len() < 1e-12);
        assert!((p.placement.point(ORIGIN) - wanted).len() < 1e-12);
    }
    let shifted = PlanetarySpec {
        sun_shift: 0.2,
        planet_shift: 0.1,
        ..train()
    };
    let shifted = planetary_layout(shifted).unwrap();
    let wanted = 0.014_904_383_867_3 + 0.6 * tan(TWENTY) / 27.0;
    assert_near(involute(shifted.working_angle()), wanted, 1e-12);
    assert!((41.3..41.4).contains(&shifted.center_distance()));
}

/// The gap between the tip circles of neighboring planets
fn tip_room(layout: &PlanetaryLayout) -> f64 {
    let places = layout.planet_placements();
    let s = layout.spec();
    let planet = external(GearSpec {
        shift: s.planet_shift,
        lean: s.lean,
        ..GearSpec::new(s.planet_teeth, s.module)
    });
    (places[1].center - places[0].center).len() - 2.0 * planet.tip_radius()
}

#[test]
fn leaning_teeth_and_a_shifted_sun_make_room_for_more_planets() {
    // both miss the room of straight teeth without shifts, 42 sin 45 < 30
    let refused = validate_planetary(14, 28, 4, 0.0).err();
    assert_eq!(refused, Some(GearError::PlanetsCollide));
    let leaning = PlanetarySpec {
        lean: helical(60.0, GearHand::Right),
        ..PlanetarySpec::new(1.0, 14, 28, 4)
    };
    // teeth at 60 degrees double all pitch circles, but not the height of the teeth
    let layout = planetary_layout(leaning).unwrap();
    assert_near(layout.center_distance(), 42.0, 1e-9);
    assert_near(tip_room(&layout), 42.0 * 2.0_f64.sqrt() - 58.0, 1e-9);
    let shifted = PlanetarySpec {
        sun_shift: 0.5,
        ..PlanetarySpec::new(1.0, 14, 28, 4)
    };
    let room = tip_room(&planetary_layout(shifted).unwrap());
    assert!(room > 0.35 && room < 0.36);
    let gears = made(PlanetaryGearOptions {
        ring_shift: 0.5,
        backlash: 0.1,
        ..PlanetaryGearOptions::new(shifted, 2.0)
    });
    let tree = gears.assembly("train").unwrap();
    assert_eq!(tree.check_clearance(0.05, &[]), Ok(()));
    // without the shift the same planets collide
    let plain = PlanetarySpec {
        sun_shift: 0.0,
        ..shifted
    };
    let refused = planetary_layout(plain).err();
    assert_eq!(refused, Some(GearError::PlanetsCollide));
}

#[test]
fn a_planetary_train_comes_as_parts_that_keep_their_backlash() {
    // an even and an odd number of planet teeth put the ring in both of its places
    for (planet_teeth, lean) in [(18, Teeth::Straight), (21, arrow(20.0, GearHand::Right))] {
        let train = PlanetarySpec {
            lean,
            ..PlanetarySpec::new(1.0, 18, planet_teeth, 3)
        };
        let gears = made(PlanetaryGearOptions {
            backlash: 0.2,
            planet_bore: Some(5.0),
            ..PlanetaryGearOptions::new(train, 5.0)
        });
        assert_eq!(gears.warnings, []);
        let tree = gears.assembly("gearbox").unwrap();
        let names: Vec<_> = tree.walk().map(|v| v.node.name()).collect();
        let wanted = [
            "gearbox",
            "gearbox-sun",
            "gearbox-planet-1",
            "gearbox-planet-2",
            "gearbox-planet-3",
            "gearbox-ring",
        ];
        assert_eq!(names, wanted);
        assert_eq!(tree.check_clearance(0.17, &[]), Ok(()));
        // three planets each meet the sun and the ring
        let fits = tree.part_fits(0.5).unwrap();
        assert!(fits.len() >= 6);
        for f in &fits {
            assert!(matches!(f.meeting, Meeting::Apart { .. }), "{f:?}");
        }
        for p in tree.print_parts().unwrap() {
            assert_eq!(p.mesh.bounds().low.z, 0.0);
        }
    }
}

#[test]
fn a_loaded_planetary_train_reports_contact_stress_and_warnings() {
    let gears = made(PlanetaryGearOptions {
        torque: Some(20.0),
        backlash: 0.1,
        sun_bore: Some(8.0),
        planet_bore: Some(6.0),
        ..PlanetaryGearOptions::new(train(), 10.0)
    });
    // the planets lose more to undercut than the sun, so both contacts run from the end of their
    // root to their tip
    let g = &gears.planet.geometry;
    let string = |r: f64| (r * r - g.base_radius() * g.base_radius()).sqrt();
    let contact = (string(21.0) - string(g.flank_radius())) / (3.0 * PI * cos(TWENTY));
    assert_near(gears.sun_contact, contact, 1e-9);
    assert_near(gears.ring_contact, contact, 1e-9);
    assert_near(contact, 1.2745, 1e-4);
    // these values agree with brepjs 20.32.3
    let stress = gears.stress.unwrap();
    assert_near(stress.sun.bending, 185.395_862_301, 1e-6);
    assert_near(stress.sun.concentration, 1.833_333_333_33, 1e-9);
    assert_near(stress.planet.bending, 234.819_853_867, 1e-6);
    assert_near(stress.ring.bending, 95.966_000_300_3, 1e-6);
    // 15 and 12 teeth are both under the 17.1 that a rack cuts cleanly at 20 degrees
    let [
        GearWarning::UndercutSun { shortfall: sun },
        GearWarning::UndercutPlanet { shortfall: planet },
    ] = gears.warnings[..]
    else {
        panic!("{:?}", gears.warnings)
    };
    assert_near(sun, 1.0 - 7.5 * 0.116_977_778_440_511, 1e-9);
    assert_near(planet, 1.0 - 6.0 * 0.116_977_778_440_511, 1e-9);
    let shifted = PlanetaryGearOptions {
        ring_shift: 1.0,
        ring_wall: Some(RingWall::FromPitch(9.0)),
        torque: Some(20.0),
        ..PlanetaryGearOptions::new(
            PlanetarySpec {
                sun_shift: 0.3,
                planet_shift: 0.3,
                ..train()
            },
            10.0,
        )
    };
    let gears = made(shifted);
    let [
        GearWarning::StressIgnoresShift,
        GearWarning::UnevenShift { by },
    ] = gears.warnings[..]
    else {
        panic!("{:?}", gears.warnings)
    };
    assert_near(by, 0.1, 1e-12);
    // a ring that is shifted as much the other way presses on the planets
    let tight = PlanetaryGearOptions {
        ring_shift: 0.8,
        ..shifted
    };
    let refused = planetary_gear(tight).unwrap_err();
    let GearError::RingTooTight { shift } = refused else {
        panic!("{refused:?}")
    };
    assert_near(shift, 0.9, 1e-12);
    assert!(
        refused
            .to_string()
            .ends_with("need a ring shift of 0.9 modules")
    );
    // unless the play makes room for it: tan 20 degrees of 0.1 modules on either side
    let loose = made(PlanetaryGearOptions {
        backlash: 0.1 * train().module * 0.36398,
        ..tight
    });
    assert!(loose.gap >= 0.0 && loose.gap < 0.01, "{}", loose.gap);
}

#[test]
fn a_train_with_sizes_across_the_axis_is_as_wide_as_one_with_straight_teeth() {
    let train = PlanetarySpec {
        plane: ToothPlane::Transverse,
        tip_cut: 0.1,
        lean: helical(30.0, GearHand::Right),
        ..PlanetarySpec::new(1.25, 18, 15, 3)
    };
    let layout = planetary_layout(train).unwrap();
    assert_near(layout.center_distance(), 20.625, 1e-12);
    let g = made(PlanetaryGearOptions {
        clearance: 0.3,
        ..PlanetaryGearOptions::new(train, 3.0)
    });
    // 0.9 modules above the pitch circle and 1.3 below
    assert_near(g.sun.geometry.tip_radius(), 12.375, 1e-12);
    assert_near(g.planet.geometry.root_radius(), 7.75, 1e-12);
    // the ring gives way by what 0.1 modules did not solve
    let ring = &g.ring.geometry;
    let cut = ring.spec().tip_cut;
    assert!(cut > 0.15);
    assert_near(ring.tip_radius(), 30.0 - 1.25 * (1.0 - cut), 1e-12);
    assert_eq!(g.planet.geometry.spec().foot_relief, 0.0);
    let mesh = mesh_gears(&g.planet.geometry, ring, 3.0).unwrap();
    assert_eq!(mesh.tip_cut, 0.0);
}

#[test]
fn a_ring_with_a_shift_of_its_own_ends_where_the_planets_really_touch_it() {
    let train = PlanetarySpec {
        pressure_angle: 22.0,
        sun_shift: 0.25,
        planet_shift: 0.1,
        ..PlanetarySpec::new(1.5, 14, 18, 4)
    };
    // an even ring has a shift of 0.45, so this one would like the planets 0.06 mm farther in
    let tight = PlanetaryGearOptions {
        clearance: 0.2,
        ring_shift: 0.4,
        ..PlanetaryGearOptions::new(train, 2.0)
    };
    let Err(GearError::RingTooTight { shift }) = planetary_gear(tight) else {
        panic!("a ring without play took planets that it has no room for")
    };
    assert_near(shift, 0.45, 1e-12);
    let g = made(PlanetaryGearOptions {
        backlash: 0.1,
        ..tight
    });
    // both follow from the base circles, 12.5170 and 34.7694 mm wide and 24.4955 mm apart, and from
    // flanks that a rack cuts 1.35 mm deep, and 0.0347 mm more for the play
    assert_near(g.ring.geometry.tip_radius(), 36.6536, 1e-4);
    // the strings to both ends of a flank are 8.5350 and 1.3607 mm long, with 4.3692 mm from tooth to
    // tooth
    assert_near(g.ring_contact, 1.6420, 1e-4);
}

#[test]
fn the_places_of_a_train_do_not_depend_on_its_roots() {
    // roots of 1.25 modules would close the spaces of this one
    let steep = GearSpec {
        pressure_angle: 33.0,
        ..GearSpec::new(15, 2.0)
    };
    let refused = GearGeometry::new(steep, GearKind::External).err();
    assert_eq!(refused, Some(GearError::ClosedRoot));
    let train = PlanetarySpec {
        pressure_angle: 33.0,
        ..PlanetarySpec::new(2.0, 18, 15, 3)
    };
    let g = made(PlanetaryGearOptions {
        clearance: 0.1,
        ..PlanetaryGearOptions::new(train, 3.0)
    });
    assert_near(g.layout.center_distance(), 33.0, 1e-9);
    assert_near(g.planet.geometry.root_radius(), 12.8, 1e-9);
}

#[test]
fn trains_that_cannot_run_are_refused() {
    use GearError::{
        BadBacklash, BadShift, BadTorque, NoFlank, PlanetsCollide, RingTooTall, ShiftOutOfRange,
        TooFewPlanets, TooFewTeeth, UnevenPlanets,
    };
    assert_eq!(validate_planetary(15, 12, 3, 0.0), Ok(()));
    for (sun, planet, planets, shift, wanted) in [
        (3, 12, 3, 0.0, TooFewTeeth),
        (15, 3, 3, 0.0, TooFewTeeth),
        (15, 12, 1, 0.0, TooFewPlanets),
        (15, 12, 4, 0.0, UnevenPlanets),
        (8, 12, 5, 0.0, PlanetsCollide),
        (15, 12, 3, f64::NAN, BadShift),
    ] {
        let refused = validate_planetary(sun, planet, planets, shift);
        assert_eq!(refused, Err(wanted));
    }
    for (sun_shift, planet_shift, wanted) in [(-2.0, -1.0, NoFlank), (-0.3, -0.3, ShiftOutOfRange)]
    {
        let shifted = PlanetarySpec {
            sun_shift,
            planet_shift,
            ..train()
        };
        assert_eq!(planetary_layout(shifted).err(), Some(wanted));
    }
    let plain = PlanetaryGearOptions::new(train(), 5.0);
    // the ring is shifted towards the planets, so that its tips reach far into their feet
    let tall = PlanetaryGearOptions {
        ring_shift: -0.3,
        gives_way: GivesWay::InnerFeet,
        ..PlanetaryGearOptions::new(PlanetarySpec::new(3.0, 18, 15, 3), 3.0)
    };
    for (options, wanted) in [
        (
            PlanetaryGearOptions {
                backlash: -0.1,
                ..plain
            },
            BadBacklash,
        ),
        (
            PlanetaryGearOptions {
                torque: Some(0.0),
                ..plain
            },
            BadTorque,
        ),
        (tall, RingTooTall),
    ] {
        assert_eq!(planetary_gear(options).err(), Some(wanted));
    }
}

/// 9 teeth on sun and planets, 6 mm thick with gaps of 0.3 mm
fn set() -> PlanetarySetSpec {
    let train = PlanetarySpec {
        lean: arrow(30.0, GearHand::Right),
        ..PlanetarySpec::new(1.5, 9, 9, 3)
    };
    PlanetarySetSpec {
        tolerance: Tolerance::new(0.03, 15.0).unwrap(),
        ..PlanetarySetSpec::new(train, 6.0, 0.3)
    }
}

#[test]
fn a_planetary_set_prints_where_its_gears_belong() {
    let s = print_in_place_planetary(set()).unwrap();
    for gear in [&s.train.sun, &s.train.planet, &s.train.ring] {
        assert_prints(&gear.solid);
    }
    // the gap and two facets of 0.03 mm
    assert_near(s.play, 0.36 / (cos(TWENTY) * 0.5), 1e-9);
    let tree = s.assembly("set").unwrap();
    let names: Vec<_> = tree.walk().map(|v| v.node.name()).collect();
    let wanted = [
        "set",
        "set-sun",
        "set-planet-1",
        "set-planet-2",
        "set-planet-3",
        "set-ring",
    ];
    assert_eq!(names, wanted);
    let place = feruscad_kernel::Placement::shift(v3(50.0, 0.0, 8.0)).unwrap();
    let whole = feruscad_kernel::Assembly::new("box").unwrap();
    let whole = whole.with_child(tree.with_placement(place)).unwrap();
    let parts = whole.print_parts().unwrap();
    assert_eq!((parts.len(), parts[1].name.as_str()), (5, "set-planet-1"));
    // sun and planets with 9 teeth of 1.5 mm that lean by 30 degrees
    let x = parts[1].on_plate.map().origin.x;
    assert_near(x, 13.5 / 0.75_f64.sqrt(), 1e-9);
    let laid: Vec<_> = parts
        .iter()
        .map(|p| p.mesh.moved(p.on_plate.map()).unwrap())
        .collect();
    for (i, part) in laid.iter().enumerate().skip(1) {
        let least = if i < 4 { 0.3 } else { 1.0 };
        assert!(laid[0].closest_points(part).unwrap().distance > least);
    }
    assert_near(laid[1].closest_points(&laid[4]).unwrap().distance, 0.3, 0.1);
}

#[test]
fn corners_keep_the_gap_of_a_set_as_flanks_do() {
    // with flanks 0.487 mm apart, tips of the planets still came within 0.461 mm of the feet of
    // this sun
    let train = PlanetarySpec {
        lean: arrow(20.6, GearHand::Right),
        sun_shift: -0.068,
        planet_shift: -0.013,
        ..PlanetarySpec::new(1.027, 23, 13, 2)
    };
    let spec = PlanetarySetSpec {
        tolerance: Tolerance::new(0.0103, 12.0).unwrap(),
        ..PlanetarySetSpec::new(train, 7.0, 0.4662)
    };
    let s = print_in_place_planetary(spec).unwrap();
    assert!(s.train.gap >= 0.4662 + 0.02);
    let tree = s.assembly("set").unwrap();
    assert_eq!(tree.check_clearance(0.4662, &[]), Ok(()));
}

#[test]
fn a_set_with_given_heights_keeps_them() {
    let train = PlanetarySpec {
        plane: ToothPlane::Transverse,
        lean: arrow(20.0, GearHand::Right),
        ..PlanetarySpec::new(1.0, 9, 9, 3)
    };
    let s = print_in_place_planetary(PlanetarySetSpec {
        clearance: Some(0.25),
        gives_way: GivesWay::InnerFeet,
        ..PlanetarySetSpec::new(train, 3.0, 0.23)
    });
    let s = s.unwrap();
    assert_near(s.train.ring.geometry.tip_radius(), 12.5, 1e-12);
    assert_near(s.train.planet.geometry.root_radius(), 3.25, 1e-12);
}

#[test]
fn sets_that_would_fuse_or_fall_apart_are_refused() {
    let plain = set();
    let leaning = |lean| PlanetarySetSpec {
        train: PlanetarySpec {
            lean,
            ..plain.train
        },
        ..plain
    };
    let four = PlanetarySpec {
        lean: plain.train.lean,
        ..PlanetarySpec::new(1.0, 9, 15, 4)
    };
    for (spec, wanted) in [
        (leaning(helical(30.0, GearHand::Right)), GearError::FallsOut),
        (leaning(arrow(50.0, GearHand::Right)), GearError::BadHelix),
        (
            PlanetarySetSpec { gap: 0.1, ..plain },
            GearError::BadBacklash,
        ),
        (
            PlanetarySetSpec {
                train: four,
                ..plain
            },
            GearError::PlanetsCollide,
        ),
    ] {
        assert_eq!(print_in_place_planetary(spec).err(), Some(wanted));
    }
    let shallow = PlanetarySetSpec {
        clearance: Some(0.25),
        gives_way: GivesWay::InnerFeet,
        ..PlanetarySetSpec::new(
            PlanetarySpec {
                plane: ToothPlane::Transverse,
                lean: arrow(20.0, GearHand::Right),
                ..PlanetarySpec::new(1.0, 18, 15, 3)
            },
            4.0,
            0.3,
        )
    };
    let Err(GearError::ShallowRoot { clearance }) = print_in_place_planetary(shallow) else {
        panic!("the roots are too shallow for the gap")
    };
    // the gap and two facets
    assert_near(clearance, 0.32, 1e-9);
}
