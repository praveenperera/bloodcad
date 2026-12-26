//! How far solids are from each other, and whether they share material

use feruscad_kernel::{
    Affine, BoxPosition, Closest, Direction, InspectErrorKind, Meeting, ORIGIN, RoundOptions,
    ShapeErrorKind, Solid, V3, block, cylinder, v3,
};

fn cube(size: f64, x: f64, y: f64, z: f64) -> Solid {
    block(v3(size, size, size), BoxPosition::Center(v3(x, y, z))).unwrap()
}

fn centered(x: f64, y: f64, z: f64) -> Solid {
    block(v3(x, y, z), BoxPosition::Center(ORIGIN)).unwrap()
}

#[track_caller]
fn assert_near(found: f64, wanted: f64, off: f64) {
    assert!((found - wanted).abs() <= off, "{found} instead of {wanted}");
}

#[track_caller]
fn assert_at(found: V3, wanted: V3) {
    assert!((found - wanted).len() < 1e-12, "{found:?}");
}

#[track_caller]
fn shared(a: &Solid, b: &Solid) -> f64 {
    assert_eq!(a.gap_to(b).unwrap(), None);
    match a.meeting(b).unwrap() {
        Meeting::Overlaps { volume } => volume,
        other => panic!("they share nothing: {other:?}"),
    }
}

#[track_caller]
fn apart(a: &Solid, b: &Solid) -> f64 {
    match a.meeting(b).unwrap() {
        Meeting::Apart { gap } => {
            assert_eq!(a.gap_to(b).unwrap(), Some(gap));
            gap
        }
        other => panic!("they are not apart: {other:?}"),
    }
}

#[test]
fn a_meeting_proves_a_gap_measures_an_overlap_and_admits_what_it_cannot_tell() {
    let a = cube(2.0, 0.0, 0.0, 0.0);
    assert_near(shared(&a, &cube(2.0, 1.5, 0.0, 0.0)), 2.0, 1e-9);
    assert_near(apart(&a, &cube(2.0, 5.0, 6.0, 0.0)), 5.0, 1e-12);
    let tilted = cube(1.0, 0.0, 0.0, 0.0)
        .moved(Affine::turn_y(45.0).then(Affine::shift(v3(3.0, 0.0, 0.0))))
        .unwrap();
    assert_near(apart(&a, &tilted), 2.0 - 0.5_f64.sqrt(), 1e-12);
    // contact, and an overlap of a hundredth of a micron that Booleans drop as a speck
    assert_eq!(
        a.meeting(&cube(2.0, 2.0, 0.5, 0.0)).unwrap(),
        Meeting::Unclear
    );
    let speck = cube(2.0, 1.99999, 0.5, 0.0);
    let none = a.intersect(&speck).map(|s| s.volume());
    assert_eq!(none.map_err(|e| e.kind), Err(ShapeErrorKind::Nothing));
    assert_eq!(a.meeting(&speck).unwrap(), Meeting::Unclear);
    assert_eq!(a.gap_to(&speck).unwrap(), None);
    assert_near(apart(&a, &cube(2.0, 2.00001, 0.5, 0.0)), 1e-5, 1e-12);
}

#[test]
fn a_core_overlaps_and_the_same_core_in_a_cavity_is_apart() {
    let shell = cube(6.0, 0.0, 0.0, 0.0);
    let core = cube(2.0, 0.0, 0.0, 0.0);
    assert_near(shared(&shell, &core), 8.0, 1e-9);
    assert_near(shared(&core, &shell), 8.0, 1e-9);
    let hollow = shell.cut(&cube(4.0, 0.0, 0.0, 0.0)).unwrap();
    assert_near(apart(&hollow, &core), 1.0, 1e-12);
    // a rod through a plate crosses it without a corner of one inside the other
    let rod = shared(&centered(8.0, 8.0, 1.0), &centered(1.0, 1.0, 9.0));
    assert_near(rod, 1.0, 1e-9);
}

#[test]
fn the_closest_points_lie_on_faces_edges_and_corners() {
    let a = cube(2.0, 0.0, 0.0, 0.0);
    let far = a.closest_points(&cube(2.0, 5.0, 6.0, 7.0)).unwrap();
    assert_near(far.distance, 50.0_f64.sqrt(), 1e-12);
    assert_at(far.first, v3(1.0, 1.0, 1.0));
    assert_at(far.second, v3(4.0, 5.0, 6.0));
    let edges = a.closest_points(&cube(2.0, 5.0, 6.0, 0.0)).unwrap();
    assert_near(edges.distance, 5.0, 1e-12);
    assert_near(edges.first.z, edges.second.z, 1e-12);
    // two rods that cross at a right angle are closest where their axes pass
    let rod = |at, axis| {
        let options = RoundOptions {
            at,
            axis,
            centered: true,
            ..RoundOptions::default()
        };
        cylinder(1.0, 20.0, options).unwrap()
    };
    let across = rod(v3(0.0, 5.0, 0.0), Direction::X);
    let rods = rod(ORIGIN, Direction::Z).closest_points(&across).unwrap();
    assert_near(rods.distance, 3.0, 0.02);
    let Closest {
        distance,
        first,
        second,
    } = a.closest_points(&cube(2.0, 1.0, 1.0, 1.0)).unwrap();
    assert_eq!((distance, first), (0.0, second));
}

#[test]
fn the_nearest_place_of_a_surface_is_found_from_both_sides() {
    let a = cube(2.0, 0.0, 0.0, 0.0);
    let near = a.nearby();
    for (p, wanted) in [
        (v3(4.0, 0.5, 0.5), v3(1.0, 0.5, 0.5)),
        (v3(0.9, 0.0, 0.0), v3(1.0, 0.0, 0.0)),
    ] {
        assert_at(a.nearest(p).unwrap(), wanted);
        assert_eq!(near.nearest(p), a.nearest(p).unwrap());
        assert_near(a.distance_to(p), (p - wanted).len(), 1e-12);
    }
    let away = a.closest_points(&cube(2.0, 5.0, 0.0, 0.0)).unwrap();
    assert_near(away.distance, 3.0, 1e-12);
    for bad in [f64::NAN, f64::INFINITY, 2e6] {
        let refused = a.nearest(v3(bad, 0.0, 0.0)).unwrap_err();
        assert_eq!(refused.kind, InspectErrorKind::BadNumber);
    }
}

#[test]
fn a_prepared_solid_gives_the_same_distances() {
    let hole = RoundOptions {
        at: v3(1.0, 0.0, -5.0),
        ..RoundOptions::default()
    };
    let plate = block(v3(10.0, 8.0, 6.0), BoxPosition::Center(v3(0.0, 0.0, 3.0))).unwrap();
    let s = plate.cut(&cylinder(2.0, 20.0, hole).unwrap()).unwrap();
    let near = s.nearby();
    // on the wall of the hole, in the hole, in the material, on a face, and far away
    for (p, wanted) in [
        (v3(3.0, 0.0, 3.0), 0.0),
        (v3(1.0, 0.0, 3.0), 2.0),
        (v3(-3.0, 0.0, 3.0), 2.0),
        (v3(-4.0, 3.0, 6.0), 0.0),
        (v3(-4.0, 3.0, 106.0), 100.0),
    ] {
        let found = p.distance_to(near.nearest(p));
        assert_near(found, s.distance_to(p), 1e-12);
        assert_near(found, wanted, 0.02);
    }
}
