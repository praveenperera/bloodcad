//! Surfaces that cross or fold, and those that only touch

use std::f64::consts::TAU;

use super::{FacetGroup, LongWalk, SKIN, facet_groups, tree_over};
use crate::affine::Affine;
use crate::bounds::Bounds;
use crate::error::ShapeErrorKind;
use crate::facet::{DEEP, Facet, are_folded};
use crate::ids::{Id, PointId, Table, Triangle};
use crate::path::Loop;
use crate::primitive::{BoxPosition, block};
use crate::profile::Profile;
use crate::solid::Solid;
use crate::sweep::extrude;
use crate::test_support::{Beside, both_of, cube, stood};
use crate::tolerance::Tolerance;
use crate::trig::{sin_cos, sin_cos_degrees};
use crate::vector::{ORIGIN, V3, v2, v3};

#[test]
fn a_flap_folded_onto_its_neighbor_counts_and_a_thin_wedge_does_not() {
    let floor = [v3(0.0, 0.0, 0.0), v3(4.0, 0.0, 0.0), v3(0.0, 4.0, 0.0)];
    let flap = |tip: V3| [v3(4.0, 0.0, 0.0), v3(0.0, 0.0, 0.0), tip];
    assert!(are_folded(floor, flap(v3(1.0, 1.0, 0.0)), 1e-5));
    assert!(!are_folded(floor, flap(v3(1.0, 1.0, -1e-4)), 1e-5));
    // the flat neighbor on the other side of the edge
    assert!(!are_folded(floor, flap(v3(1.0, -1.0, 0.0)), 1e-5));
}

fn beside(a: &Solid, b: &Solid) -> Solid {
    both_of(a, b, Beside::AsItIs)
}

#[test]
fn faces_that_lie_on_each_other_and_face_opposite_ways_are_a_skin() {
    let base = cube(4.0, 0.0, 0.0, 0.0);
    let with = |x: f64, y: f64, z: f64| beside(&base, &cube(4.0, x, y, z)).has_skin().unwrap();
    // face on face, whole or in part
    assert!(with(4.0, 0.0, 0.0));
    assert!(with(4.0, 3.5, 1.0));
    // contact along an edge, a gap, and a face that ends where the other one starts
    assert!(!with(4.0, 4.0, 0.0));
    assert!(!with(4.001, 0.0, 0.0));
    assert!(!with(4.0, 0.0, 4.0));
    // a sheet of real thickness, and a wedge whose sides come close at its edge
    let sheet = block(v3(4.0, 4.0, 0.0001), BoxPosition::Center(ORIGIN)).unwrap();
    assert!(!sheet.has_skin().unwrap());
    let tip = Loop::polygon(&[v2(0.0, 0.0), v2(5.0, -0.001), v2(5.0, 0.001)]).unwrap();
    let wedge = extrude(&Profile::new(tip).unwrap(), 3.0, Tolerance::STANDARD).unwrap();
    assert!(!wedge.has_skin().unwrap());
}

#[test]
fn a_skin_is_found_where_each_of_its_triangles_is_narrow() {
    // a rod that fills a ring, in strips of 0.0087 mm
    let fine = Tolerance::new(10.0, 0.1).unwrap();
    let circle = |r: f64| Loop::circle(r).unwrap();
    let around = Profile::with_holes(circle(8.0), vec![circle(5.0)]).unwrap();
    let ring = extrude(&around, 0.5, fine).unwrap();
    let rod = |r: f64| extrude(&Profile::new(circle(r)).unwrap(), 0.5, fine).unwrap();
    assert!(beside(&ring, &rod(5.0)).has_skin().unwrap());
    assert!(!beside(&ring, &rod(4.999)).has_skin().unwrap());
}

#[test]
fn a_boolean_does_not_refuse_a_skin_that_one_of_its_solids_brought_along() {
    let pair = beside(&cube(4.0, 0.0, 0.0, 0.0), &cube(4.0, 4.0, 0.0, 0.0));
    // a notch far from the skin
    let less = pair
        .cut(&stood(1.0, 1.0, 1.0, v3(-2.0, -2.0, 0.0)))
        .unwrap();
    assert!((pair.volume() - less.volume() - 1.0).abs() < 1e-9);
    assert!(less.has_skin().unwrap());
}

#[test]
fn a_face_with_a_crowd_of_long_triangles_does_not_slow_the_search_down() {
    // a tall prism whose ends are fans of 25,000 needles, each around one point
    let sides = 25_000;
    let mut points = Table::new();
    for z in [0.0, 3000.0] {
        points.push(v3(0.0, 0.0, z));
    }
    for z in [0.0, 3000.0] {
        for i in 0..sides {
            let (s, c) = sin_cos_degrees(360.0 * i as f64 / sides as f64);
            points.push(v3(1000.0 * c, 1000.0 * s, z));
        }
    }
    let triangles = (0..sides)
        .flat_map(|i| {
            let (a, b) = (2 + i, 2 + (i + 1) % sides);
            let (over, beyond) = (a + sides, b + sides);
            [
                [0, b, a],
                [1, over, beyond],
                [a, b, beyond],
                [a, beyond, over],
            ]
        })
        .map(|t| t.map(PointId::new))
        .collect();
    let s = Solid::from_triangles(points, triangles, None).unwrap();
    assert_eq!(s.self_crossing().unwrap(), None);
    let facets = s.all_facets(DEEP);
    let tree = tree_over(&facets, 0.0);
    let mut long = LongWalk::default();
    let mut asked = 0;
    tree.any_meeting_unless(
        |i, j| long.skips(&facets, &tree, i, j),
        |_, _| {
            asked += 1;
            Ok(false)
        },
    )
    .unwrap();
    // a ball asks for about nine
    assert!(
        asked < 12 * s.triangle_count(),
        "{asked} pairs for {} triangles",
        s.triangle_count()
    );
}

#[test]
fn flat_faces_of_thousands_of_triangles_are_never_searched_for_crossings() {
    let around: Vec<_> = (0..2000)
        .map(|i| {
            let (s, c) = sin_cos(TAU * f64::from(i) / 2000.0);
            v2(20.0 * c, 20.0 * s)
        })
        .collect();
    let profile = Profile::new(Loop::polygon(&around).unwrap()).unwrap();
    let rod = extrude(&profile, 10.0, Tolerance::STANDARD).unwrap();
    let facets: Table<Triangle, Facet> = rod.all_facets(DEEP);
    let tree = tree_over(&facets, SKIN);
    let groups = facet_groups(&facets, &tree);
    let (mut all, mut looked) = (0, 0);
    tree.any_meeting(|_, _| {
        all += 1;
        Ok(false)
    })
    .unwrap();
    tree.any_meeting_unless(
        |i, j| groups[i].is_clear_of(&groups[j]),
        |_, _| {
            looked += 1;
            Ok(false)
        },
    )
    .unwrap();
    // the last digits of the corners decide how the caps are cut, and with that how many meet:
    // 45,000 to 77,000 out of 3 to 4.5 million
    assert!(looked < 80_000, "{looked}");
    assert!(all > 4_000_000, "{all}");
    // but two caps that lie on each other and face opposite ways do meet
    let cap = |up: f64| FacetGroup {
        room: Bounds {
            low: v3(0.0, 0.0, 1.0),
            high: v3(5.0, 5.0, 1.0),
        },
        normals: Bounds::point(v3(0.0, 0.0, up)),
    };
    assert!(cap(1.0).is_clear_of(&cap(1.0)));
    assert!(!cap(1.0).is_clear_of(&cap(-1.0)));
}

#[test]
fn boxes_with_parallel_sides_cross_when_they_share_room_and_only_touch_when_they_do_not() {
    let a = cube(2.0, 0.0, 0.0, 0.0);
    let slanted = Affine::turn_z(33.0)
        .then(Affine::turn_x(21.0))
        .then(Affine::shift(v3(50.0, 7.0, 90.0)));
    for (at, crosses) in [
        (v3(1.0, 1.0, 1.0), true),
        (v3(1.0, 1.0, 0.0), true),
        (v3(1.0, 0.0, 0.0), true),
        (v3(0.5, 0.5, 0.0), true),
        (v3(1.999, 0.0, 0.0), true),
        (v3(2.0, 0.0, 0.0), false),
        (v3(2.0, 1.0, 0.0), false),
        (v3(2.0, 2.0, 0.0), false),
        (v3(2.0, 2.0, 1.0), false),
        (v3(2.0, 2.0, 2.0), false),
        (v3(2.001, 0.0, 0.0), false),
    ] {
        let both = both_of(&a, &cube(2.0, at.x, at.y, at.z), Beside::AsItIs);
        assert_eq!(both.self_crossing().unwrap().is_some(), crosses, "{at:?}");
        // turned, no number is exact any more
        let turned = both.moved(slanted).unwrap();
        assert_eq!(
            turned.self_crossing().unwrap().is_some(),
            crosses,
            "{at:?} turned"
        );
    }
}

#[test]
fn a_cavity_may_touch_the_outside_from_within_and_not_pass_through_it() {
    let block = cube(4.0, 0.0, 0.0, 0.0);
    for (x, crosses) in [(0.0, false), (1.0, false), (2.0, true)] {
        let s = both_of(&block, &cube(2.0, x, 0.0, 0.0), Beside::InsideOut);
        assert_eq!(s.self_crossing().unwrap().is_some(), crosses, "{x}");
    }
}

#[test]
fn a_join_refuses_a_solid_that_crosses_only_at_a_corner() {
    // the crossing lies between the places from which the other proofs look
    let crossed = beside(&cube(2.0, 0.0, 0.0, 0.0), &cube(2.0, 1.9, 1.9, 1.9));
    assert!(crossed.self_crossing().unwrap().is_some());
    assert!(crossed.clone().proven_made().is_ok());
    let far = cube(2.0, 9.0, 0.0, 0.0);
    for solids in [&[&crossed][..], &[&crossed, &far]] {
        let kind = Solid::join_all(solids).unwrap_err().kind;
        assert_eq!(kind, ShapeErrorKind::Tangled);
    }
    let apart = beside(&cube(2.0, 0.0, 0.0, 0.0), &cube(2.0, 2.1, 1.9, 1.9));
    let volume = Solid::join_all(&[&apart]).unwrap().volume();
    assert!((volume - 16.0).abs() < 1e-9);
}
