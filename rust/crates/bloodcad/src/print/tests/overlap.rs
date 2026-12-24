//! Bodies that share material, by a little and by a lot

use bloodcad_kernel::Mesh as Triangles;
use bloodcad_kernel::{Affine, ORIGIN, RoundOptions, Solid, cylinder, v3};

use super::super::overlap::{check_apart, check_apart_within};
use super::super::room::has_room;
use super::{BLOCK, Body, FaultCode, Mesh, brick, code, corners, id, said};

fn body(name: &str, s: &Solid) -> Body {
    Body::new(id(name), Mesh::of(s).unwrap(), None, None)
}

fn pair(a: &Solid, b: &Solid) -> [Body; 2] {
    [body("a", a), body("b", b)]
}

fn are_apart(a: &Solid, b: &Solid) -> bool {
    match check_apart(&pair(a, b)) {
        Ok(()) => true,
        Err(e) => {
            assert_eq!(e.code, FaultCode::Overlap, "{e}");
            false
        }
    }
}

fn shifted(s: &Solid, x: f64, y: f64, z: f64) -> Solid {
    s.moved(Affine::shift(v3(x, y, z))).unwrap()
}

#[test]
fn a_deep_overlap_is_found_next_to_a_wide_and_thin_one() {
    let wide = v3(200.0, 200.0, 3.0);
    let base = brick(wide, v3(-100.0, -100.0, 0.0));
    for sunk in [0.0, 0.0001] {
        let lid = brick(wide, v3(-100.0, -100.0, 3.0 - sunk));
        // alone it is as thin as the rounding, and a small peg below makes it a real overlap
        assert!(are_apart(&base, &lid));
        let peg = brick(v3(4.0, 4.0, 3.0), v3(0.0, 0.0, 1.0));
        assert!(!are_apart(&base, &lid.union(&peg).unwrap()));
    }
    assert!(!are_apart(&base, &brick(wide, v3(-100.0, -100.0, 2.998))));
}

#[test]
fn a_tilted_peg_that_slipped_in_its_hole_is_found_where_it_is_thick_enough() {
    let plate = brick(v3(20.0, 20.0, 3.0), v3(-10.0, -10.0, 0.0));
    // the length, width, tilt and turn of a peg, and which way it goes. What it shares with the
    // plate is thick enough far from the middles of its triangles only
    let pegs = [
        (
            [4.956_918_9, 1.432_171_2, 1.712_666_67, 120.270_511_28],
            v3(0.002_365_9, 0.000_163_6, -0.001_460_3),
        ),
        (
            [1.563_961_7, 3.995_933_6, 0.871_851_91, 63.985_657_96],
            v3(0.001_013_4, 0.000_658_9, -0.001_325_6),
        ),
    ];
    for ([length, width, tilt, turn], way) in pegs {
        let place = Affine::turn_x(tilt)
            .then(Affine::turn_z(turn))
            .then(Affine::shift(v3(0.5, 0.5, 3.0)));
        let peg = brick(v3(length, width, 1.5), ORIGIN).moved(place).unwrap();
        let hole = plate.cut(&peg).unwrap();
        for (share, is_fine) in [(0.0, true), (0.3, true), (1.0, false), (2.0, false)] {
            let by = way * share;
            let slipped = shifted(&peg, by.x, by.y, by.z);
            assert_eq!(are_apart(&hole, &slipped), is_fine, "tilt {tilt}, {share}");
        }
    }
}

#[test]
fn a_tiny_body_inside_of_another_one_counts_from_the_ball_that_fits_into_it() {
    let base = brick(v3(20.0, 20.0, 3.0), v3(-10.0, -10.0, 0.0));
    let points = vec![
        v3(0.007_112_505_6, 0.000_468_921_9, 0.024_522_737_0),
        v3(0.005_301_877_1, 0.001_684_458_1, 0.001_728_770_4),
        v3(0.012_549_318_1, 0.005_670_888_6, 0.031_494_659_8),
        v3(0.014_147_927_0, 0.007_418_455_3, 0.000_855_689_4),
    ];
    let corners = vec![[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]];
    let tip = Triangles::new(points, corners).unwrap().to_solid().unwrap();
    // by the formula for the ball inside of a tetrahedron
    let wide = 6.0 * tip.volume() / tip.area();
    assert!((wide - 0.00102).abs() < 1e-6);
    let limit = 0.0009 / wide;
    for (size, is_fine) in [(1.0, false), (limit * 1.02, false), (limit * 0.98, true)] {
        let place = Affine::scale(size, size, size, ORIGIN).then(Affine::shift(v3(0.0, 0.0, 1.0)));
        let small = tip.moved(place).unwrap();
        assert_eq!(has_room(&small, 0.00045), !is_fine, "size {size}");
        assert_eq!(are_apart(&base, &small), is_fine, "size {size}");
    }
}

#[test]
fn an_edge_that_pokes_into_a_face_is_found_where_it_is_thick_enough() {
    let plate = brick(v3(20.0, 20.0, 3.0), v3(-10.0, -10.0, 0.0));
    for turn in [0.0, 25.0] {
        for (deep, is_fine) in [
            (0.0008, true),
            (0.0014, false),
            (0.0018, false),
            (0.01, false),
        ] {
            // a square bar on its edge
            let place = Affine::turn_x(45.0).then(Affine::turn_z(turn));
            let bar = brick(v3(6.0, 2.0, 2.0), ORIGIN).moved(place).unwrap();
            let sunk = shifted(&bar, 0.0, 0.0, 3.0 - deep - bar.bounds().low.z);
            assert_eq!(
                are_apart(&plate, &sunk),
                is_fine,
                "turn {turn}, {deep} deep"
            );
        }
    }
}

#[test]
fn a_film_between_two_bodies_is_no_overlap_however_thin() {
    let base = brick(v3(20.0, 20.0, 3.0), v3(0.0, 0.0, 0.0));
    for deep in [1e-3, 8e-4, 1e-4, 3e-5, 1e-6, 1e-8, 1e-10] {
        let lid = brick(v3(10.0, 10.0, 1.0), v3(5.0, 5.0, 3.0 - deep));
        assert_eq!(are_apart(&base, &lid), deep < 9e-4, "{deep}");
    }
}

#[test]
fn bodies_that_are_easy_to_tell_apart_cost_little_and_the_work_has_a_limit() {
    // slanted rods, whose boxes meet
    let place = Affine::turn_x(35.0).then(Affine::turn_z(30.0));
    let rod = brick(v3(1.0, 1.0, 120.0), ORIGIN).moved(place).unwrap();
    let at = |i: u32| (f64::from(i % 16) * 3.0, f64::from(i / 16) * 3.0);
    let rods: Vec<Body> = (0..200)
        .map(|i| body(&format!("rod-{i}"), &shifted(&rod, at(i).0, at(i).1, 0.0)))
        .collect();
    assert_eq!(said(check_apart_within(&rods, 60_000)), "accepted");
    assert_eq!(code(check_apart_within(&rods, 10_000)), FaultCode::TooLarge);
    // a ring around a peg has to be compared, as no plane is between them
    let round = |radius| cylinder(radius, 5.0, RoundOptions::default()).unwrap();
    let ring = round(10.0).cut(&round(5.0)).unwrap();
    let both = pair(&ring, &round(4.0));
    assert_eq!(said(check_apart(&both)), "accepted");
    assert_eq!(code(check_apart_within(&both, 100)), FaultCode::TooLarge);
    assert!(!are_apart(&ring, &round(5.5)));
}

#[test]
fn a_body_whose_surface_crosses_itself_says_so() {
    // one corner of a block pulled through the wall across from it
    let mut points = corners(v3(0.0, 0.0, 0.0), v3(10.0, 10.0, 10.0));
    points[6] = v3(-5.0, 5.0, 5.0);
    let crossed = Mesh::new(&points, &BLOCK).unwrap();
    let bodies = [
        Body::new(id("a"), crossed, None, None),
        body("b", &brick(v3(5.0, 5.0, 5.0), v3(9.0, 4.0, 4.0))),
    ];
    let refused = check_apart(&bodies).unwrap_err();
    assert_eq!(
        (refused.code, refused.subject.as_str()),
        (FaultCode::BadMesh, "body \"a\"")
    );
}

#[test]
#[ignore = "the search for a thick spot gives up after 30,000 cells and calls the overlap thin"]
fn a_deep_overlap_is_found_beside_a_wide_and_thin_one_that_is_round() {
    let round = |radius| cylinder(radius, 100.0, RoundOptions::default()).unwrap();
    let hole = brick(v3(100.0, 100.0, 100.0), v3(-50.0, -50.0, 0.0))
        .cut(&round(40.0))
        .unwrap();
    // the plug alone is less than the rounding too wide, all around
    let plug = round(40.0005);
    assert!(are_apart(&hole, &plug));
    // teeth that go 0.5 to 2 mm deep into the block around the hole
    let found: Vec<(f64, bool)> = [2.0, 1.0, 0.5]
        .map(|size| {
            let tooth = brick(v3(size + 1.0, size, size), v3(39.0, 0.3, 50.0));
            (size, !are_apart(&hole, &plug.union(&tooth).unwrap()))
        })
        .to_vec();
    assert!(found.iter().all(|f| f.1), "{found:?}");
}
