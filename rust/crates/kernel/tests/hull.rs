//! Convex solids around points and other solids

use std::f64::consts::PI;

use bloodcad_kernel::trig::sin_cos_degrees;
use bloodcad_kernel::{
    Affine, BoxPosition, FileMesh, HullError, Id, ORIGIN, PointId, RingOptions, ShapeErrorKind,
    Solid, Table, Tolerance, V3, block, sphere, v3,
};

fn cube(size: f64, x: f64, y: f64, z: f64) -> Solid {
    block(v3(size, size, size), BoxPosition::Center(v3(x, y, z))).unwrap()
}

#[track_caller]
fn assert_near(found: f64, wanted: f64, off: f64) {
    assert!((found - wanted).abs() <= off, "{found} instead of {wanted}");
}

/// One closed surface without holes through it, which a file can hold
#[track_caller]
fn assert_whole(s: &Solid) {
    assert_eq!((s.euler(), s.self_crossing()), (2, Ok(None)));
    FileMesh::new([s]).unwrap();
}

/// Each point is in the solid, once it moves inward by a micron
#[track_caller]
fn assert_all_in(s: &Solid, points: &[V3]) {
    let middle = s.centroid();
    for &p in points {
        assert!(s.contains(p + (middle - p).unit() * 1e-3), "{p:?}");
    }
}

#[test]
fn hulls_of_points_blocks_and_balls() {
    let corner = [
        ORIGIN,
        v3(6.0, 0.0, 0.0),
        v3(0.0, 6.0, 0.0),
        v3(0.0, 0.0, 6.0),
        v3(1.0, 1.0, 1.0),
    ];
    let corner = Solid::hull_of_points(&corner).unwrap();
    assert_near(corner.volume(), 36.0, 1e-9);
    assert_eq!(corner.triangle_count(), 4);
    // points on faces and edges leave no trace
    let steps = || (0..4).map(f64::from);
    let grid: Vec<V3> = steps()
        .flat_map(|x| steps().flat_map(move |y| steps().map(move |z| v3(x, y, z))))
        .collect();
    let cubed = Solid::hull_of_points(&grid).unwrap();
    assert_near(cubed.volume(), 27.0, 1e-9);
    assert_eq!(cubed.triangle_count(), 12);
    assert_whole(&cubed);
    // two equal cubes, whose hull is a prism over a hexagon
    let pair = Solid::hull_of([&cube(2.0, 0.0, 0.0, 0.0), &cube(2.0, 5.0, 5.0, 0.0)]).unwrap();
    assert_near(pair.volume(), 2.0 * (4.0 + 20.0), 1e-9);
    let ball = sphere(5.0, RingOptions::default()).unwrap();
    let same = Solid::hull_of([&ball]).unwrap();
    assert_near(same.volume(), ball.volume(), 1e-6);
    assert_whole(&same);
    // a stadium of two balls
    let beside = ball.moved(Affine::shift(v3(12.0, 0.0, 0.0))).unwrap();
    let pill = Solid::hull_of([&ball, &beside]).unwrap();
    assert_near(pill.volume(), PI * (4.0 / 3.0 * 125.0 + 25.0 * 12.0), 8.0);
    assert_whole(&pill);
}

#[test]
fn points_without_a_volume_have_no_hull() {
    let square = [
        ORIGIN,
        v3(1.0, 0.0, 0.0),
        v3(0.0, 1.0, 0.0),
        v3(1.0, 1.0, 0.0),
    ];
    assert_eq!(Solid::hull_of_points(&square).unwrap_err(), HullError::Flat);
    assert_eq!(Solid::hull_of([]).unwrap_err(), HullError::Empty);
    let far = [ORIGIN, v3(1.0, 0.0, 0.0), v3(0.0, f64::NAN, 0.0), square[3]];
    match Solid::hull_of_points(&far) {
        Err(HullError::Shape(e)) => assert_eq!(e.kind, ShapeErrorKind::OutOfReach),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_hull_contains_its_points_where_narrow_faces_meet() {
    // two facets of the round over a hole, and the points 2 mm below them, some a hundredth of a
    // millimeter apart
    let points = [
        [15.89083491262259, 20.79132621832592, 11.95372862976115],
        [15.627054400186708, 21.163090059427486, 10.24878448069477],
        [15.77910371931421, 20.948796598671127, 11.992135131878527],
        [15.646128781422206, 21.136207234086235, 10.242195386132252],
        [15.566693533332764, 20.559190474622056, 11.953728376386318],
        [15.281870016920957, 20.916347866718322, 10.248859285164842],
        [15.446307883338982, 20.710149304295467, 11.99213507614586],
        [15.302667231131087, 20.890268984964944, 10.242224336042808],
        [15.682923630628187, 20.413442543905656, 11.890447835404752],
        [15.261790689530315, 20.94152654687313, 10.259791321547064],
        [15.665522201747144, 21.108874767013344, 12.005],
        [15.665484516588176, 21.108927879274482, 10.24],
    ];
    let points = points.map(|[x, y, z]| v3(x, y, z));
    let made = Solid::hull_of_points(&points).unwrap();
    assert_whole(&made);
    assert_all_in(&made, &points);
    // points that lie closer and closer together, down to equal ones
    for spread in [1e-3, 1e-5, 1e-7, 1e-9, 0.0] {
        let mut row = Vec::new();
        for i in 0..=5u32 {
            for k in 0..=12u32 {
                let (s, c) = sin_cos_degrees(8.0 * f64::from(i));
                let (up, out) = sin_cos_degrees(7.5 * f64::from(k));
                let miss = spread * f64::from((7 * i + 5 * k) % 11);
                let ring = 7.5 - 1.5 * out;
                row.push(v3(ring * c, ring * s, 1.5 * up));
                row.push(v3((7.5 + miss) * c, 7.5 * s, miss * out));
            }
        }
        let strip = Solid::hull_of_points(&row).unwrap();
        assert_whole(&strip);
        assert_all_in(&strip, &row);
    }
}

/// A block of 10 mm by 4 mm with a tower of 8 mm on one end
fn ell() -> Solid {
    let from_origin = |size| block(size, BoxPosition::Corner(ORIGIN)).unwrap();
    from_origin(v3(10.0, 4.0, 2.0))
        .union(&from_origin(v3(3.0, 4.0, 8.0)))
        .unwrap()
}

#[test]
fn minkowski_sums_round_and_grow_convex_and_dented_shapes() {
    let part = block(v3(10.0, 8.0, 6.0), BoxPosition::Center(ORIGIN)).unwrap();
    let fine = RingOptions {
        tolerance: Tolerance::new(0.0005, 3.0).unwrap(),
        ..RingOptions::default()
    };
    let round = part.minkowski(&sphere(1.0, fine).unwrap()).unwrap();
    // six slabs, a quarter rod along each of twelve edges and an eighth of a ball in each corner
    let wanted = 480.0 + 376.0 + PI * 24.0 + 4.0 / 3.0 * PI;
    assert_near(round.volume(), wanted, 0.4);
    assert_near(round.bounds().high.x, 6.0, 1e-3);
    assert_whole(&round);
    let grown = ell().minkowski(&cube(1.0, 0.0, 0.0, 0.0)).unwrap();
    assert_near(grown.volume(), 11.0 * 5.0 * 3.0 + 4.0 * 5.0 * 6.0, 1e-6);
    assert_eq!(grown.shell_count(), 1);
    assert_whole(&grown);
    // a tool away from the origin moves the result along
    let moved = ell().minkowski(&cube(1.0, 20.0, 0.0, 0.0)).unwrap();
    assert_near(moved.bounds().low.x, 19.5, 1e-6);
    assert_near(moved.volume(), grown.volume(), 1e-6);
    let refused = part.minkowski(&ell()).unwrap_err();
    assert_eq!(refused, HullError::NotConvex);
}

#[test]
fn only_solids_without_dents_are_convex() {
    assert!(sphere(5.0, RingOptions::default()).unwrap().is_convex());
    assert!(cube(2.0, 3.0, 4.0, 5.0).is_convex());
    assert!(!ell().is_convex());
    // two cubes that stand apart, and one with a hollow in it
    let two = cube(2.0, 0.0, 0.0, 0.0).union(&cube(2.0, 5.0, 0.0, 0.0));
    assert!(!two.unwrap().is_convex());
    let hollow = cube(6.0, 0.0, 0.0, 0.0).cut(&cube(2.0, 0.0, 0.0, 0.0));
    assert!(!hollow.unwrap().is_convex());
}

fn refusal(points: &Table<PointId, V3>, faces: &[Vec<PointId>], flatness: f64) -> ShapeErrorKind {
    Solid::polyhedron(points, faces, flatness).unwrap_err().kind
}

#[test]
fn polyhedra_from_faces_with_many_corners() {
    // a prism over an L, whose ends have a dent
    let flat = [
        (0.0, 0.0),
        (4.0, 0.0),
        (4.0, 1.0),
        (1.0, 1.0),
        (1.0, 3.0),
        (0.0, 3.0),
    ];
    let mut points: Table<PointId, V3> = [0.0, 2.0]
        .iter()
        .flat_map(|&z| flat.map(|(x, y)| v3(x, y, z)))
        .collect();
    let face = |corners: &[usize]| corners.iter().map(|&c| PointId::new(c)).collect();
    let mut faces: Vec<Vec<PointId>> = vec![face(&[5, 4, 3, 2, 1, 0]), face(&[6, 7, 8, 9, 10, 11])];
    faces.extend((0..6).map(|i| face(&[i, (i + 1) % 6, (i + 1) % 6 + 6, i + 6])));
    let ell = Solid::polyhedron(&points, &faces, 1e-4).unwrap();
    assert_near(ell.volume(), 12.0, 1e-9);
    assert_whole(&ell);
    let turned: Vec<Vec<PointId>> = faces
        .iter()
        .map(|f| f.iter().rev().copied().collect())
        .collect();
    let same = Solid::polyhedron(&points, &turned, 1e-4).unwrap();
    assert_near(same.volume(), 12.0, 1e-9);
    points[PointId::new(11)].z = 2.5;
    assert_eq!(refusal(&points, &faces, 1e-4), ShapeErrorKind::NotFlat);
    points[PointId::new(11)].z = 2.0;
    assert_eq!(refusal(&points, &faces[..7], 1e-4), ShapeErrorKind::Open);
    let stray = [
        face(&[0, 1, 2]),
        face(&[0, 1, 99]),
        face(&[0, 1, 2]),
        face(&[1, 2, 3]),
    ];
    assert_eq!(refusal(&points, &stray, 1e-4), ShapeErrorKind::StrayCorner);
    for flatness in [-1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(refusal(&points, &faces, flatness), ShapeErrorKind::BadSize);
    }
    // too few faces, one with two corners and one without an area
    assert_eq!(
        refusal(&points, &faces[..3], 1e-4),
        ShapeErrorKind::Degenerate
    );
    for bad in [face(&[0, 1]), face(&[0, 1, 0])] {
        faces[7] = bad;
        assert_eq!(refusal(&points, &faces, 1e-4), ShapeErrorKind::Degenerate);
    }
    points[PointId::new(0)].x = f64::NAN;
    assert_eq!(refusal(&points, &faces, 1e-4), ShapeErrorKind::OutOfReach);
}
