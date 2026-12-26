//! Which face a sketch lies on when nobody chose one

use feruscad_kernel::{
    Affine, Direction, Drawing, DrillOptions, FeatureErrorKind, Loop, Path, Profile,
    RectanglePosition, RingOptions, Solid, Tolerance, V3, revolve, sphere, v2, v3,
};

use crate::files::stored;
use crate::support::{around, assert_at, assert_near, raised, rod, shifted, stood};

fn square() -> Drawing {
    let outline = Loop::rectangle(4.0, 2.0, RectanglePosition::Center(v2(0.0, 0.0))).unwrap();
    Profile::new(outline).unwrap().into()
}

/// The part as made, and as a file holds it
fn both_ways(s: Solid) -> [Solid; 2] {
    let read = stored(&s);
    [s, read]
}

fn normal_of(s: &Solid) -> V3 {
    s.sketch_plane(None).unwrap().normal().vector()
}

/// The solid of an outline that is `rise` higher than 10 mm on its way to the axis
fn dome(rise: f64) -> Solid {
    let mut side = Path::start(v2(0.0, 0.0)).unwrap();
    side.line_to(v2(10.0, 0.0)).unwrap();
    side.line_to(v2(10.0, 10.0)).unwrap();
    let high = 10.0 + rise;
    side.cubic_to(v2(20.0 / 3.0, high), v2(10.0 / 3.0, high), v2(0.0, 10.0))
        .unwrap();
    let outline = Profile::new(side.close().unwrap()).unwrap();
    revolve(&outline, 360.0, Tolerance::STANDARD).unwrap()
}

#[test]
fn a_sketch_lies_on_a_face_that_is_flat_and_never_on_a_facet() {
    // the end of a rod that leans is lower than its side, and the hub on a ball is the only flat
    // face there
    let leaning = rod(15.0, 40.0, v3(0.0, 0.0, 20.0), Direction::Z);
    let leaning = leaning.moved(Affine::turn_y(80.0)).unwrap();
    let ball = sphere(10.0, RingOptions::default())
        .unwrap()
        .cut(&around(20.0, 20.0, 20.0, v3(16.0, 0.0, 0.0)))
        .unwrap();
    for (s, way) in [
        (leaning, v3(0.984_807_753, 0.0, 0.173_648_178)),
        (ball, v3(1.0, 0.0, 0.0)),
    ] {
        for part in both_ways(s) {
            assert_at(normal_of(&part), way, 1e-5);
            let more = part.boss(&square(), 3.0, None, Tolerance::STANDARD);
            assert_near(more.unwrap().volume() - part.volume(), 24.0, 1e-3);
        }
    }
}

#[test]
fn the_floor_of_a_hole_is_no_place_for_a_sketch() {
    // near the upper rim of a leaning face it lies higher than the middle of the face
    let leans = rod(30.0, 40.0, v3(0.0, 0.0, 20.0), Direction::Z);
    let leans = leans.moved(Affine::turn_y(30.0)).unwrap();
    let up = v3(0.5, 0.0, 0.866_025_404);
    let mouth = up * 40.0 - v3(0.866_025_404 * 25.0, 0.0, -12.5);
    let bored = leans
        .drill(&DrillOptions {
            depth: Some(5.0),
            ..DrillOptions::through(mouth, Direction::new(up * -1.0).unwrap(), 1.5)
        })
        .unwrap();
    for part in both_ways(bored) {
        let on = part.sketch_plane(None).unwrap();
        assert_at(on.normal().vector(), up, 1e-4);
        assert_near(on.origin().dot(up), 40.0, 1e-4);
    }
}

#[test]
fn faces_that_are_equally_high_are_refused_and_so_is_a_part_without_a_flat_one() {
    let level = rod(15.0, 40.0, v3(20.0, 0.0, 0.0), Direction::X);
    let roof = Loop::polygon(&[v2(-10.0, 0.0), v2(10.0, 0.0), v2(0.0, 8.0)]).unwrap();
    let roof = raised(roof, 30.0, Tolerance::STANDARD);
    let roof = roof.moved(Affine::turn_x(90.0)).unwrap();
    let ball = sphere(10.0, RingOptions::default()).unwrap();
    for (s, kind) in [
        (level, FeatureErrorKind::SeveralHighest),
        (roof, FeatureErrorKind::SeveralHighest),
        (ball, FeatureErrorKind::NotFlat),
    ] {
        for part in both_ways(s) {
            assert_eq!(part.sketch_plane(None).unwrap_err().kind, kind);
            let sunk = part.pocket(&square(), 2.0, None, Tolerance::STANDARD);
            assert_eq!(sunk.unwrap_err().kind, kind);
        }
    }
}

#[test]
fn a_turned_curve_counts_only_when_it_is_flat_all_the_way() {
    let peg = Profile::new(Loop::circle(2.0).unwrap()).unwrap().into();
    let raised = dome(0.0).boss(&peg, 1.0, None, Tolerance::STANDARD);
    assert_eq!(raised.unwrap().bounds().high.z, 11.0);
    // all corners of the net of this one lie in one plane, and it is still round, so its underside
    // is the only flat face
    assert_eq!(dome(0.01).sketch_plane(None).unwrap().origin().z, 0.0);
}

#[test]
fn the_highest_face_is_found_in_any_order() {
    // as high as the second highest, but not as the highest
    let steps = [10.0, 10.00009, 10.00018].map(|z| stood(9.0, 9.0, z));
    let steps = [
        shifted(&steps[0], 0.0, 0.0, 0.0),
        shifted(&steps[1], 20.0, 0.0, 0.0),
        shifted(&steps[2], 40.0, 0.0, 0.0),
    ];
    for order in [[0, 1, 2], [2, 1, 0], [1, 2, 0]] {
        let all = Solid::join_all(&order.map(|i| &steps[i])).unwrap();
        assert_eq!(all.sketch_plane(None).unwrap().origin().z, 10.00018);
    }
    // two posts of one height share their plane
    let post = stood(5.0, 5.0, 9.0);
    let posts = post.union(&shifted(&post, 20.0, 0.0, 0.0)).unwrap();
    assert_eq!(posts.sketch_plane(None).unwrap().origin().z, 9.0);
}
