use feruscad_kernel::trig::{atan, hypot, sin, sin_cos_degrees};
use feruscad_kernel::{
    BevelSpec, ORIGIN, PartMove, RackSpec, ShapeErrorKind, WormSizes, WormSpec, bevel_gears,
    gear_rack, mesh_rack, v3, worm_drive,
};

use super::super::*;

#[test]
fn a_rack_has_whole_teeth_and_slides_by_one_for_each_of_the_gear() {
    for (lean, shift) in [
        (Teeth::Straight, 0.3),
        (helical(25.0, GearHand::Right), 0.0),
        (arrow(35.0, GearHand::Left), -0.1),
    ] {
        let gear = GearSpec {
            shift,
            flank_thinning: 0.1,
            lean,
            ..GearSpec::new(13, 2.0)
        };
        let spec = RackSpec {
            flank_thinning: 0.1,
            lean,
            ..RackSpec::new(5, 2.0)
        };
        let rack = gear_rack(spec, 6.0).unwrap();
        let d = mesh_rack(&spur(gear, 6.0), &rack).unwrap();
        assert_prints(&d.first);
        assert_prints(&d.second);
        let slant = match lean {
            Teeth::Straight => 1.0,
            Teeth::Helical { degrees, .. } | Teeth::Herringbone { degrees, .. } => {
                cos(radians(degrees))
            }
        };
        // whole teeth fill half of the strip between root and tip, less the thinning and what the
        // deeper root adds
        let (pitch, slope) = (2.0 * PI / slant, tan(TWENTY) / slant);
        let teeth = 4.5 * (pitch / 2.0 - 0.2 + 0.5 * slope);
        let wanted = 5.0 * 6.0 * (4.0 * pitch + teeth);
        assert_near(rack.solid.volume(), wanted, 1e-3);
        // the slide of one tooth takes the gear on by one tooth
        let PartMove::Slide { ratio, .. } = d.follow else {
            panic!("{:?}", d.follow)
        };
        assert_near(ratio * d.tooth, pitch, 1e-9);
    }
}

#[test]
fn a_rack_and_gears_with_sizes_across_the_axis_go_together() {
    let lean = helical(35.0, GearHand::Right);
    let spec = GearSpec {
        plane: ToothPlane::Transverse,
        flank_thinning: 0.1,
        lean,
        ..GearSpec::new(14, 2.0)
    };
    let gear = spur(spec, 5.0);
    let size = RackSpec {
        plane: ToothPlane::Transverse,
        flank_thinning: 0.1,
        lean,
        ..RackSpec::new(5, 2.0)
    };
    let d = mesh_rack(&gear, &gear_rack(size, 5.0).unwrap()).unwrap();
    assert_near(size.tooth_pitch().unwrap(), 2.0 * PI, 1e-12);
    assert_near(d.place.map().origin.x, 14.0, 1e-12);
    // the pressure angle square to the teeth is smaller than the 20 degrees across the axis
    let square = atan(tan(TWENTY) * cos(radians(35.0)));
    let wanted = 0.2 * cos(square) * cos(radians(35.0));
    let near = room(&d.first, &d.second.moved(d.place.map()).unwrap());
    assert!(near > 0.95 * wanted && near < 1.5 * wanted, "{near}");
    let mate = GearSpec {
        teeth: 21,
        lean: lean.mirrored(),
        ..spec
    };
    let mesh = mesh_gears(&gear.geometry, &external(mate), 5.0).unwrap();
    assert_near(mesh.center_distance, 35.0, 1e-12);
    let least = gap(&gear, &spur(mate, 5.0), &mesh);
    assert!(
        least > 0.95 * wanted && least < 1.05 * wanted + 0.01,
        "{least}"
    );
    // teeth of another height do not fit, although the numbers are the same
    let other = RackSpec {
        plane: ToothPlane::Normal,
        ..size
    };
    let refused = mesh_rack(&gear, &gear_rack(other, 5.0).unwrap()).err();
    assert_eq!(refused, Some(GearError::Mismatch));
    // nor do the teeth of a ring run on a rack
    let ring = internal_gear(
        GearSpec { teeth: 40, ..spec },
        5.0,
        InternalGearOptions::default(),
    );
    let refused = mesh_rack(&ring.unwrap(), &gear_rack(size, 5.0).unwrap()).err();
    assert_eq!(refused, Some(GearError::NoMesh));
}

#[test]
fn only_teeth_that_face_each_other_count_as_contact_with_a_rack() {
    let lean = helical(40.0, GearHand::Right);
    let gear = spur(
        GearSpec {
            lean,
            ..GearSpec::new(24, 2.0)
        },
        1.0,
    );
    let [low, high, thick] = [0.5, 1.0, 20.0].map(|thickness| {
        let spec = RackSpec {
            lean,
            ..RackSpec::new(3, 2.0)
        };
        mesh_rack(&gear, &gear_rack(spec, thickness).unwrap())
            .unwrap()
            .contact
    });
    assert_near(thick, high, 1e-12);
    // every mm of teeth that face each other adds this much
    assert_near(high - low, 0.5 * sin(radians(40.0)) / (PI * 2.0), 1e-9);
}

#[test]
fn a_rack_touches_a_gear_as_a_very_large_gear_does() {
    let small = spur(GearSpec::new(24, 2.0), 5.0);
    let rack = gear_rack(RackSpec::new(4, 2.0), 5.0).unwrap();
    let d = mesh_rack(&small, &rack).unwrap();
    let huge = external(GearSpec::new(200_000, 2.0));
    let wanted = mesh_gears(&small.geometry, &huge, 5.0).unwrap().contact;
    assert_near(d.contact, wanted, 1e-3);
}

#[test]
fn bevel_gears_print_on_their_wide_end() {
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
        let [first, second] = b.cone_angles;
        assert_near(first + second, shaft_angle, 1e-9);
        // both cones have the same tip and the same length
        let reach = teeth as f64 / sin(radians(first));
        assert_near(reach, mate_teeth as f64 / sin(radians(second)), 1e-9);
        assert_prints(&b.drive.first);
        assert_prints(&b.drive.second);
        // all of the teeth come closest to the other gear at their narrow end
        let narrow = 0.2 * cos(TWENTY) * (reach - face) / reach;
        let placed = b.drive.second.moved(b.drive.place.map()).unwrap();
        let near = room(&b.drive.first, &placed);
        assert!(near > 0.95 * narrow && near < 1.3 * narrow, "{near}");
    }
}

#[test]
fn bevel_gears_touch_as_the_flat_gears_of_the_same_curve_do() {
    let b = bevel_gears(BevelSpec::new(24, 32, 2.0, 10.0)).unwrap();
    // rolled flat, the backs of the cones show teeth as on gears with 24 / 0.8 and 32 / 0.6 teeth
    assert_near(b.cone_angles[0], 36.869_897_645_844, 1e-9);
    let [first, second] = [30, 53].map(|teeth| external(GearSpec::new(teeth, 2.0)));
    let alike = mesh_gears(&first, &second, 5.0).unwrap().contact;
    assert_near(b.drive.contact, alike, 0.02);
}

/// 18 teeth of 1.5 mm and a worm of 14 mm
fn worm() -> WormSpec {
    let sizes = WormSizes {
        worm_diameter: 14.0,
        worm_length: 14.0,
        wheel_thickness: 5.0,
    };
    WormSpec {
        tolerance: Tolerance::new(0.02, 15.0).unwrap(),
        ..WormSpec::new(18, 1.5, sizes)
    }
}

#[test]
fn a_worm_has_the_lead_of_its_threads() {
    for (starts, hand) in [(1, GearHand::Right), (3, GearHand::Left)] {
        let w = worm_drive(WormSpec {
            starts,
            hand,
            flank_thinning: 0.1,
            worm_bore: Some(5.0),
            ..worm()
        })
        .unwrap();
        let sine = 1.5 * starts as f64 / 14.0;
        assert_near(sin(radians(w.lead_angle)), sine, 1e-12);
        assert_near(w.reduction(), 18.0 / starts as f64, 1e-12);
        let slant = (1.0 - sine * sine).sqrt();
        assert_near(w.lead, PI * 1.5 * starts as f64 / slant, 1e-9);
        assert_prints(&w.drive.first);
        let wanted = 0.2 * cos(TWENTY) * slant + 0.02;
        let near = room(
            &w.drive.first,
            &w.drive.second.moved(w.drive.place.map()).unwrap(),
        );
        assert!(near > 0.95 * wanted && near < 1.5 * wanted, "{near}");
    }
    let odd = WormSpec {
        wheel_teeth: 19,
        starts: 3,
        ..worm()
    };
    assert_near(worm_drive(odd).unwrap().reduction(), 19.0 / 3.0, 1e-12);
}

#[test]
fn a_worm_drive_takes_the_sizes_of_a_table() {
    // module 2 in the plane of the wheel, 24 teeth and a worm of 20 mm
    let sizes = WormSizes {
        worm_diameter: 20.0,
        worm_length: 16.0,
        wheel_thickness: 6.0,
    };
    let w = worm_drive(WormSpec {
        plane: ToothPlane::Transverse,
        flank_thinning: 0.1,
        tolerance: worm().tolerance,
        ..WormSpec::new(24, 2.0, sizes)
    })
    .unwrap();
    // one tooth is 2 pi mm around the wheel, and the threads climb by 2 mm in 20 mm
    assert_near(w.lead, 2.0 * PI, 1e-12);
    assert_near(w.lead_angle, 5.710_593_137_499_643, 1e-9);
    // the wheel is 48 mm wide where it rolls, so its middle is 24 + 10 mm away
    let (d, worm) = (&w.drive, &w.drive.second);
    let middle = d.place.point(v3(0.0, 0.0, 8.0));
    assert!((middle - v3(34.0, 0.0, 3.0)).len() < 1e-9);
    // teeth reach out by 2 mm and in by 2.5 mm, on both parts
    assert_near(d.first.bounds().high.x, 26.0, 0.1);
    assert_near(worm.bounds().high.x, 12.0, 0.05);
    let filled = |radius: f64| {
        (0..60)
            .filter(|&i| {
                let (s, c) = sin_cos_degrees(6.0 * f64::from(i));
                worm.contains(v3(radius * c, radius * s, 8.0))
            })
            .count()
    };
    assert_eq!(filled(7.4), 60);
    assert!(filled(7.6) < 60);
}

#[test]
fn a_throated_wheel_wraps_around_the_worm() {
    // the thicker wheel reaches beyond the middle of the worm on both sides
    for (starts, hand, thick) in [(1, GearHand::Right, 8.0), (2, GearHand::Left, 12.0)] {
        let plain = WormSpec {
            starts,
            hand,
            flank_thinning: 0.1,
            wheel_thickness: thick,
            wheel_bore: Some(6.0),
            ..worm()
        };
        let throated = WormSpec {
            throated: true,
            ..plain
        };
        let (plain, throated) = (worm_drive(plain).unwrap(), worm_drive(throated).unwrap());
        assert_eq!(plain.wheel, throated.wheel);
        assert_eq!(plain.drive.second.volume(), throated.drive.second.volume());
        let wheel = &throated.drive.first;
        assert!(is_sound(wheel) && wheel.shell_count() == 1);
        // more tooth at the faces, and the same tip in the middle
        let reach = |solid: &Solid, low: f64, high: f64| {
            let places = solid.places().flatten();
            places
                .filter(|p| p.z >= low && p.z <= high)
                .map(|p| hypot(p.x, p.y))
                .fold(0.0, f64::max)
        };
        let tip = plain.wheel.tip_radius();
        assert_near(reach(&plain.drive.first, 0.0, thick), tip, 1e-6);
        let more = reach(wheel, 0.0, 0.1) - tip;
        assert!(more > 0.3 && more < 1.7, "{more}");
        assert_near(
            reach(wheel, thick / 2.0 - 0.1, thick / 2.0 + 0.1),
            tip,
            0.06,
        );
        assert!(wheel.volume() > plain.drive.first.volume());
        // it runs with its room at each angle
        throated.drive.check(0.15).unwrap();
        let second = &throated.drive.second;
        let near = room(wheel, &second.moved(throated.drive.place.map()).unwrap());
        assert!(near > 0.17 && near < 0.3, "{near}");
    }
    // nothing is left of so thin a worm
    let slim = WormSpec {
        throated: true,
        worm_diameter: 2.9,
        ..worm()
    };
    assert!(worm_drive(slim).is_err());
}

#[test]
fn a_wheel_with_narrow_tips_gets_a_throat_too() {
    // at 30 degrees with this much play the tips are narrower than a quarter of a module
    let plain = WormSpec {
        pressure_angle: 30.0,
        flank_thinning: 0.12,
        ..worm()
    };
    let throated = WormSpec {
        throated: true,
        ..plain
    };
    let (plain, throated) = (worm_drive(plain).unwrap(), worm_drive(throated).unwrap());
    let g = plain.wheel;
    let involute = |angle: f64| tan(angle) - angle;
    let roll = acos(g.base_radius() / g.tip_radius());
    let half = g.half_tooth_angle() + involute(g.pressure_angle()) - involute(roll);
    let land = 2.0 * g.tip_radius() * half;
    assert!(land > 0.0 && land < 0.25 * 1.5, "{land}");
    // the teeth stay as tall as they are, and only the throat is cut from them
    let (plain, wheel) = (&plain.drive.first, &throated.drive.first);
    assert!(is_sound(wheel) && wheel.shell_count() == 1);
    assert_near(wheel.bounds().high.x, plain.bounds().high.x, 0.05);
    assert!(wheel.volume() <= plain.volume() + 1e-6);
    throated.drive.check(0.1).unwrap();
}

#[test]
fn a_throat_goes_with_no_play_and_with_a_thick_wheel() {
    // the wheel is thicker than the throat is wide, and there is no gap between the flanks
    for (thinning, thick) in [(0.0, 5.0), (0.1, 14.0), (0.0, 14.0)] {
        let drive = worm_drive(WormSpec {
            throated: true,
            flank_thinning: thinning,
            wheel_thickness: thick,
            ..worm()
        })
        .unwrap()
        .drive;
        assert!(is_sound(&drive.first) && drive.first.shell_count() == 1);
        let worm = drive.second.moved(drive.place.map()).unwrap();
        let shared = drive.first.intersect(&worm).map_or(0.0, |own| own.volume());
        // facets of flanks that touch may share a little
        assert!(shared < 0.5, "{thinning} {thick}: {shared}");
    }
}

#[test]
fn a_worm_prints_in_two_halves_without_support() {
    let w = worm_drive(WormSpec {
        starts: 2,
        worm_bore: Some(5.0),
        tolerance: Tolerance::STANDARD,
        ..worm()
    })
    .unwrap();
    let halves = w.worm_halves().unwrap();
    let (mut hanging, mut volume) = (0.0, 0.0);
    for h in &halves {
        assert!(h.bounds().low.z.abs() < 1e-9 && h.shell_count() == 1 && is_sound(h));
        hanging += h.overhang(OverhangAngle::new(44.0).unwrap());
        volume += h.volume();
    }
    // only the flat above the shaft hangs over. It is as wide as one side of an octagon around it
    let eighth = 2.0_f64.sqrt() - 1.0;
    let flat = 2.0 * 2.51 * eighth;
    assert_near(hanging, 2.0 * flat * 14.0, 0.1);
    // the corners beside a round shaft of 5 mm are cut away
    let corners = 2.0 * 14.0 * (2.51 * 2.51 * 2.0 * eighth - 2.5 * 2.5 * PI / 4.0);
    assert_near(w.drive.second.volume() - volume, corners, 1.0);
}

/// Why a drive cannot be made, in the words that shapes and gears share
#[derive(Debug, PartialEq)]
enum Refusal {
    Gear(GearError),
    Shape(ShapeErrorKind),
}

fn refusal<T>(made: Result<T, GearError>) -> Option<Refusal> {
    made.err().map(|e| match e {
        GearError::Shape(e) => Refusal::Shape(e.kind),
        e => Refusal::Gear(e),
    })
}

#[test]
fn racks_that_cannot_exist_are_refused() {
    use GearError::{
        BadBacklash, BadClearance, BadHelix, BadModule, BadPressureAngle, BadWall, ClosedRoot,
        PointedTooth, TooFewTeeth,
    };
    let rack = RackSpec::new(4, 2.0);
    let teeth = |teeth| RackSpec { teeth, ..rack };
    let steep = |pressure_angle| RackSpec {
        pressure_angle,
        ..rack
    };
    let deep = |clearance| RackSpec { clearance, ..rack };
    let thin = |flank_thinning| RackSpec {
        flank_thinning,
        ..rack
    };
    for (spec, wanted) in [
        (teeth(1), Refusal::Gear(TooFewTeeth)),
        (teeth(100_000), Refusal::Shape(ShapeErrorKind::TooFine)),
        (teeth(1_000_000), Refusal::Shape(ShapeErrorKind::OutOfReach)),
        (
            RackSpec {
                module: f64::NAN,
                ..rack
            },
            Refusal::Gear(BadModule),
        ),
        (steep(90.0), Refusal::Gear(BadPressureAngle)),
        (steep(40.0), Refusal::Gear(PointedTooth)),
        (deep(1.2), Refusal::Gear(ClosedRoot)),
        (deep(-0.1), Refusal::Gear(BadClearance)),
        (thin(f64::INFINITY), Refusal::Gear(BadBacklash)),
        (thin(1.0), Refusal::Gear(PointedTooth)),
        (
            RackSpec {
                body: Some(0.0),
                ..rack
            },
            Refusal::Gear(BadWall),
        ),
        (
            RackSpec {
                lean: helical(70.0, GearHand::Left),
                ..rack
            },
            Refusal::Gear(BadHelix),
        ),
    ] {
        assert_eq!(refusal(gear_rack(spec, 5.0)), Some(wanted), "{spec:?}");
    }
}

#[test]
fn bevel_gears_that_cannot_exist_are_refused() {
    use GearError::{
        BadBore, BadFace, BadModule, BadShaftAngle, BadShift, BadThickness, PointedTooth,
        TooFewTeeth,
    };
    let bevel = BevelSpec::new(12, 20, 2.0, 6.0);
    let face = |face| BevelSpec { face, ..bevel };
    let leaning = |shaft_angle| BevelSpec {
        shaft_angle,
        ..bevel
    };
    for (spec, wanted) in [
        (BevelSpec { teeth: 3, ..bevel }, TooFewTeeth),
        (
            BevelSpec {
                module: 0.0,
                ..bevel
            },
            BadModule,
        ),
        (face(13.0), BadFace),
        (face(0.0), BadFace),
        (leaning(5.0), BadShaftAngle),
        // the wheel would be a ring
        (leaning(150.0), BadShaftAngle),
        (
            BevelSpec {
                teeth: 8,
                shift: 0.9,
                ..bevel
            },
            PointedTooth,
        ),
        (
            BevelSpec {
                shift: f64::NAN,
                ..bevel
            },
            BadShift,
        ),
        (
            BevelSpec {
                base: Some(-1.0),
                ..bevel
            },
            BadThickness,
        ),
        (
            BevelSpec {
                mate_bore: Some(0.0),
                ..bevel
            },
            BadBore,
        ),
        (
            BevelSpec {
                flank_thinning: 1.0,
                ..bevel
            },
            PointedTooth,
        ),
    ] {
        let refused = refusal(bevel_gears(spec));
        assert_eq!(refused, Some(Refusal::Gear(wanted)), "{spec:?}");
    }
}

#[test]
fn worms_that_cannot_exist_are_refused() {
    use GearError::{BadWorm, PointedTooth, TooFewTeeth};
    let plain = WormSpec {
        worm_length: 12.0,
        tolerance: Tolerance::new(0.05, 20.0).unwrap(),
        ..worm()
    };
    let made = |spec| worm_drive(spec).and_then(|w| w.worm_halves());
    let halves = made(plain).unwrap();
    assert!(hypot(halves[0].volume(), halves[1].volume()) > 500.0);
    for (spec, wanted) in [
        (WormSpec { starts: 0, ..plain }, TooFewTeeth),
        (
            WormSpec {
                wheel_teeth: 3,
                ..plain
            },
            TooFewTeeth,
        ),
        (
            WormSpec {
                worm_length: 0.0,
                ..plain
            },
            BadWorm,
        ),
        // thinner than its own threads
        (
            WormSpec {
                worm_diameter: 3.0,
                ..plain
            },
            BadWorm,
        ),
        (
            WormSpec {
                worm_diameter: 1.4,
                plane: ToothPlane::Transverse,
                ..plain
            },
            BadWorm,
        ),
        (
            WormSpec {
                pressure_angle: 40.0,
                ..plain
            },
            PointedTooth,
        ),
    ] {
        assert_eq!(refusal(made(spec)), Some(Refusal::Gear(wanted)));
    }
}

#[test]
fn a_drive_comes_as_two_named_parts() {
    let gear = spur(GearSpec::new(16, 2.0), 5.0);
    let d = mesh_rack(&gear, &gear_rack(RackSpec::new(6, 2.0), 5.0).unwrap()).unwrap();
    let tree = d.assembly("lift").unwrap();
    let names: Vec<_> = tree.walk().map(|v| v.node.name()).collect();
    assert_eq!(names, ["lift", "lift-first", "lift-second"]);
    let rack = tree.find("lift-second").unwrap();
    assert_eq!(rack.placement().point(ORIGIN), d.place.point(ORIGIN));
}

/// The widest bore that a refusal tells, which has to fit but for a hair
fn widest<T>(bore: f64, make: impl Fn(f64) -> Result<T, GearError>) -> f64 {
    let Err(GearError::BoreTooLarge { most }) = make(bore) else {
        panic!("a bore of {bore} mm fits")
    };
    assert!(make(most - 0.05).is_ok());
    assert!(matches!(
        make(most + 0.001),
        Err(GearError::BoreTooLarge { .. })
    ));
    most
}

#[test]
fn a_bore_that_is_too_wide_is_refused_with_the_one_that_fits() {
    let bevel = |bore| {
        bevel_gears(BevelSpec {
            bore: Some(bore),
            ..BevelSpec::new(12, 20, 2.0, 6.0)
        })
    };
    let most = widest(16.0, bevel);
    assert_near(bevel(2.0).unwrap().widest_bores[0], most, 1e-12);
    let worm = |bore| WormSpec {
        worm_bore: Some(bore),
        worm_length: 12.0,
        tolerance: Tolerance::new(0.05, 20.0).unwrap(),
        ..worm()
    };
    let root = worm(1.0).worm_diameter - 2.5 * worm(1.0).module;
    assert_near(widest(11.0, |b| worm_drive(worm(b))), root, 1e-12);
    // a round hole may be wider than one with a roof that prints
    let halves = |b| worm_drive(worm(b)).and_then(|w| w.worm_halves());
    assert!(widest(9.8, halves) < 9.8);
}

#[test]
fn pairs_whose_teeth_are_thicker_than_their_spaces_are_refused() {
    let wanted = Some(Refusal::Gear(GearError::BadBacklash));
    for flank_thinning in [-0.3, -1e-6] {
        let bevel = BevelSpec::new(12, 20, 2.0, 6.0);
        let bevel = BevelSpec {
            flank_thinning,
            ..bevel
        };
        assert_eq!(refusal(bevel_gears(bevel)), wanted);
        let worm = WormSpec {
            flank_thinning,
            ..worm()
        };
        assert_eq!(refusal(worm_drive(worm)), wanted);
        let made = |thinning: f64| {
            let gear = GearSpec {
                flank_thinning: thinning,
                ..GearSpec::new(16, 2.0)
            };
            spur(gear, 6.0)
        };
        let rack = gear_rack(
            RackSpec {
                flank_thinning,
                ..RackSpec::new(8, 2.0)
            },
            6.0,
        )
        .unwrap();
        assert_eq!(refusal(mesh_rack(&made(0.0), &rack)), wanted);
        // a gear that is thinner by more than that makes room
        let pair = mesh_rack(&made(0.1 - flank_thinning), &rack).unwrap();
        pair.check(0.05).unwrap();
    }
}
