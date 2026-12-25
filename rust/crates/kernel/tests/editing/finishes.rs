//! Rounded and chamfered edges that get another shape

use std::f64::consts::PI;

use feruscad_kernel::{
    Affine, EdgeError, EdgeFinish, EditError, Feature, FeatureKind, Loop, RemoveError,
    ShapeErrorKind, Solid, V3, trig, v2, v3,
};

use super::parts::{
    STANDARD, any, assert_same_size, beveled, both_ways, cube, edges, holed, nearest, only, pin,
    rounded, with, without,
};
use crate::files::{stored, written};
use crate::support::{assert_near, raised};

/// The first round, chamfer or cone of a part
fn first_edge(s: &Solid) -> Feature {
    let t = s.topology().unwrap();
    let is_edge = |x: &&Feature| {
        matches!(
            x.kind(),
            FeatureKind::Round { .. } | FeatureKind::Chamfer { .. } | FeatureKind::Cone { .. }
        )
    };
    t.features().iter().find(is_edge).unwrap().clone()
}

#[test]
fn a_round_or_a_chamfer_gets_another_size() {
    let block = cube([30.0, 20.0, 10.0], [0.0; 3]);
    let sides = [v3(15.0, 0.0, 10.0), v3(0.0, 0.0, 5.0), v3(0.0, 10.0, 10.0)];
    let post = with(&block, &pin(4.0, 8.0, [15.0, 10.0, 9.0]));
    let (rim, foot) = (v3(19.0, 10.0, 17.0), v3(19.0, 10.0, 10.0));
    for (sharp, places) in [
        (&block, &sides[..]),
        (&block, &sides[..1]),
        (&post, &[rim]),
        (&post, &[foot]),
    ] {
        let small = rounded(sharp, places, 1.0);
        let bevel = beveled(sharp, places, 1.0);
        let wide = rounded(sharp, places, 2.0);
        for (made, finish, want) in [
            (&small, EdgeFinish::Round(2.0), &wide),
            (&small, EdgeFinish::Sharp, sharp),
            (&small, EdgeFinish::Bevel(1.0), &bevel),
            (&bevel, EdgeFinish::Round(1.0), &small),
        ] {
            // one of several chamfers that meet in a corner has no edge of its own there
            if finish == EdgeFinish::Round(1.0) && places.len() == 3 {
                continue;
            }
            for part in both_ways(made.clone()) {
                let edge = first_edge(&part);
                let name = format!("{finish:?} {edge}");
                assert_same_size(&name, part.change_edge(&edge, finish), want);
            }
        }
    }
}

#[test]
fn chamfers_at_both_rims_of_a_tube_become_rounds() {
    let tube = without(
        &pin(20.0, 30.0, [0.0; 3]),
        &pin(12.0, 40.0, [0.0, 0.0, -5.0]),
    );
    let rims = [v3(20.0, 0.0, 30.0), v3(12.0, 0.0, 30.0)];
    let want = rounded(&tube, &rims, 3.0);
    for old in both_ways(beveled(&tube, &rims, 2.0)) {
        // the one of the bore is the head of a hole
        let mut part = old;
        for kind in [any().chamfers(), any().holes()] {
            let edge = only(&part, &kind);
            part = part.change_edge(&edge, EdgeFinish::Round(3.0)).unwrap();
        }
        assert_same_size::<EditError>("rims", Ok(part), &want);
    }
}

#[test]
fn a_round_that_a_file_shows_in_pieces_goes_as_a_whole() {
    let plate = cube([60.0, 40.0, 12.0], [-20.0, -20.0, 0.0]);
    let sharp = with(&plate, &pin(5.0, 9.0, [1.0, 2.0, 10.0]));
    let made = rounded(&sharp, &[v3(6.0, 2.0, 12.0)], 1.3);
    let edge = only(&made, &any().rounds());
    let part = written(&made, 4);
    let t = part.topology().unwrap();
    let all = t.features();
    let pieces = all.find(&any().rounds()).unwrap();
    assert!(!pieces.as_slice().is_empty());
    for piece in pieces.as_slice() {
        let bare = part.change_edge(piece, EdgeFinish::Sharp).unwrap();
        assert_near(bare.volume(), sharp.volume(), 0.1);
        for finish in [EdgeFinish::Round(0.8), EdgeFinish::Bevel(0.8)] {
            let [a, b] = [
                part.change_edge(piece, finish),
                made.change_edge(&edge, finish),
            ];
            assert_near(a.unwrap().volume(), b.unwrap().volume(), 0.2);
        }
    }
}

#[test]
fn an_edge_between_circles_with_other_corners_gets_sharp_and_round() {
    // a disk with a chamfer at the top, whose two rims have different numbers of corners, as other
    // programs write it
    let circle = |(z, radius, count): (f64, f64, u32)| {
        (0..count).map(move |i| {
            let a = 2.0 * PI * f64::from(i) / f64::from(count);
            v3(radius * trig::cos(a), radius * trig::sin(a), z)
        })
    };
    let rings = [(0.0, 11.0, 90), (6.0, 11.0, 90), (7.0, 10.0, 64)];
    let points: Vec<V3> = rings.into_iter().flat_map(circle).collect();
    let part = stored(&Solid::hull_of_points(&points).unwrap());
    let edge = only(&part, &any().chamfers());
    let sharp = part.change_edge(&edge, EdgeFinish::Sharp).unwrap();
    assert_near(sharp.volume(), PI * 121.0 * 7.0, 4.0);
    assert_near(sharp.bounds().high.z, 7.0, 1e-5);
    let soft = part.change_edge(&edge, EdgeFinish::Round(0.5)).unwrap();
    // the round takes away 0.2146 r² for each millimeter
    let gone = sharp.volume() - soft.volume();
    assert_near(gone, 0.2146 * 0.25 * 2.0 * PI * 10.9, 0.15);
    let t = soft.topology().unwrap();
    let is_round = |x: &Feature| {
        matches!(x.kind(), FeatureKind::Round { radius, inner: false, .. }
            if (radius - 0.5).abs() < 0.01)
    };
    assert!(t.features().iter().any(is_round));
}

/// A wedge with a rounded tip, which turns by 160 degrees
fn rounded_wedge(radius: f64) -> Solid {
    let deep = 30.0 * trig::tan(PI / 18.0);
    let outline = Loop::polygon(&[v2(0.0, 0.0), v2(30.0, -deep), v2(30.0, deep)]);
    let sharp = raised(outline.unwrap(), 5.0, STANDARD);
    rounded(&sharp, &[v3(0.0, 0.0, 2.5)], radius)
}

#[test]
fn a_round_that_turns_nearly_back_gets_another_radius_but_no_spike() {
    let part = rounded_wedge(1.0);
    let tip = only(&part, &any().rounds());
    let why = part.change_edge(&tip, EdgeFinish::Sharp);
    let is_spike = matches!(why, Err(EditError::Remove(RemoveError::NoEdge(_))));
    assert!(is_spike, "{why:?}");
    // who takes the faces away gets the sides up to where they meet
    let bare = part.without_faces(&tip.faces()).unwrap();
    assert_near(bare.bounds().low.x, 0.0, 1e-9);
    let small = part.change_edge(&tip, EdgeFinish::Round(0.5)).unwrap();
    assert_near(small.volume(), rounded_wedge(0.5).volume(), 1e-3);
}

#[test]
fn a_chamfer_beside_a_wider_one_does_not_change_that_one() {
    let wide = cube([10.0, 8.0, 10.0], [0.0; 3]);
    let low = cube([10.0, 8.0, 9.0], [10.0, 0.0, 0.0]);
    let first = beveled(&wide, &[v3(5.0, 0.0, 10.0)], 1.0);
    let one = with(&first, &low);
    let part = with(&first, &beveled(&low, &[v3(15.0, 0.0, 9.0)], 0.4));
    let small = nearest(&part, &any().chamfers(), v3(15.0, 0.2, 8.8));
    let sharp = part.change_edge(&small, EdgeFinish::Sharp).unwrap();
    assert_near(sharp.volume(), one.volume(), 1e-9);
    // the lower side of the wide one goes on in line, but the top that the small one is cut from ends
    // at the wall between them
    let larger = part.change_edge(&small, EdgeFinish::Bevel(0.8)).unwrap();
    let wanted = with(&first, &beveled(&low, &[v3(15.0, 0.0, 9.0)], 0.8));
    assert_near(larger.volume(), wanted.volume(), 1e-9);
    for (one, other) in [(&larger, &wanted), (&wanted, &larger)] {
        let left = one.cut(other);
        let is_same = left.as_ref().map_or(true, |rest| rest.volume() < 1e-9);
        assert!(is_same, "{left:?}");
    }
}

#[test]
fn an_edge_with_a_chamfer_on_a_part_of_it_is_shared() {
    let sharp = cube([10.0, 8.0, 10.0], [0.0; 3]);
    let beside = cube([10.0, 8.0, 10.0], [10.0, 0.0, 0.0]);
    let part = with(&sharp, &beveled(&beside, &[v3(15.0, 0.0, 10.0)], 0.4));
    let small = nearest(&part, &any().chamfers(), v3(15.0, 0.2, 9.8));
    let why = part.change_edge(&small, EdgeFinish::Bevel(0.8));
    assert!(matches!(why, Err(EditError::SharedEdge(_))), "{why:?}");
}

#[test]
fn a_post_far_from_the_origin_keeps_its_flat_end_in_a_file() {
    let sharp = pin(28.6, 28.0, [0.0; 3]);
    let away = Affine::shift(v3(1172.17, -101.6, 57.8));
    let post = rounded(&sharp, &[v3(28.6, 0.0, 28.0)], 2.0);
    let part = stored(&post.moved(away).unwrap());
    let round = only(&part, &any().rounds().with_radius(2.0));
    let end = super::parts::smooth_faces(&part, &[v3(1172.17, -101.6, 85.8)]);
    let flat = PI * 28.6 * 28.6;
    let less = part.stretched_at(&end, -5.0).unwrap();
    assert_near(less.volume() - part.volume(), -5.0 * flat, 8.0);
    let bare = part.change_edge(&round, EdgeFinish::Sharp).unwrap();
    assert_near(bare.volume(), 28.0 * flat, 60.0);
}

#[test]
fn a_change_of_an_edge_that_cannot_work_tells_why() {
    let plate = holed(
        &cube([30.0, 20.0, 10.0], [0.0; 3]),
        v3(10.0, 10.0, 10.0),
        2.0,
    );
    let part = rounded(&plate, &[v3(30.0, 0.0, 5.0)], 2.0);
    let hole = only(&part, &any().holes());
    let round = only(&part, &any().rounds());
    let other = cube([5.0; 3], [0.0; 3]);
    let foreign = EditError::Shape(ShapeErrorKind::WrongSolid.into());
    for (name, made, want) in [
        (
            "a hole has no edge",
            part.change_edge(&hole, EdgeFinish::Sharp),
            EditError::OtherKind,
        ),
        (
            "no radius",
            part.change_edge(&round, EdgeFinish::Round(0.0)),
            EditError::BadSize,
        ),
        (
            "no number",
            part.change_edge(&round, EdgeFinish::Bevel(f64::NAN)),
            EditError::BadSize,
        ),
        (
            "another part",
            other.change_edge(&round, EdgeFinish::Sharp),
            foreign,
        ),
    ] {
        assert_eq!(made.map(|s| s.volume()), Err(want), "{name}");
    }
    let wide = part.change_edge(&round, EdgeFinish::Round(25.0));
    let has_no_room = matches!(wide, Err(EditError::Edge(EdgeError::NoRoom(_))));
    assert!(has_no_room, "wider than the side: {wide:?}");
    assert_eq!(
        edges(&plate, &[v3(30.0, 0.0, 5.0)])
            .sides_on(&plate)
            .unwrap()
            .len(),
        1
    );
}
