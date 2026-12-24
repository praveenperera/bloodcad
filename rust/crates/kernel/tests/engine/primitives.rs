use std::f64::consts::PI;

use bloodcad_kernel::{
    BoxPosition, Direction, ORIGIN, RingOptions, RoundOptions, ShapeErrorKind, Tolerance, block,
    cone, cylinder, ellipsoid, sphere, torus, v3,
};

use crate::support::{assert_near, assert_refused, assert_sound, tolerance};

fn round(tolerance: Tolerance) -> RoundOptions {
    RoundOptions {
        tolerance,
        ..RoundOptions::default()
    }
}

fn ring(tolerance: Tolerance) -> RingOptions {
    RingOptions {
        tolerance,
        ..RingOptions::default()
    }
}

#[test]
fn round_shapes_approach_their_formulas() {
    let fine = tolerance(0.001, 2.0);
    let c = cylinder(5.0, 10.0, round(fine)).unwrap();
    assert_near(c.volume(), 250.0 * PI, 0.5);
    assert!(c.volume() < 250.0 * PI);
    let b = sphere(5.0, ring(fine)).unwrap();
    assert_near(b.volume(), 500.0 / 3.0 * PI, 0.5);
    assert_eq!(b.euler(), 2);
    let t = torus(10.0, 2.0, ring(fine)).unwrap();
    assert_near(t.volume(), 80.0 * PI * PI, 1.0);
    assert_eq!(t.euler(), 0);
}

#[test]
fn boxes_cones_and_ellipsoids_have_the_size_and_place_they_are_given() {
    let size = v3(2.0, 3.0, 4.0);
    let corner = block(size, BoxPosition::Corner(v3(1.0, 1.0, 1.0))).unwrap();
    assert_eq!((corner.bounds().low.x, corner.bounds().high.z), (1.0, 5.0));
    assert_near(corner.volume(), 24.0, 1e-12);
    let middle = block(size, BoxPosition::Center(v3(1.0, 1.0, 1.0))).unwrap();
    assert_eq!(
        (middle.bounds().center().y, middle.bounds().low.z),
        (1.0, -1.0)
    );
    let fine = tolerance(0.001, 2.0);
    let tip = cone(3.0, 0.0, 4.0, round(fine)).unwrap();
    assert_near(tip.volume(), 12.0 * PI, 0.02);
    assert_eq!(tip.euler(), 2);
    assert_near(tip.bounds().high.z, 4.0, 1e-12);
    let centered = RoundOptions {
        centered: true,
        ..round(fine)
    };
    let stump = cone(3.0, 1.0, 6.0, centered).unwrap();
    assert_near(stump.volume(), 26.0 * PI, 0.05);
    assert_near(stump.bounds().low.z, -3.0, 1e-12);
    let upside_down = cone(0.0, 2.0, 3.0, round(fine)).unwrap();
    assert_near(upside_down.volume(), 4.0 * PI, 0.02);
    assert_sound(&upside_down);
    let egg = ellipsoid(v3(3.0, 2.0, 1.0), v3(10.0, 0.0, 0.0), fine).unwrap();
    assert_near(egg.volume(), 8.0 * PI, 0.05);
    assert_near(egg.bounds().center().x, 10.0, 1e-9);
    let along_x = RoundOptions {
        at: v3(1.0, 2.0, 3.0),
        axis: Direction::X,
        ..round(fine)
    };
    let rod = cylinder(1.0, 5.0, along_x).unwrap();
    assert_near(rod.bounds().low.x, 1.0, 1e-12);
    assert_near(rod.bounds().high.x, 6.0, 1e-12);
    assert_near(rod.bounds().center().z, 3.0, 1e-9);
    assert_near(rod.volume(), 5.0 * PI, 0.01);
}

#[test]
fn primitives_without_size_are_refused() {
    let plain = RoundOptions::default();
    let rings = RingOptions::default();
    let at_origin = BoxPosition::Corner(ORIGIN);
    assert_refused(
        block(v3(0.0, 1.0, 1.0), at_origin),
        ShapeErrorKind::Degenerate,
    );
    assert_refused(
        block(v3(1.0, f64::NAN, 1.0), at_origin),
        ShapeErrorKind::Degenerate,
    );
    let far = BoxPosition::Corner(v3(1e7, 0.0, 0.0));
    assert_refused(block(v3(1.0, 1.0, 1.0), far), ShapeErrorKind::OutOfReach);
    assert_refused(cylinder(1.0, -2.0, plain), ShapeErrorKind::Degenerate);
    assert_refused(cone(0.0, 0.0, 2.0, plain), ShapeErrorKind::Degenerate);
    assert_refused(sphere(-1.0, rings), ShapeErrorKind::Degenerate);
    assert_refused(torus(1.0, 2.0, rings), ShapeErrorKind::CrossesAxis);
    let flat = ellipsoid(v3(1.0, 0.0, 1.0), ORIGIN, Tolerance::STANDARD);
    assert_refused(flat, ShapeErrorKind::Degenerate);
}

#[test]
fn tolerances_that_ask_for_too_many_facets_are_refused() {
    assert_refused(Tolerance::new(1e-300, 5.0), ShapeErrorKind::BadTolerance);
    assert_refused(Tolerance::new(0.01, f64::NAN), ShapeErrorKind::BadTolerance);
    // a wheel of 100 m needs more points than one profile may have
    let finest = tolerance(0.00002, 90.0);
    assert_refused(
        cylinder(50_000.0, 1.0, round(finest)),
        ShapeErrorKind::TooFine,
    );
    // each circle is fine alone, and the ball of both is not
    let half = tolerance(0.001, 0.1);
    assert_refused(sphere(50.0, ring(half)), ShapeErrorKind::TooFine);
    let wheel = cylinder(20_000.0, 10.0, RoundOptions::default()).unwrap();
    assert!(wheel.triangle_count() > 10_000);
}
