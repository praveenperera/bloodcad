//! Copies in rows, grids and circles, and parts with their mirror image

use bloodcad_kernel::{
    Affine, Axis, BoxPosition, Budget, CopyCircle, CopyRow, Direction, FaceFinder, FaceName,
    FaceNameErrorKind, InspectErrorKind, Limit, ORIGIN, Plane, PlaneName, RoundOptions, ShapeError,
    ShapeErrorKind, Solid, Surface, V3, block, cylinder, v3,
};

#[track_caller]
fn assert_near(found: f64, wanted: f64) {
    assert!(
        (found - wanted).abs() <= 1e-9,
        "{found} instead of {wanted}"
    );
}

#[track_caller]
fn assert_fails(made: Result<Solid, ShapeError>, kind: ShapeErrorKind) {
    assert_eq!(made.unwrap_err().kind, kind);
}

fn peg() -> Solid {
    block(v3(1.0, 1.0, 2.0), BoxPosition::Corner(ORIGIN)).unwrap()
}

fn row(along: Direction, count: usize, spacing: f64) -> CopyRow {
    CopyRow {
        along,
        count,
        spacing,
    }
}

fn around_z(count: usize, degrees: f64) -> CopyCircle {
    CopyCircle {
        axis: Axis::default(),
        count,
        degrees,
    }
}

/// Every point of the copies, in an order that does not depend on how they were joined
fn points(s: &Solid) -> Vec<[f64; 3]> {
    let mut all: Vec<_> = s.points().iter().map(|p| [p.x, p.y, p.z]).collect();
    all.sort_by(|a, b| a.partial_cmp(b).unwrap());
    all
}

fn moved_points(s: &Solid, places: &[Affine]) -> Vec<[f64; 3]> {
    let copies: Vec<_> = places.iter().map(|&m| s.moved(m).unwrap()).collect();
    let mut all: Vec<_> = copies.iter().flat_map(points).collect();
    all.sort_by(|a, b| a.partial_cmp(b).unwrap());
    all
}

#[test]
fn a_row_counts_the_solid_itself() {
    let made = peg().in_row(row(Direction::X, 4, 3.0)).unwrap();
    assert_near(made.volume(), 8.0);
    assert_eq!(made.shell_count(), 4);
    assert_near(made.bounds().high.x, 10.0);
    let places = [0.0, 3.0, 6.0, 9.0].map(|x| Affine::shift(v3(x, 0.0, 0.0)));
    assert_eq!(points(&made), moved_points(&peg(), &places));

    // below zero it runs the other way
    let back = peg().in_row(row(Direction::Z, 2, -5.0)).unwrap();
    assert_eq!((back.bounds().low.z, back.bounds().high.z), (-5.0, 2.0));
    // nothing asks how far apart a single one is
    let alone = peg().in_row(row(Direction::X, 1, 0.0)).unwrap();
    assert_eq!(points(&alone), points(&peg()));
}

#[test]
fn copies_that_touch_become_one_body() {
    let grid = peg()
        .in_grid(row(Direction::X, 3, 1.0), row(Direction::Y, 2, 5.0))
        .unwrap();
    assert_near(grid.volume(), 12.0);
    assert_eq!(grid.shell_count(), 2);
    let bounds = grid.bounds();
    assert_eq!((bounds.low, bounds.high), (ORIGIN, v3(3.0, 6.0, 2.0)));
    // and those that overlap do not count twice
    let long = peg().in_row(row(Direction::X, 5, 0.25)).unwrap();
    assert_near(long.volume(), 4.0);
    assert_eq!((long.shell_count(), long.self_crossing()), (1, Ok(None)));
}

#[test]
fn a_full_circle_is_spaced_evenly() {
    let arm = peg().moved(Affine::shift(v3(5.0, -0.5, 0.0))).unwrap();
    for degrees in [360.0, -360.0] {
        let ring = arm.in_circle(around_z(6, degrees)).unwrap();
        assert_near(ring.volume(), 12.0);
        assert_eq!(ring.shell_count(), 6);
        assert_near(ring.bounds().low.x, -6.0);
    }
    // over a part of the circle the last copy stands at the end
    let part = arm.in_circle(around_z(3, 90.0)).unwrap();
    assert_eq!(part.shell_count(), 3);
    assert_near(part.bounds().low.x, -0.5);
    assert_near(part.bounds().high.y, 6.0);
    let clockwise = arm.in_circle(around_z(3, -90.0)).unwrap();
    assert_near(clockwise.bounds().low.y, -6.0);
    let alone = arm.in_circle(around_z(1, 90.0)).unwrap();
    assert_eq!(points(&alone), points(&arm));
}

#[test]
fn a_circle_can_stand_around_any_axis() {
    let axis = Axis {
        through: v3(0.0, 10.0, 1.0),
        direction: Direction::X,
    };
    let circle = CopyCircle {
        axis,
        count: 2,
        degrees: 360.0,
    };
    let pair = peg().in_circle(circle).unwrap();
    assert_near(pair.volume(), 4.0);
    let bounds = pair.bounds();
    assert_near(bounds.high.y, 20.0);
    assert_near(bounds.low.z, 0.0);
    assert_near(bounds.high.z, 2.0);
}

#[test]
fn a_mirror_image_joins_the_solid_at_the_plane() {
    let half = block(v3(2.0, 1.0, 1.0), BoxPosition::Corner(ORIGIN)).unwrap();
    let whole = half
        .with_mirror(Plane::named(PlaneName::Yz, 0.0).unwrap())
        .unwrap();
    assert_near(whole.volume(), 4.0);
    assert_eq!((whole.bounds().low.x, whole.shell_count()), (-2.0, 1));
    let above = peg()
        .with_mirror(Plane::named(PlaneName::Xy, 3.0).unwrap())
        .unwrap();
    assert_eq!((above.bounds().high.z, above.shell_count()), (6.0, 2));
}

#[test]
fn copies_share_a_name() {
    let bolt = cylinder(2.0, 6.0, RoundOptions::default())
        .unwrap()
        .named("bolt")
        .unwrap();
    let made = bolt.in_row(row(Direction::X, 3, 10.0)).unwrap();
    let several = FaceNameErrorKind::Several { count: 3 };
    let side = FaceName::feature("bolt").side(0, 1);
    let t = made.topology().unwrap();
    assert_eq!(t.named_face(&side).unwrap_err().kind, several);
    assert_eq!(made.named_surface(&side).unwrap_err().kind, several);
    // all three ends lie in one plane
    let end = made
        .named_surface(&FaceName::feature("bolt").end())
        .unwrap();
    let Surface::Flat { through: top, .. } = end else {
        panic!("{end:?}")
    };
    assert_eq!(top.z, 6.0);
    let sides = FaceFinder::new().named(side);
    assert_eq!(t.find_faces(&sides).unwrap().count(), 3);
    let one = t.find_face(&sides).unwrap_err();
    assert_eq!(one.kind, InspectErrorKind::Several);
}

#[test]
fn a_pattern_without_copies_or_room_is_refused() {
    use ShapeErrorKind::{BadAngle, BadSize, OutOfReach};
    let good = row(Direction::Y, 2, 5.0);
    for bad in [
        row(Direction::X, 0, 3.0),
        row(Direction::X, 2, 0.0),
        row(Direction::X, 2, 1e-7),
        row(Direction::X, 2, -1e-7),
        row(Direction::X, 2, f64::NAN),
        row(Direction::X, 2, f64::INFINITY),
        row(Direction::X, 2, 2e6),
    ] {
        assert_fails(peg().in_row(bad), BadSize);
        assert_fails(peg().in_grid(bad, good), BadSize);
        assert_fails(peg().in_grid(good, bad), BadSize);
    }
    assert_fails(peg().in_circle(around_z(0, 360.0)), BadSize);
    for degrees in [0.0, 400.0, -360.1, f64::NAN, f64::INFINITY] {
        assert_fails(peg().in_circle(around_z(3, degrees)), BadAngle);
    }
    let far = |through: V3| CopyCircle {
        axis: Axis {
            through,
            direction: Direction::Z,
        },
        ..around_z(3, 360.0)
    };
    for x in [1e7, f64::NAN] {
        assert_fails(peg().in_circle(far(v3(x, 0.0, 0.0))), OutOfReach);
    }
    // each step is in reach, and the last copy is not
    assert_fails(peg().in_row(row(Direction::X, 3, 9e5)), OutOfReach);
}

#[test]
fn a_pattern_that_is_too_large_is_refused_before_it_is_made() {
    let many = |count| row(Direction::X, count, 3.0);
    for count in [400_000, usize::MAX] {
        assert_fails(peg().in_row(many(count)), ShapeErrorKind::TooFine);
        assert_fails(
            peg().in_circle(around_z(count, 360.0)),
            ShapeErrorKind::TooFine,
        );
        assert_fails(
            peg().in_grid(many(count), row(Direction::Y, count, 3.0)),
            ShapeErrorKind::TooFine,
        );
    }
    let little = Budget {
        triangles: Some(100),
        ..Budget::default()
    };
    let made = little.run(|| peg().in_row(many(20)));
    assert_eq!(made.unwrap_err(), Limit::Triangles);
}
