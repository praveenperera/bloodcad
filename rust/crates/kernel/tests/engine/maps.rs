use bloodcad_kernel::{
    Affine, Affine2, Axis, Direction, ORIGIN, Plane, PlaneName, ShapeErrorKind, V3, v2, v3,
};

use crate::support::{assert_close, assert_near, assert_refused, cornered, shift};

#[track_caller]
fn assert_at(found: V3, x: f64, y: f64, z: f64) {
    assert!(
        found.distance_to(v3(x, y, z)) <= 1e-12,
        "{found:?} instead of ({x}, {y}, {z})"
    );
}

#[test]
fn maps_move_points_where_they_should() {
    let p = v3(1.0, 2.0, 3.0);
    let turned = Affine::turn_z(90.0).then(shift(10.0, 0.0, 0.0));
    assert_at(turned.point(p), 8.0, 1.0, 3.0);
    let upright = Axis {
        through: v3(1.0, 0.0, 0.0),
        ..Axis::default()
    };
    assert_at(Affine::turn(90.0, upright).point(p), -1.0, 0.0, 3.0);
    let slanted = Axis {
        direction: Direction::new(v3(1.0, 1.0, 1.0)).unwrap(),
        ..Axis::default()
    };
    assert_at(Affine::turn(120.0, slanted).point(p), 3.0, 1.0, 2.0);
    let wide = Affine::scale(2.0, 1.0, 1.0, v3(1.0, 0.0, 0.0));
    assert_at(wide.point(v3(3.0, 5.0, 0.0)), 5.0, 5.0, 0.0);
    let side = Plane::named(PlaneName::Yz, 4.0).unwrap();
    assert_at(Affine::mirror(side).point(p), 7.0, 2.0, 3.0);
    assert_at(Affine::onto(side).point(p), 7.0, 1.0, 2.0);
    let floor = Plane::named(PlaneName::Xy, 0.0).unwrap();
    assert!(Affine::mirror(floor).mirrors());
    assert!(!Affine::turn_x(30.0).mirrors());
    let flat = Affine2::turn(90.0).then(Affine2::shift(1.0, 0.0));
    assert_close(flat.point(v2(2.0, 0.0)), 1.0, 2.0, 1e-12);
}

#[test]
fn a_solid_refuses_maps_that_would_break_it() {
    let b = cornered(1.0, 1.0, 1.0);
    let scaled = |x, y, z| b.moved(Affine::scale(x, y, z, ORIGIN));
    for bad in [f64::NAN, f64::INFINITY, 1e9] {
        assert_refused(b.moved(shift(bad, 0.0, 0.0)), ShapeErrorKind::OutOfReach);
    }
    assert_refused(
        b.moved(Affine::turn_x(f64::NAN)),
        ShapeErrorKind::OutOfReach,
    );
    assert_refused(scaled(1.0, 1.0, 0.0), ShapeErrorKind::Singular);
    assert_refused(scaled(1e9, 1.0, 1.0), ShapeErrorKind::OutOfReach);
    // several harmless steps can add up to a flat map
    let squeeze = Affine {
        x: v3(1.0, 0.0, 0.0),
        y: v3(1.0, 1e-4, 0.0),
        z: v3(0.0, 0.0, 1.0),
        origin: ORIGIN,
    };
    assert_near(b.moved(squeeze).unwrap().volume(), 1e-4, 1e-12);
    let thin = Affine::scale(1.0, 1e-4, 1.0, ORIGIN);
    assert_refused(
        b.moved(squeeze.then(thin).then(thin)),
        ShapeErrorKind::Singular,
    );
}

#[test]
fn a_move_that_rounds_the_solid_away_is_refused() {
    let b = cornered(1.0, 1.0, 1.0);
    let tiny = Affine::scale(1e-20, 1e-20, 1e-20, ORIGIN);
    assert_refused(
        b.moved(tiny.then(shift(100.0, 100.0, 100.0))),
        ShapeErrorKind::Singular,
    );
    let flat = Affine::scale(-1.0, 1.0, 1e-20, ORIGIN);
    assert_refused(
        b.moved(flat.then(shift(0.0, 0.0, 100.0))),
        ShapeErrorKind::Singular,
    );
    let small = b.moved(Affine::scale(1e-3, 1e-3, 1e-3, ORIGIN)).unwrap();
    assert_near(small.volume(), 1e-9, 1e-20);
}

#[test]
fn checked_columns_keep_shear_and_refuse_flat_or_endless_maps() {
    let x = v3(1.0, 0.0, 0.0);
    let y = v3(1.0, 1.0, 0.0);
    let z = v3(0.0, 0.0, 1.0);
    let m = Affine::from_columns(x, y, z, z).unwrap();
    assert_at(m.point(y), 2.0, 1.0, 1.0);
    assert_at(m.columns()[1], 1.0, 1.0, 0.0);
    assert_refused(
        Affine::from_columns(x, y, x, ORIGIN),
        ShapeErrorKind::Singular,
    );
    assert_refused(
        Affine::from_columns(x, y, z, v3(f64::NAN, 0.0, 0.0)),
        ShapeErrorKind::OutOfReach,
    );
    assert!(!v2(0.0, f64::INFINITY).is_finite());
}

#[test]
fn flat_maps_scale_turn_mirror_and_stretch_about_a_point() {
    let p = v2(3.0, 1.0);
    let center = v2(1.0, 1.0);
    let zero = v2(0.0, 0.0);
    assert_close(
        Affine2::scale_about(2.0, 3.0, center).point(p),
        5.0,
        1.0,
        1e-12,
    );
    assert_close(Affine2::turn_about(90.0, center).point(p), 1.0, 3.0, 1e-12);
    let mirror = Affine2::mirror(zero, v2(1.0, 1.0)).unwrap();
    assert_close(mirror.point(p), 1.0, 3.0, 1e-12);
    let stretch = Affine2::stretch(2.0, v2(1.0, 1.0), zero).unwrap();
    assert_close(stretch.point(p), 5.0, 3.0, 1e-12);
    assert_refused(Affine2::mirror(p, zero), ShapeErrorKind::Degenerate);
}
