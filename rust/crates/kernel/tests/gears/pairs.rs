use bloodcad_kernel::{Placement, v3};

use super::super::*;

fn meshed(a: GearSpec, b: GearSpec) -> GearMesh {
    mesh_gears(&external(a), &external(b), 3.0).unwrap()
}

fn thinned(teeth: usize, module: f64, flank_thinning: f64) -> GearSpec {
    GearSpec {
        flank_thinning,
        ..GearSpec::new(teeth, module)
    }
}

#[test]
fn gears_with_backlash_turn_without_touching() {
    for lean in [
        Teeth::Straight,
        helical(20.0, GearHand::Right),
        arrow(30.0, GearHand::Left),
    ] {
        let spec = GearSpec {
            lean,
            ..thinned(20, 1.5, 0.1)
        };
        let first = spur(spec, 6.0);
        let mate = GearSpec {
            teeth: 31,
            lean: lean.mirrored(),
            ..spec
        };
        let second = spur(mate, 6.0);
        let mesh = mesh_gears(&first.geometry, &second.geometry, 6.0).unwrap();
        let slant = match lean {
            Teeth::Straight => 1.0,
            Teeth::Helical { degrees, .. } | Teeth::Herringbone { degrees, .. } => {
                cos(radians(degrees))
            }
        };
        assert_near(mesh.center_distance, 51.0 * 1.5 / 2.0 / slant, 1e-9);
        // both thinnings together, measured square to the flanks, and a little more for the facets
        let wanted = 0.2 * cos(TWENTY) * slant;
        let beside = gap(&first, &second, &mesh);
        assert!(beside > wanted - 0.001 && beside < wanted + 0.02);
        let ring = ring_around(&first, 47, 6.0);
        let mesh = mesh_gears(&first.geometry, &ring.geometry, 6.0).unwrap();
        let inside = gap(&first, &ring, &mesh);
        assert!(inside > wanted - 0.001 && inside < wanted + 0.02);
    }
}

#[test]
fn gears_without_backlash_touch_and_half_a_tooth_off_they_collide() {
    let spec = GearSpec::new(24, 2.0);
    let other = GearSpec { teeth: 30, ..spec };
    let (first, second) = (spur(spec, 3.0), spur(other, 3.0));
    let mesh = mesh_gears(&first.geometry, &second.geometry, 3.0).unwrap();
    assert!(mesh.contact > 1.6 && mesh.contact < 1.7);
    // facets take up to 0.01 mm off each flank
    let touching = gap(&first, &second, &mesh);
    assert!(touching > -0.01 && touching < 0.02);
    let off = GearMesh {
        place: Placement::shift(v3(54.0, 0.0, 0.0)).unwrap(),
        ..mesh
    };
    assert!(gap(&first, &second, &off) < -5.0);
    let ring = ring_around(&first, 60, 3.0);
    let mesh = mesh_gears(&first.geometry, &ring.geometry, 3.0).unwrap();
    let inside = gap(&first, &ring, &mesh);
    assert!(inside > -0.01 && inside < 0.02);
    // shifted gears sit farther apart, inv w = inv a + 2 (x1 + x2) tan a / (z1 + z2)
    let wide = meshed(
        GearSpec { shift: 0.3, ..spec },
        GearSpec {
            shift: 0.2,
            ..other
        },
    );
    let wanted = 0.014_904_383_867_3 + tan(TWENTY) / 54.0;
    assert_near(involute(wide.working_angle), wanted, 1e-12);
    let distance = 54.0 * cos(TWENTY) / cos(wide.working_angle);
    assert_near(wide.center_distance, distance, 1e-9);
}

#[test]
fn gears_with_few_teeth_turn_without_a_collision() {
    // 0.05 mm off each flank leaves 0.1 cos 20 between them, wherever the tips reach into the roots
    let wanted = 0.1 * cos(TWENTY);
    for (few, many, shift, other) in [
        (5, 30, 0.0, 0.0),
        (5, 5, 0.0, 0.0),
        (7, 7, 0.0, 0.0),
        (8, 40, 0.0, 0.0),
        (8, 30, 0.4, -0.4),
        (12, 12, 0.3, 0.3),
    ] {
        let small = GearSpec {
            shift,
            ..thinned(few, 2.0, 0.05)
        };
        let large = GearSpec {
            shift: other,
            teeth: many,
            ..small
        };
        let gap = gap(&spur(small, 3.0), &spur(large, 3.0), &meshed(small, large));
        assert!(gap > wanted - 1e-6 && gap < wanted + 0.01, "{few} {gap}");
    }
}

#[test]
fn undercut_teeth_touch_only_on_what_is_left_of_the_involute() {
    // a rack at 20 degrees cuts gears cleanly from 17.1 teeth, and 5 need 0.708 modules of shift
    let small = external(GearSpec::new(5, 2.0));
    let large = external(GearSpec::new(30, 2.0));
    assert_near(small.undercut(), 1.0 - 2.5 * 0.116_977_778_440_511, 1e-12);
    // counting the contact below the base circle too would give 1.44, but these gears lose touch
    // between teeth
    let string = |r: f64| (r * r - small.base_radius() * small.base_radius()).sqrt();
    let line = string(7.0) - string(small.flank_radius());
    let contact = mesh_gears(&small, &large, 3.0).unwrap().contact;
    assert_near(contact, line / (2.0 * PI * cos(TWENTY)), 1e-12);
    assert!(contact > 0.6 && contact < 0.7);
}

#[test]
fn ring_teeth_end_where_the_gear_inside_can_touch_them() {
    let wanted = 0.1 * cos(TWENTY);
    for (inside, around) in [(5, 40), (12, 39), (20, 28)] {
        let gear = spur(thinned(inside, 2.0, 0.05), 3.0);
        let plain = internal(thinned(around, 2.0, 0.05));
        let full = mesh_gears(&gear.geometry, &plain, 3.0).unwrap();
        assert!(full.tip_cut > 0.2);
        let ring = ring_around(&gear, around, 3.0);
        let mesh = mesh_gears(&gear.geometry, &ring.geometry, 3.0).unwrap();
        // the shorter teeth lose no contact
        assert_near(mesh.contact, full.contact, 1e-9);
        let gap = gap(&gear, &ring, &mesh);
        assert!(gap > wanted - 1e-6 && gap < wanted + 0.01, "{inside} {gap}");
    }
    let g = external(thinned(20, 2.0, 0.05));
    assert_eq!(mesh_gears(&g, &g, 3.0).unwrap().tip_cut, 0.0);
}

#[test]
fn a_ring_with_too_few_more_teeth_is_refused_with_the_number_that_works() {
    let gear = spur(thinned(20, 2.0, 0.05), 3.0);
    let around = |teeth| {
        internal(GearSpec {
            teeth,
            ..gear.geometry.spec()
        })
    };
    let refused = mesh_gears(&gear.geometry, &around(24), 3.0).unwrap_err();
    assert_eq!(refused, GearError::RingTooSmall { teeth: Some(26) });
    assert!(refused.to_string().ends_with("which needs 26 teeth"));
    // one tooth less still crosses, and the number that was told runs with the whole play
    let refused = mesh_gears(&gear.geometry, &around(25), 3.0).err();
    assert_eq!(refused, Some(GearError::RingTooSmall { teeth: Some(26) }));
    let ring = ring_around(&gear, 26, 3.0);
    let mesh = mesh_gears(&gear.geometry, &ring.geometry, 3.0).unwrap();
    assert!(mesh.gap > 0.0);
    assert!(gap(&gear, &ring, &mesh) > mesh.gap - 0.01);
}

#[test]
fn tips_that_reach_the_feet_are_refused_with_the_height_that_works() {
    // without a clearance, and with shifts that pull the axes closer than the teeth are high
    let tall = GearSpec {
        shift: 0.6,
        clearance: 0.0,
        ..thinned(18, 2.0, 0.05)
    };
    let refused = mesh_gears(&external(tall), &external(tall), 3.0).unwrap_err();
    let GearError::TeethTooTall { tip_cut: Some(cut) } = refused else {
        panic!("{refused:?}")
    };
    let short = |tip_cut| external(GearSpec { tip_cut, ..tall });
    let mesh = mesh_gears(&short(cut), &short(cut), 3.0).unwrap();
    assert!(mesh.gap > -2e-4 && mesh.gap < 2e-3);
    // full tips are 21.2 mm from their axis and roots 17.2 mm, so 38.4 mm have to fit between both
    assert_near(2.0 * cut, 38.4 - mesh.center_distance, 2.2e-3);
    let refused = mesh_gears(&short(cut - 0.001), &short(cut - 0.001), 3.0);
    assert!(matches!(refused, Err(GearError::TeethTooTall { .. })));
}

#[test]
fn no_foot_helps_a_ring_with_too_few_teeth() {
    let spec = GearSpec::new(20, 2.0);
    let ring = internal(GearSpec { teeth: 28, ..spec });
    let mesh = mesh_gears(&external(spec), &ring, 3.0).unwrap();
    assert!(mesh.foot_relief.is_none() && mesh.tip_cut > 0.2);
    // gears side by side never need it
    let beside = meshed(spec, spec);
    assert_eq!((beside.foot_relief, beside.tip_cut), (Some(0.0), 0.0));
}

#[test]
fn a_foot_is_found_right_before_the_teeth_would_fall_off() {
    // 0.25 modules are too little here, and a rack that goes 0.3 deeper cuts the teeth through
    let spec = GearSpec {
        pressure_angle: 14.5,
        ..thinned(4, 1.0, 0.05)
    };
    let ring = internal(GearSpec { teeth: 20, ..spec });
    let mesh = mesh_gears(&external(spec), &ring, 3.0).unwrap();
    let relief = mesh.foot_relief.unwrap();
    assert!(relief > 0.25 && relief < 0.3);
    let hollow = |foot_relief| GearSpec {
        foot_relief,
        ..spec
    };
    let refused = GearGeometry::new(hollow(0.3), GearKind::External).err();
    assert_eq!(refused, Some(GearError::CutOffTooth));
    let gear = spur(hollow(relief), 3.0);
    assert!(is_sound(&gear.solid));
    let mesh = mesh_gears(&gear.geometry, &ring, 3.0).unwrap();
    assert_eq!(mesh.foot_relief, Some(0.0));
}

#[test]
fn a_tip_that_just_reaches_the_root_circle_needs_the_same_foot_at_every_size() {
    for (teeth, around, least, most) in [(24, 60, 0.16, 0.17), (12, 42, 0.2, 0.35)] {
        for module in [0.8, 1.0, 1.25, 3.0] {
            let spec = GearSpec {
                clearance: 0.0,
                ..GearSpec::new(teeth, module)
            };
            let ring = internal(GearSpec {
                teeth: around,
                ..spec
            });
            let mesh = mesh_gears(&external(spec), &ring, 3.0).unwrap();
            let relief = mesh.foot_relief.unwrap();
            assert!(
                relief > least && relief < most,
                "{teeth} {module}: {relief}"
            );
        }
    }
}

#[test]
fn gears_that_do_not_fit_each_other_are_refused() {
    let spec = GearSpec::new(24, 2.0);
    let (g, ring) = (external(spec), internal(spec));
    let coarse = external(GearSpec {
        module: 2.5,
        ..spec
    });
    let right = external(GearSpec {
        lean: helical(20.0, GearHand::Right),
        ..spec
    });
    for (a, b, thickness, wanted) in [
        (&g, &coarse, 3.0, GearError::Mismatch),
        (&right, &right, 3.0, GearError::Mismatch),
        (&right, &g, 3.0, GearError::Mismatch),
        (&g, &ring, 3.0, GearError::NoMesh),
        (&ring, &g, 3.0, GearError::NoMesh),
        (&g, &g, 0.0, GearError::BadThickness),
    ] {
        assert_eq!(mesh_gears(a, b, thickness).err(), Some(wanted));
    }
    // teeth of another height do not fit, although the numbers are the same
    let lean = helical(35.0, GearHand::Right);
    let across = GearSpec {
        plane: ToothPlane::Transverse,
        lean,
        ..GearSpec::new(14, 2.0)
    };
    let square = GearSpec {
        plane: ToothPlane::Normal,
        lean: lean.mirrored(),
        ..across
    };
    let refused = mesh_gears(&external(across), &external(square), 5.0).err();
    assert_eq!(refused, Some(GearError::Mismatch));
}
