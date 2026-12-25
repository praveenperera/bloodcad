//! Gears, trains and step drives that turn over everything that can happen, with the gap that was
//! asked for

use bloodcad_kernel::trig::{atan, sin};
use bloodcad_kernel::{
    Approach, Axis, BevelSpec, BoxPosition, Direction, GearDrive, GenevaSpec, GivesWay, Motion,
    MotionError, MotionReport, ORIGIN, PartMove, PlanetaryBase, PlanetaryFault,
    PlanetaryGearOptions, PlanetarySet, PlanetarySetSpec, PlanetarySpec, RackSpec, WormSizes,
    WormSpec, bevel_gears, block, gear_rack, geneva_drive, mesh_rack, planetary_gear,
    print_in_place_planetary, v3, worm_drive,
};

use super::super::*;

/// Fails unless the parts of a motion come as close as `gap` and no closer
#[track_caller]
fn assert_gap(m: &Motion, gap: f64, slack: f64) -> Approach {
    match m.check(gap / 20.0) {
        Ok(MotionReport::Clear { closest: Some(a) }) => {
            assert!((a.gap - gap).abs() < slack, "{a:?} instead of {gap}");
            a
        }
        met => panic!("{met:?}"),
    }
}

#[track_caller]
fn assert_drive_gap(d: &GearDrive, gap: f64) {
    let near = assert_gap(&d.motion(0.0, d.tooth).unwrap(), gap, 0.05 * gap);
    // the proof agrees on both sides of it
    assert_eq!(d.check(near.gap - 0.11 * gap), Ok(()));
    let close = d.check(near.gap + 0.11 * gap);
    assert!(matches!(close, Err(MotionError::TooClose(_))), "{close:?}");
}

#[test]
fn a_rack_runs_with_leaning_and_shifted_gears() {
    for (lean, degrees, shift) in [
        (Teeth::Straight, 0.0, 0.3),
        (helical(25.0, GearHand::Right), 25.0, 0.0),
        (arrow(35.0, GearHand::Left), 35.0, -0.1),
    ] {
        let gear = GearSpec {
            shift,
            flank_thinning: 0.1,
            lean,
            ..GearSpec::new(13, 2.0)
        };
        let rack = RackSpec {
            flank_thinning: 0.1,
            lean,
            ..RackSpec::new(5, 2.0)
        };
        let d = mesh_rack(&spur(gear, 6.0), &gear_rack(rack, 6.0).unwrap()).unwrap();
        assert_drive_gap(&d, 0.2 * cos(radians(degrees)) * cos(TWENTY));
    }
}

#[test]
fn a_rack_and_gears_with_sizes_across_the_axis_run_together() {
    let lean = helical(35.0, GearHand::Right);
    let spec = GearSpec {
        plane: ToothPlane::Transverse,
        flank_thinning: 0.1,
        lean,
        ..GearSpec::new(14, 2.0)
    };
    let rack = RackSpec {
        plane: ToothPlane::Transverse,
        flank_thinning: 0.1,
        lean,
        ..RackSpec::new(5, 2.0)
    };
    let gear = spur(spec, 5.0);
    let d = mesh_rack(&gear, &gear_rack(rack, 5.0).unwrap()).unwrap();
    // the pressure angle square to the teeth is smaller than the 20 degrees across the axis
    let square = atan(tan(TWENTY) * cos(radians(35.0)));
    let gap = 0.2 * cos(square) * cos(radians(35.0));
    assert_drive_gap(&d, gap);
    let mate = spur(
        GearSpec {
            teeth: 21,
            lean: lean.mirrored(),
            ..spec
        },
        5.0,
    );
    let mesh = mesh_gears(&gear.geometry, &mate.geometry, 5.0).unwrap();
    let pair = GearDrive {
        first: gear.solid,
        second: mate.solid,
        place: mesh.place,
        follow: mesh.follow,
        tooth: 360.0 / 14.0,
        contact: mesh.contact,
    };
    assert_drive_gap(&pair, gap);
}

#[test]
fn bevel_gears_keep_their_gap() {
    for (teeth, mate_teeth, shaft_angle, shift, face) in [
        (16, 16, 90.0, 0.0, 7.0),
        (10, 25, 90.0, 0.3, 9.0),
        (15, 9, 60.0, 0.0, 6.0),
        (14, 21, 120.0, 0.0, 8.0),
    ] {
        let b = bevel_gears(BevelSpec {
            shaft_angle,
            shift,
            flank_thinning: 0.1,
            ..BevelSpec::new(teeth, mate_teeth, 2.0, face)
        })
        .unwrap();
        let reach = teeth as f64 / sin(radians(b.cone_angles[0]));
        // the gap shrinks with the teeth, which all meet the other gear at their narrow end
        assert_drive_gap(&b.drive, 0.2 * cos(TWENTY) * (reach - face) / reach);
    }
}

#[test]
fn worms_turn_their_wheel_by_a_tooth_for_each_start() {
    for (starts, hand) in [(1, GearHand::Right), (3, GearHand::Left)] {
        let sizes = WormSizes {
            worm_diameter: 14.0,
            worm_length: 14.0,
            wheel_thickness: 5.0,
        };
        let w = worm_drive(WormSpec {
            starts,
            hand,
            flank_thinning: 0.1,
            worm_bore: Some(5.0),
            tolerance: Tolerance::new(0.02, 15.0).unwrap(),
            ..WormSpec::new(18, 1.5, sizes)
        })
        .unwrap();
        let sine = 1.5 * starts as f64 / 14.0;
        let gap = 0.2 * cos(TWENTY) * (1.0 - sine * sine).sqrt() + 0.02;
        assert_drive_gap(&w.drive, gap);
    }
}

#[test]
fn a_worm_drive_with_the_sizes_of_a_table_keeps_its_gap() {
    let sizes = WormSizes {
        worm_diameter: 20.0,
        worm_length: 16.0,
        wheel_thickness: 6.0,
    };
    let w = worm_drive(WormSpec {
        plane: ToothPlane::Transverse,
        flank_thinning: 0.1,
        tolerance: Tolerance::new(0.02, 15.0).unwrap(),
        ..WormSpec::new(24, 2.0, sizes)
    })
    .unwrap();
    // 20 degrees in the plane of the wheel are 19.904 degrees square to the teeth
    let gap = 0.2 * cos(radians(19.904)) * cos(radians(5.7106)) + 0.02;
    assert_drive_gap(&w.drive, gap);
}

#[test]
fn trains_with_teeth_of_full_height_keep_their_gap() {
    for (sun, planet, planets, lean) in [
        (6, 6, 2, Teeth::Straight),
        (9, 9, 3, Teeth::Straight),
        (18, 15, 3, Teeth::Straight),
        (18, 15, 3, arrow(20.0, GearHand::Right)),
        (12, 30, 3, Teeth::Straight),
        (60, 45, 3, Teeth::Straight),
    ] {
        let train = PlanetarySpec {
            plane: ToothPlane::Transverse,
            lean,
            ..PlanetarySpec::new(1.0, sun, planet, planets)
        };
        let g = planetary_gear(PlanetaryGearOptions {
            backlash: 0.2,
            gives_way: GivesWay::InnerFeet,
            tolerance: Tolerance::new(0.01, 15.0).unwrap(),
            ..PlanetaryGearOptions::new(train, 1.5)
        })
        .unwrap();
        // all teeth keep their full height
        let (p, r) = (g.planet.geometry, g.ring.geometry);
        let (m, n) = (planet as f64 / 2.0, g.layout.ring_teeth() as f64 / 2.0);
        assert_near(p.tip_radius(), m + 1.0, 1e-12);
        assert_near(p.root_radius(), m - 1.25, 1e-12);
        assert_near(r.tip_radius(), n - 1.0, 1e-12);
        assert_near(r.root_radius(), n + 1.25, 1e-12);
        assert!(p.spec().foot_relief > 0.0);
        let (square, helix) = match lean {
            Teeth::Herringbone { degrees, .. } => {
                let helix = radians(degrees);
                (atan(tan(TWENTY) * cos(helix)), helix)
            }
            _ => (TWENTY, 0.0),
        };
        // the flanks set the gap, and no tip comes closer to a foot. A lean makes it narrower
        let tooth = 360.0 / sun as f64;
        let run = g.motion(PlanetaryBase::Carrier, 0.0, tooth).unwrap();
        let near = assert_gap(&run, 0.2 * cos(square) * cos(helix), 0.012);
        assert!(
            (0.0..=360.0 / sun as f64).contains(&near.value) && near.gap > g.gap - 0.01,
            "{near:?} and {}",
            g.gap
        );
    }
}

/// The smallest gap of a gear and its ring while they turn past each other
fn ring_gap(gear: GearSpec, ring: GearSpec, tolerance: Tolerance) -> f64 {
    let options = ExternalGearOptions {
        tolerance,
        ..ExternalGearOptions::default()
    };
    let inner = external_gear(gear, 1.0, options).unwrap();
    let options = InternalGearOptions {
        tolerance,
        ..InternalGearOptions::default()
    };
    let outer = internal_gear(ring, 1.0, options).unwrap();
    let mesh = mesh_gears(&inner.geometry, &outer.geometry, 1.0).unwrap();
    let drive = GearDrive {
        first: inner.solid,
        second: outer.solid,
        place: mesh.place,
        follow: mesh.follow,
        tooth: 360.0 / gear.teeth as f64,
        contact: mesh.contact,
    };
    match drive.motion(0.0, drive.tooth).unwrap().check(0.001) {
        Ok(MotionReport::Clear { closest: Some(a) }) => a.gap,
        met => panic!("{met:?}"),
    }
}

#[test]
fn short_ring_teeth_with_a_wide_gap_still_tell_what_the_foot_takes_from_it() {
    let spec = GearSpec {
        clearance: 0.4,
        flank_thinning: 0.2,
        ..GearSpec::new(24, 1.0)
    };
    let long = GearSpec { teeth: 66, ..spec };
    let mesh = |ring| mesh_gears(&external(spec), &internal(ring), 1.0).unwrap();
    let ring = GearSpec {
        tip_cut: mesh(long).tip_cut,
        ..long
    };
    let relief = mesh(ring).foot_relief.unwrap();
    assert!(ring.tip_cut > 0.01 && mesh(ring).tip_cut == 0.0);
    assert!(relief > 0.01 && relief < 0.3);
    // both flanks together take 0.4 mm off along the pitch circle
    let wanted = 0.4 * cos(TWENTY);
    let short = ring_gap(spec, ring, Tolerance::STANDARD);
    assert!(short < wanted - 0.005 && short > 0.94 * wanted, "{short}");
    let relieved = GearSpec {
        foot_relief: relief,
        ..spec
    };
    let whole = ring_gap(relieved, ring, Tolerance::STANDARD);
    assert!(whole > wanted - 0.0015, "{whole}");
}

#[test]
fn the_round_corners_of_a_ring_count_for_the_gap_that_is_told() {
    // teeth of both, and what is taken off their flanks
    for (teeth, around, thin, thin_around) in [
        (20, 29, 0.2, 0.05),
        (20, 29, 0.05, 0.2),
        (18, 40, 0.1, 0.3),
        (30, 41, 0.15, 0.15),
        (12, 60, 0.2, 0.0),
    ] {
        let gear = GearSpec {
            flank_thinning: thin,
            ..GearSpec::new(teeth, 1.0)
        };
        let ring = GearSpec {
            flank_thinning: thin_around,
            ..GearSpec::new(around, 1.0)
        };
        let mesh = |ring| mesh_gears(&external(gear), &internal(ring), 1.0).unwrap();
        let ring = GearSpec {
            tip_cut: mesh(ring).tip_cut,
            ..ring
        };
        // the told gap is that of smooth teeth
        let fine = Tolerance::new(0.0005, 15.0).unwrap();
        assert_near(mesh(ring).gap, ring_gap(gear, ring, fine), 0.0015);
    }
}

/// A set of 9 teeth on sun and planets, 6 mm thick
fn nine() -> PlanetarySet {
    let train = PlanetarySpec {
        lean: arrow(30.0, GearHand::Right),
        ..PlanetarySpec::new(1.5, 9, 9, 3)
    };
    print_in_place_planetary(PlanetarySetSpec {
        tolerance: Tolerance::new(0.03, 15.0).unwrap(),
        ..PlanetarySetSpec::new(train, 6.0, 0.3)
    })
    .unwrap()
}

#[test]
fn a_set_that_prints_in_place_keeps_its_gap_and_holds_together() {
    let s = nine();
    assert_eq!(s.check(), Ok(()));
    // the teeth stop a pull along the axis at the end of the play, and not before
    let early = PlanetarySet {
        play: 0.8 * s.play,
        ..s.clone()
    };
    assert_eq!(early.check(), Err(PlanetaryFault::SunSlips));
    let wide = PlanetarySet {
        gap: s.gap + 0.15,
        ..s
    };
    match wide.check() {
        Err(PlanetaryFault::Motion(MotionError::TooClose(a))) => {
            assert!(a.gap > 0.3 && a.gap < 0.45)
        }
        met => panic!("{met:?}"),
    }
}

#[test]
fn sets_with_other_teeth_keep_their_gap_too() {
    let shifted = PlanetarySpec {
        sun_shift: 0.4,
        planet_shift: 0.4,
        lean: arrow(30.0, GearHand::Right),
        ..PlanetarySpec::new(2.0, 18, 12, 3)
    };
    let across = PlanetarySpec {
        plane: ToothPlane::Transverse,
        lean: arrow(20.0, GearHand::Right),
        ..PlanetarySpec::new(1.0, 9, 9, 3)
    };
    let coarse = Tolerance::new(0.03, 15.0).unwrap();
    for spec in [
        PlanetarySetSpec {
            ring_wall: Some(RingWall::FromPitch(8.0)),
            tolerance: coarse,
            ..PlanetarySetSpec::new(shifted, 8.0, 0.4)
        },
        PlanetarySetSpec {
            clearance: Some(0.25),
            gives_way: GivesWay::InnerFeet,
            ..PlanetarySetSpec::new(across, 3.0, 0.23)
        },
    ] {
        assert_eq!(print_in_place_planetary(spec).unwrap().check(), Ok(()));
    }
}

#[test]
fn the_wide_gap_of_a_set_reaches_down_to_the_feet() {
    for (sun, planet, degrees, gives_way) in [
        // feet that no rack undercuts, hollow ones and those of steep teeth
        (24, 48, 25.0, GivesWay::RingTips),
        (18, 30, 25.0, GivesWay::InnerFeet),
        (30, 15, 40.0, GivesWay::InnerFeet),
    ] {
        let train = PlanetarySpec {
            lean: arrow(degrees, GearHand::Right),
            ..PlanetarySpec::new(1.0, sun, planet, 3)
        };
        let s = print_in_place_planetary(PlanetarySetSpec {
            gives_way,
            ..PlanetarySetSpec::new(train, 1.6, 0.4)
        })
        .unwrap();
        assert_eq!(s.train.check(0.4 - 1e-6), Ok(()));
    }
}

/// The step drive keeps its gap over a turn, and the wheel is held while the pin is away
#[track_caller]
fn assert_steps(spec: GenevaSpec, gap: f64) {
    let g = geneva_drive(spec).unwrap();
    for part in [&g.crank, &g.wheel] {
        assert_near(part.bounds().low.z, 0.0, 1e-9);
        assert!(is_sound(part));
    }
    assert_eq!(g.check(gap), Ok(()));
    let engaged = 90.0 - 180.0 / spec.steps as f64;
    let around = Axis {
        through: g.place.point(ORIGIN),
        direction: Direction::Z,
    };
    let wheel = g.wheel.moved(g.place.map()).unwrap();
    // right before the pin comes, halfway around, and right after it is gone
    for turn in [180.0 - engaged - 2.0, 0.0, engaged - 178.0] {
        let crank = g.crank.moved(Affine::turn_z(turn)).unwrap();
        for way in [2.0, -2.0] {
            let m = Motion::new(0.0, way)
                .and_then(|m| m.with_part("crank", crank.clone(), &[]))
                .and_then(|m| {
                    let turn = PartMove::Turn { around, ratio: 1.0 };
                    m.with_part("wheel", wheel.clone(), &[turn])
                })
                .unwrap();
            let met = m.check(0.01);
            assert!(matches!(met, Ok(MotionReport::Collides(_))), "{turn} {way}");
        }
    }
}

#[test]
fn a_crank_moves_a_wheel_by_one_step_and_holds_it_in_between() {
    assert_steps(GenevaSpec::new(6, 50.0, 6.0), 0.18);
}

#[test]
fn step_drives_work_from_3_to_12_steps() {
    for (steps, pin) in [(3, 5.0), (4, 5.0), (12, 3.0)] {
        let spec = GenevaSpec {
            tolerance: Tolerance::new(0.03, 10.0).unwrap(),
            ..GenevaSpec::new(steps, 50.0, pin)
        };
        assert_steps(spec, 0.14);
    }
}

#[test]
fn a_pin_that_is_too_thick_for_its_slot_meets_the_wheel() {
    let mut g = geneva_drive(GenevaSpec::new(6, 50.0, 6.0)).unwrap();
    let thick = geneva_drive(GenevaSpec::new(6, 50.0, 6.6)).unwrap();
    g.crank = thick.crank;
    let met = g.check(0.0);
    let Err(MotionError::Collision(a)) = met else {
        panic!("{met:?}")
    };
    // the slot of the wheel takes the pin at 180 - 60 degrees
    assert_eq!((&*a.first, &*a.second), ("crank", "wheel"));
    assert!((a.value - 120.0).abs() < 8.0, "{a:?}");
}

/// A rack that goes 20 mm past its end meets a block there, which one tooth of the gear does not show
#[test]
fn a_drive_is_only_proven_for_the_range_that_was_asked_for() {
    let gear = spur(GearSpec::new(20, 2.0), 12.0);
    let spec = RackSpec {
        flank_thinning: 0.1,
        ..RackSpec::new(20, 2.0)
    };
    let rack = mesh_rack(&gear, &gear_rack(spec, 12.0).unwrap()).unwrap();
    let back = rack.second.moved(rack.place.map()).unwrap().bounds();
    let stop = block(
        v3(back.size().x, 5.0, 12.0),
        BoxPosition::Corner(v3(back.low.x, back.high.y + 20.0, 0.0)),
    )
    .unwrap();
    let with_stop = |to: f64| {
        let m = rack.motion(0.0, to).unwrap();
        m.with_part("stop", stop.clone(), &[]).unwrap()
    };
    assert_eq!(rack.check(0.05), Ok(()));
    let way = rack.turn_for(20.0).unwrap();
    // 20 of 40 pi mm
    assert_near(way.abs(), 360.0 / (2.0 * std::f64::consts::PI), 1e-9);
    assert_eq!(with_stop(way * 0.99).check_clearance(0.05, 0.01), Ok(()));
    match with_stop(way * 1.5).check_clearance(0.05, 0.01) {
        Err(MotionError::Collision(a)) => {
            assert_eq!((&*a.first, &*a.second), ("second", "stop"));
            assert_near(a.value, way, 0.01);
        }
        other => panic!("{other:?}"),
    }
}

/// With the ring still, the planets go around the sun and come by a post that stands between them
#[test]
fn planets_go_around_where_the_ring_stands_still() {
    let train = PlanetarySpec::new(1.0, 18, 18, 3);
    let g = planetary_gear(PlanetaryGearOptions {
        backlash: 0.2,
        ..PlanetaryGearOptions::new(train, 1.5)
    })
    .unwrap();
    let near = |base, to| {
        let run = g.motion(base, 0.0, to).unwrap().check(0.01).unwrap();
        match run {
            MotionReport::Clear { closest: Some(a) } => a.gap,
            met => panic!("{met:?}"),
        }
    };
    // seen from the ring or from the carrier, the gears are the same
    let [one, two] = [PlanetaryBase::Carrier, PlanetaryBase::Ring].map(|base| near(base, 40.0));
    assert_near(one, two, 0.021);
    let post = block(v3(1.0, 1.0, 40.0), BoxPosition::Center(v3(-18.0, 0.0, 0.0))).unwrap();
    let with_post = |base| {
        let m = g.motion(base, 0.0, 1300.0).unwrap();
        m.with_part("post", post.clone(), &[]).unwrap().collisions()
    };
    assert_eq!(with_post(PlanetaryBase::Carrier), Ok(vec![]));
    assert_eq!(with_post(PlanetaryBase::Ring).unwrap().len(), 3);
}
