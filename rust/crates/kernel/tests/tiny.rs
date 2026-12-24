//! Coordinates so close to zero that a product of them is no float any more

use bloodcad_kernel::{BoxPosition, Mesh, ORIGIN, Solid, V3, block, v3};

/// Sizes on both sides of the least one that exact answers tell from zero, about 1.5e-92
const TINY: [f64; 9] = [
    2e-110, 5e-324, 1e-200, 1e-160, 1e-100, 1e-92, 2e-92, 1e-90, 1e-30,
];

#[track_caller]
fn assert_near(found: f64, wanted: f64, off: f64) {
    assert!((found - wanted).abs() <= off, "{found} instead of {wanted}");
}

fn cube_at(size: f64, low: V3) -> Solid {
    let middle = low + v3(size, size, size) * 0.5;
    block(v3(size, size, size), BoxPosition::Center(middle)).unwrap()
}

/// A cube from the origin to 10, with a second point `t` beside the corner in the origin along x.
/// Two triangles between them have next to no area, or none at all
fn cube_with_two_corners(t: f64) -> Solid {
    let mut points: Vec<V3> = (0..8)
        .map(|i| v3(f64::from(i & 1), f64::from(i >> 1 & 1), f64::from(i >> 2)) * 10.0)
        .collect();
    points.push(v3(t, 0.0, 0.0));
    let triangles = vec![
        // the bottom and the front share the edge along x, which the second point parts
        [0, 2, 8],
        [8, 2, 1],
        [1, 2, 3],
        [0, 8, 4],
        [8, 1, 4],
        [1, 5, 4],
        [4, 5, 6],
        [5, 7, 6],
        [0, 4, 2],
        [2, 4, 6],
        [1, 3, 5],
        [3, 7, 5],
        [2, 6, 3],
        [3, 6, 7],
    ];
    Mesh::new(points, triangles).unwrap().to_solid().unwrap()
}

#[test]
fn a_hull_of_points_with_tiny_coordinates_is_the_one_without_them() {
    for t in TINY.into_iter().chain([0.0]).flat_map(|t| [t, -t]) {
        let points = [
            v3(0.0, 1.0, t),
            ORIGIN,
            v3(0.0, 0.0, -1.0),
            v3(-1.0, 0.0, 0.0),
            v3(t, 0.0, 0.0),
            v3(0.0, t, 0.0),
        ];
        let made = Solid::hull_of_points(&points).unwrap_or_else(|e| panic!("{t:e}: {e}"));
        assert_near(made.volume(), 1.0 / 6.0, 1e-12);
        assert_eq!((made.triangle_count(), made.euler()), (4, 2), "{t:e}");
    }
}

#[test]
fn a_solid_with_two_points_in_nearly_one_place_gives_what_the_plain_one_gives() {
    let plain = cube_at(10.0, ORIGIN);
    // the corner inside of the other, on a corner, an edge and a face of it, and on flush faces
    let places = [
        v3(-5.0, -5.0, -5.0),
        ORIGIN,
        v3(-10.0, 0.0, 0.0),
        v3(-10.0, -10.0, -10.0),
        v3(-5.0, -5.0, 0.0),
        v3(-5.0, 0.0, 0.0),
        v3(0.0, -5.0, -5.0),
        v3(5.0, 5.0, 5.0),
        v3(1e-100, -5.0, -5.0),
        v3(-10.0, -5.0, -5.0),
    ];
    for t in TINY {
        let twin = cube_with_two_corners(t);
        assert_near(twin.volume(), 1000.0, 1e-9);
        let hull = Solid::hull_of([&twin]).unwrap();
        assert_near(hull.volume(), 1000.0, 1e-9);
        assert_eq!((hull.triangle_count(), hull.euler()), (12, 2), "{t:e}");
        for at in places {
            for size in [10.0, 3.0] {
                let other = cube_at(size, at);
                let ways: [fn(&Solid, &Solid) -> _; 4] = [
                    |a, b| a.union(b),
                    |a, b| a.cut(b),
                    |a, b| b.cut(a),
                    |a, b| a.intersect(b),
                ];
                for (way, make) in ways.into_iter().enumerate() {
                    let place = format!("way {way} at {at:?} with {size} and {t:e}");
                    match (make(&twin, &other), make(&plain, &other)) {
                        (Ok(a), Ok(b)) => {
                            assert_eq!(a.self_crossing().unwrap(), None, "{place}");
                            assert!((a.volume() - b.volume()).abs() < 1e-6, "{place}");
                            assert!((a.area() - b.area()).abs() < 1e-3, "{place}");
                            assert_eq!(a.shell_count(), b.shell_count(), "{place}");
                            assert_eq!(a.euler(), b.euler(), "{place}");
                        }
                        (a, b) => {
                            assert_eq!(a.err().map(|e| e.kind), b.err().map(|e| e.kind), "{place}");
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn a_face_that_hardly_leans_cuts_like_a_level_one() {
    // its coordinates are large enough to count, and a part of its direction is not
    let low = cube_at(10.0, v3(0.0, 0.0, -10.0));
    let mesh = low.to_mesh();
    let lifted = |p: &V3| v3(p.x, p.y, if p.z == 0.0 && p.x > 5.0 { 2e-92 } else { p.z });
    let points = mesh.points().iter().map(lifted).collect();
    let numbers = |t: &[bloodcad_kernel::PointId; 3]| {
        t.map(|p| u32::try_from(bloodcad_kernel::Id::row(p)).unwrap())
    };
    let triangles = mesh.triangles().iter().map(numbers).collect();
    let leaning = Mesh::new(points, triangles).unwrap().to_solid().unwrap();
    for (other, joined, cut) in [
        (cube_at(4.0, v3(3.0, 3.0, 0.0)), 1064.0, 1000.0),
        (cube_at(4.0, v3(3.0, 3.0, -2.0)), 1032.0, 968.0),
        (cube_at(10.0, ORIGIN), 2000.0, 1000.0),
    ] {
        let made = leaning.union(&other).unwrap();
        assert_near(made.volume(), joined, 1e-6);
        assert_eq!((made.shell_count(), made.self_crossing()), (1, Ok(None)));
        assert_near(leaning.cut(&other).unwrap().volume(), cut, 1e-6);
        assert_near(other.union(&leaning).unwrap().volume(), joined, 1e-6);
    }
}
