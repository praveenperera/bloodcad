use std::collections::BTreeSet;

use feruscad_kernel::{FaceNumber, MateGeometry, RoundOptions, ShapeErrorKind, Surface, cylinder};

use super::super::*;

#[test]
fn a_standard_gear_has_the_circles_of_the_textbook() {
    // 24 teeth of module 2 at 20 degrees
    let spec = GearSpec::new(24, 2.0);
    let g = external(spec);
    assert_near(g.pitch_radius(), 24.0, 1e-12);
    assert_near(g.base_radius(), 22.552_622_898_861, 1e-9);
    assert_near(g.tip_radius(), 26.0, 1e-12);
    assert_near(g.root_radius(), 21.5, 1e-12);
    assert_near(g.tooth_thickness(), PI, 1e-12);
    assert_near(g.tooth_pitch(), PI / 12.0, 1e-15);
    assert_near(
        g.tip_pressure_angle(),
        acos(22.552_622_898_861 / 26.0),
        1e-9,
    );
    assert_near(g.pressure_angle(), TWENTY, 1e-15);
    // a shift of 0.5 modules moves the circles by 1 mm and widens the tooth by 2 x m tan 20
    let shifted = external(GearSpec { shift: 0.5, ..spec });
    assert_near(shifted.tip_radius(), 27.0, 1e-12);
    assert_near(shifted.root_radius(), 22.5, 1e-12);
    assert_near(shifted.tooth_thickness(), PI + 0.727_940_468_5, 1e-9);
    let thin = external(GearSpec {
        flank_thinning: 0.1,
        ..spec
    });
    assert_near(thin.tooth_thickness(), PI - 0.2, 1e-12);
    let ring = internal(GearSpec::new(40, 2.0));
    assert_near(ring.tip_radius(), 38.0, 1e-12);
    assert_near(ring.root_radius(), 42.5, 1e-12);
    assert_eq!(ring.undercut(), 0.0);
    // a helix of 30 degrees widens the pitch circle by 1 / cos 30, and the teeth keep their height
    let leaning = external(GearSpec {
        lean: helical(30.0, GearHand::Left),
        ..spec
    });
    assert_near(leaning.pitch_radius(), 27.712_812_921_102, 1e-9);
    assert_near(leaning.tip_radius() - leaning.pitch_radius(), 2.0, 1e-12);
    assert_near(tan(leaning.pressure_angle()), 0.420_276_625, 1e-8);
    let few = external(GearSpec::new(12, 2.0));
    assert_near(few.undercut(), 1.0 - 6.0 * 0.116_977_778_440_511, 1e-12);
    assert_eq!(g.undercut(), 0.0);
}

#[test]
fn a_gear_with_sizes_across_the_axis_has_the_cut_of_a_spur_gear() {
    for (kind, teeth, shift) in [(GearKind::External, 17, 0.2), (GearKind::Internal, 40, 0.0)] {
        let made = |spec| GearGeometry::new(spec, kind).unwrap();
        let flat = GearSpec {
            shift,
            ..GearSpec::new(teeth, 2.0)
        };
        let across = GearSpec {
            plane: ToothPlane::Transverse,
            ..flat
        };
        let plain = made(flat);
        // straight teeth are the same both ways
        assert_eq!(made(across).tooth_thickness(), plain.tooth_thickness());
        for degrees in [10.0, 45.0, 60.0] {
            let lean = helical(degrees, GearHand::Left);
            let g = made(GearSpec { lean, ..across });
            assert_near(g.pitch_radius(), teeth as f64, 1e-12);
            assert_near(g.base_radius(), plain.base_radius(), 1e-12);
            assert_near(g.tip_radius(), plain.tip_radius(), 1e-12);
            assert_near(g.root_radius(), plain.root_radius(), 1e-12);
            assert_near(g.half_tooth_angle(), plain.half_tooth_angle(), 1e-12);
            assert_near(g.pressure_angle(), TWENTY, 1e-12);
        }
    }
}

/// The faces of a solid that lie on a cylinder, with the radius and whether they are hollow
fn cylinders(s: &Solid) -> Vec<(FaceNumber, f64, bool)> {
    let faces: BTreeSet<_> = s.face_numbers().iter().copied().collect();
    faces
        .into_iter()
        .filter_map(|f| match s.surface(f) {
            Some(Surface::Cylinder { radius, hollow, .. }) => Some((f, radius, hollow)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_bore_and_an_outside_stay_round_and_straight_while_the_teeth_wind() {
    for lean in [helical(20.0, GearHand::Right), arrow(35.0, GearHand::Left)] {
        let spec = GearSpec {
            plane: ToothPlane::Transverse,
            lean,
            ..GearSpec::new(18, 1.25)
        };
        let bore = ExternalGearOptions {
            bore: Some(5.0),
            ..ExternalGearOptions::default()
        };
        let gear = external_gear(spec, 8.0, bore).unwrap().solid;
        let wall = InternalGearOptions {
            wall: Some(7.0),
            ..InternalGearOptions::default()
        };
        let ring = internal_gear(GearSpec { teeth: 48, ..spec }, 8.0, wall)
            .unwrap()
            .solid;
        for (s, radius, hollow) in [(&gear, 2.5, true), (&ring, 37.0, false)] {
            let all_cyls = cylinders(s);
            let round: Vec<_> = all_cyls
                .iter()
                .copied()
                .filter(|&(_, _, h)| h == hollow)
                .collect();
            assert_eq!(round.len(), 1);
            assert_eq!((round[0].1, round[0].2), (radius, hollow));
            assert!(is_sound(s) && s.euler() == 0);
            // every facet runs from one end to the other, so there are two triangles for each
            let on_wall: Vec<_> = s
                .triangles()
                .filter(|&t| s.face_numbers()[t] == round[0].0)
                .collect();
            for &t in &on_wall {
                for p in s.triangle(t) {
                    assert_near((p.x * p.x + p.y * p.y).sqrt(), radius, 1e-12);
                    assert!(p.z == 0.0 || p.z == 8.0);
                }
            }
            let around = s
                .points()
                .iter()
                .filter(|p| p.z == 0.0 && ((p.x * p.x + p.y * p.y).sqrt() - radius).abs() < 1e-9)
                .count();
            assert_eq!(on_wall.len(), 2 * around);
            // and as many facets as any other circle of this size has
            let rod = cylinder(radius, 8.0, RoundOptions::default()).unwrap();
            let facets = rod.points().iter().filter(|p| p.z == 0.0).count();
            assert!(facets > 30);
            assert_eq!(around, facets);
        }
        // the outline of a ring is its first wall, as for any other sweep
        assert_eq!(cylinders(&ring)[0].0, FaceNumber::wall(0));
        assert_near(ring.bounds().size().x, 74.0, 1e-9);
    }
}

#[test]
fn a_mate_finds_the_axis_of_a_bore() {
    let spec = GearSpec {
        lean: arrow(35.0, GearHand::Left),
        ..GearSpec::new(12, 2.0)
    };
    let bore = ExternalGearOptions {
        bore: Some(6.0),
        ..ExternalGearOptions::default()
    };
    let gear = external_gear(spec, 8.0, bore).unwrap().solid;
    let round = cylinders(&gear)
        .into_iter()
        .find(|&(_, _, hollow)| hollow)
        .unwrap()
        .0;
    let wall: Vec<_> = gear
        .triangles()
        .filter(|&t| gear.face_numbers()[t] == round)
        .collect();
    let bore = gear.choose_faces(&wall).unwrap();
    assert!(matches!(gear.mate_faces(&bore), Ok(MateGeometry::Line(_))));
}

#[test]
fn a_bore_that_touches_the_roots_of_winding_teeth_is_refused() {
    let spec = GearSpec {
        lean: helical(20.0, GearHand::Right),
        ..GearSpec::new(24, 2.0)
    };
    let root = external(spec).root_radius();
    let bored = |bore| {
        let options = ExternalGearOptions {
            bore: Some(bore),
            ..ExternalGearOptions::default()
        };
        external_gear(spec, 4.0, options)
    };
    // 0.02 mm are left behind the facets, or nothing
    assert!(is_sound(&bored(2.0 * root - 0.04).unwrap().solid));
    assert_eq!(
        kind_of(bored(2.0 * root - 1e-9)),
        ShapeErrorKind::SelfCrossing
    );
}

fn kind_of(made: Result<Gear, GearError>) -> ShapeErrorKind {
    match made {
        Err(GearError::Shape(e)) => e.kind,
        other => panic!("{:?}", other.map(|g| g.geometry)),
    }
}

#[test]
fn gears_that_cannot_exist_are_refused() {
    use GearError::{
        BadBacklash, BadClearance, BadFootRelief, BadHelix, BadModule, BadPressureAngle, BadShift,
        BadTipCut, ClosedRoot, NoFlank, PointedTooth, TooFewTeeth,
    };
    use GearKind::{External, Internal};
    let spec = GearSpec::new(24, 2.0);
    let teeth = |teeth| GearSpec { teeth, ..spec };
    for (spec, kind, wanted) in [
        (teeth(3), External, TooFewTeeth),
        (
            GearSpec {
                module: 0.0,
                ..spec
            },
            External,
            BadModule,
        ),
        (
            GearSpec {
                pressure_angle: 90.0,
                ..spec
            },
            External,
            BadPressureAngle,
        ),
        (
            GearSpec {
                shift: f64::NAN,
                ..spec
            },
            External,
            BadShift,
        ),
        (
            GearSpec {
                clearance: -0.1,
                ..spec
            },
            External,
            BadClearance,
        ),
        (
            GearSpec {
                tip_cut: -0.1,
                ..spec
            },
            External,
            BadTipCut,
        ),
        (
            GearSpec {
                tip_cut: 9.0,
                ..spec
            },
            Internal,
            NoFlank,
        ),
        // shorter teeth than this have nothing left over the root
        (
            GearSpec {
                tip_cut: 1.68,
                ..spec
            },
            External,
            NoFlank,
        ),
        (
            GearSpec {
                tip_cut: 2.1,
                ..spec
            },
            Internal,
            NoFlank,
        ),
        (
            GearSpec {
                foot_relief: -0.1,
                ..spec
            },
            External,
            BadFootRelief,
        ),
        (
            GearSpec {
                foot_relief: f64::NAN,
                ..spec
            },
            External,
            BadFootRelief,
        ),
        (
            GearSpec {
                foot_relief: 0.1,
                ..spec
            },
            Internal,
            BadFootRelief,
        ),
        // a rack at 35 degrees comes to a point before it is deep enough
        (
            GearSpec {
                pressure_angle: 35.0,
                ..spec
            },
            External,
            ClosedRoot,
        ),
        (
            GearSpec {
                flank_thinning: f64::INFINITY,
                ..spec
            },
            External,
            BadBacklash,
        ),
        (
            GearSpec {
                lean: helical(0.0, GearHand::Left),
                ..spec
            },
            External,
            BadHelix,
        ),
        (
            GearSpec {
                shift: 0.5,
                ..teeth(4)
            },
            External,
            PointedTooth,
        ),
        (
            GearSpec {
                shift: -1.0,
                ..teeth(4)
            },
            External,
            ClosedRoot,
        ),
        (
            GearSpec {
                shift: -1.5,
                ..teeth(10)
            },
            External,
            NoFlank,
        ),
        (teeth(5), Internal, PointedTooth),
    ] {
        let refused = GearGeometry::new(spec, kind).err();
        assert_eq!(refused, Some(wanted), "{spec:?}");
    }
}

#[test]
fn sharp_and_round_cutters_both_make_gears() {
    // a fully round cutter leaves nothing of the root circle, and one without clearance is sharp
    let spec = GearSpec::new(24, 2.0);
    let round = GearSpec {
        pressure_angle: 25.0,
        ..spec
    };
    assert!(spur(round, 3.0).solid.volume() > 1000.0);
    let sharp = GearSpec {
        clearance: 0.0,
        ..spec
    };
    let ring = internal_gear(sharp, 3.0, InternalGearOptions::default()).unwrap();
    assert!(is_sound(&ring.solid) && ring.solid.volume() > 500.0);
}

#[test]
fn gears_refuse_sizes_that_leave_no_body() {
    let size = GearSpec::new(24, 2.0);
    let made = |spec, thickness, bore| {
        let options = ExternalGearOptions {
            bore,
            ..ExternalGearOptions::default()
        };
        external_gear(spec, thickness, options)
    };
    for (thickness, bore, wanted) in [
        (0.0, None, GearError::BadThickness),
        (f64::NAN, None, GearError::BadThickness),
        (
            5.0,
            Some(43.0),
            GearError::BoreTooLarge {
                most: 2.0 * external(size).root_radius(),
            },
        ),
        (5.0, Some(-1.0), GearError::BadBore),
    ] {
        assert_eq!(made(size, thickness, bore).err(), Some(wanted));
    }
    let many = GearSpec {
        teeth: 5000,
        ..size
    };
    assert_eq!(kind_of(made(many, 5.0, None)), ShapeErrorKind::TooFine);
    let ring = |thickness, wall| {
        let options = InternalGearOptions {
            wall: Some(wall),
            ..InternalGearOptions::default()
        };
        internal_gear(size, thickness, options)
    };
    // the roots of a ring are 1.25 modules from its pitch circle
    let least = 1.25 * size.module;
    let Err(GearError::WallTooThin { least: told }) = ring(5.0, 2.5) else {
        panic!("a thin ring was made")
    };
    assert_near(told, least, 1e-9);
    assert_eq!(ring(5.0, 0.0).err(), Some(GearError::BadWall));
    assert_eq!(ring(-5.0, 6.0).err(), Some(GearError::BadThickness));
    assert!(is_sound(&ring(5.0, 2.9).unwrap().solid));
}
