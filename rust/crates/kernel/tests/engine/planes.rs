use feruscad_kernel::{Affine, Direction, ORIGIN, Plane, PlaneName, ShapeErrorKind, v2, v3};

use crate::support::{assert_close, assert_near, assert_refused, cornered, shift};

fn direction(x: f64, y: f64, z: f64) -> Direction {
    Direction::new(v3(x, y, z)).unwrap()
}

#[test]
fn planes_turn_sketch_points_into_places_and_back() {
    let p = Plane::new(v3(1.0, 2.0, 3.0), direction(1.0, 0.0, 5.0), Direction::Z).unwrap();
    // the x direction is leveled onto the plane
    assert_eq!((p.x().vector().x, p.y().vector().y), (1.0, 1.0));
    let q = Plane::facing(v3(0.0, 0.0, 7.0), direction(1.0, 2.0, 2.0)).unwrap();
    assert_close(q.to_local(q.to_world(v2(3.0, -4.0))), 3.0, -4.0, 1e-12);
    assert_near(q.x().vector().dot(q.normal().vector()), 0.0, 1e-12);
    assert_near(q.y().vector().len(), 1.0, 1e-12);
    let side = Plane::named(PlaneName::Xz, 2.0).unwrap();
    assert_eq!(side.to_world(v2(1.0, 5.0)), v3(1.0, -2.0, 5.0));
}

#[test]
fn directions_and_planes_that_cannot_exist_are_refused() {
    assert_refused(Direction::new(ORIGIN), ShapeErrorKind::Degenerate);
    assert_refused(
        Direction::new(v3(f64::NAN, 1.0, 0.0)),
        ShapeErrorKind::OutOfReach,
    );
    // lengths far outside the usual range still point somewhere
    assert_near(
        direction(1e-200, 1e-200, 0.0).vector().x,
        0.5f64.sqrt(),
        1e-12,
    );
    assert_refused(
        Plane::new(ORIGIN, Direction::Z, Direction::Z.reversed()),
        ShapeErrorKind::ParallelAxes,
    );
    assert_refused(
        Plane::facing(v3(0.0, 0.0, 1e7), Direction::X),
        ShapeErrorKind::OutOfReach,
    );
}

#[test]
fn a_plane_goes_along_with_the_face_that_it_lies_on() {
    let front = Plane::named(PlaneName::Xz, 0.0)
        .unwrap()
        .at(v3(3.0, -10.0, 7.0))
        .unwrap();
    assert_eq!(front.origin(), v3(3.0, -10.0, 7.0));
    assert_eq!(front.x().vector(), Direction::X.vector());
    assert_eq!(front.normal().vector(), Direction::Y.reversed().vector());
    assert_refused(front.at(v3(0.0, 2e6, 0.0)), ShapeErrorKind::OutOfReach);

    // counterclockwise from above, the front comes to the right
    let right = front.moved(Affine::turn_z(90.0)).unwrap();
    assert_eq!(right.origin(), v3(10.0, 3.0, 7.0));
    assert_eq!(right.x().vector(), Direction::Y.vector());
    assert_eq!(right.normal().vector(), Direction::X.vector());

    // a face that slants after a stretch, and one in a mirror
    let tilt = Affine::turn_y(30.0);
    let part = cornered(20.0, 20.0, 10.0).moved(tilt).unwrap();
    let slope = Plane::new(
        tilt.point(v3(8.0, 9.0, 10.0)),
        Direction::X,
        Direction::new(tilt.vector(v3(0.0, 0.0, 1.0))).unwrap(),
    )
    .unwrap();
    let glass = Plane::facing(v3(1.0, 2.0, 3.0), direction(1.0, 1.0, 0.0)).unwrap();
    for by in [
        Affine::scale(1.0, 1.0, 3.0, ORIGIN),
        Affine::mirror(glass),
        shift(5.0, 6.0, 7.0),
    ] {
        let on = slope.moved(by).unwrap();
        let there = part.moved(by).unwrap();
        let outside = on.origin() + on.normal().vector() * 0.001;
        let inside = on.origin() - on.normal().vector() * 0.001;
        // the face goes on along x and y of the plane, with the material behind it
        for at in [v2(0.0, 0.0), v2(1.0, 0.0), v2(0.0, 1.0)] {
            let step = on.to_world(at) - on.origin();
            assert!(!there.contains(outside + step));
            assert!(there.contains(inside + step));
        }
    }
    assert_refused(
        front.moved(Affine::scale(0.0, 1.0, 1.0, ORIGIN)),
        ShapeErrorKind::Degenerate,
    );
    assert_eq!(v3(1.0, 2.0, 3.0).distance_to(v3(3.0, 5.0, 9.0)), 7.0);
    assert_eq!(v2(1.0, 1.0).distance_to(v2(4.0, 5.0)), 5.0);
    assert_eq!(
        format!("{:?}", v3(1.0, -2.5, 0.0)),
        "V3 { x: 1.0, y: -2.5, z: 0.0 }"
    );
}
