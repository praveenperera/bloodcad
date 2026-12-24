//! Rounds and flats of many edges, against their exact surfaces

use bloodcad_kernel::{
    BoxPosition, EdgeError, FilletRoom, LargestEdge, Solid, Tolerance, V3, block, v3,
};
use bloodcad_stress::edges::CaseError;
use bloodcad_stress::edges::family::Edges;
use bloodcad_stress::edges::lids::DomedLid;
use bloodcad_stress::edges::posts::{PostPlan, Softened};
use bloodcad_stress::edges::verdict::EdgeVerdict;
use rayon::prelude::*;

/// Judges a seed of a family, which must have nothing wrong and at most `spare` refusals
fn right(name: &str, seed: u64, spare: usize) -> EdgeVerdict {
    let family = Edges::ALL.into_iter().find(|f| f.name() == name);
    let v = family.expect("a family").judge(seed).expect("a case");
    assert_eq!(v.wrong, [""; 0], "{name} {seed}");
    assert!(v.refused <= spare, "{name} {seed}: {} refused", v.refused);
    v
}

#[test]
fn rounds_of_any_size_meet_at_the_corners_of_a_block() {
    assert_eq!(right("block", 1, 0).right, 10);
}

#[test]
fn rounds_of_any_size_meet_at_the_corners_of_a_pocket() {
    assert!(right("pocket", 3, 4).right >= 6);
}

#[test]
fn rounds_meet_where_two_bars_cross() {
    assert_eq!(right("bars-even", 4, 0).right, 10);
    assert!(right("bars", 5, 2).right >= 8);
}

#[test]
fn rounds_meet_at_the_foot_of_a_post() {
    assert_eq!(right("post-even", 7, 0).right, 10);
    assert!(right("post", 8, 3).right >= 7);
}

#[test]
fn rounds_at_a_foot_cross_where_they_are_equally_high() {
    assert_eq!(right("feet-round", 1, 0).right, 30);
    assert_eq!(right("feet-rounds", 2, 0).right, 30);
    assert_eq!(right("feet-rounds-lean", 3, 0).right, 30);
}

#[test]
fn flats_at_a_slanted_foot_cross_where_they_are_equally_high() {
    assert_eq!(right("feet-flat", 4, 0).right, 30);
    // one of them is wider than the wall that it has to go around
    assert!(right("feet-uneven", 5, 1).right >= 29);
}

#[test]
fn a_round_along_an_outline_keeps_to_its_curves() {
    for (name, seed) in [("bottom", 1), ("rim", 2), ("floor", 3), ("boss", 4)] {
        let v = right(name, seed, 0);
        assert!(v.right == 30 && v.places > 10_000, "{name}: {v:?}");
    }
}

#[test]
fn work_at_the_foot_of_a_block_stays_on_its_slab() {
    let families = [
        ("slab-round", 1),
        ("slab-flat", 2),
        ("slab-below-round", 3),
        ("slab-below-flat", 4),
        ("slab-two-round", 5),
        ("slab-two-flat", 6),
    ];
    families.par_iter().for_each(|&(name, seed)| {
        // a block that needs more than its slab has must be refused, and there are always some
        let v = right(name, seed, 17);
        assert!(v.right >= 5 && v.refused >= 2, "{name}: {v:?}");
    });
}

#[test]
fn the_feet_of_leaning_posts_are_on_their_balls() {
    (1..7).into_par_iter().for_each(|seed| {
        assert!(right("leaning", seed, 4).right >= 36);
    });
    assert_eq!(right("upright", 7, 0).right, 40);
}

/// Rounds up to nearly the radius of the uprights are right, and larger ones are refused
fn domed_lid(corner: f64) {
    let lid = DomedLid::new(corner).unwrap();
    lid.radii().into_par_iter().for_each(|radius| {
        let mut v = EdgeVerdict::default();
        v.lid(&lid, radius).unwrap();
        assert_eq!(v.wrong, [""; 0]);
        assert_eq!((v.right, v.refused), (1, 0), "{radius}");
    });
    [1.0, 1.025, 1.2].into_par_iter().for_each(|share| {
        let made = lid.case(share * corner).made();
        assert!(
            matches!(made, Err(CaseError::Edge(EdgeError::NoRoom(_)))),
            "{share} of a corner of {corner}: {made:?}"
        );
    });
}

#[test]
fn the_round_of_a_lid_under_a_dome_is_on_its_balls() {
    domed_lid(8.0);
}

#[test]
fn the_round_of_a_lid_with_wider_corners_is_on_its_balls() {
    domed_lid(12.0);
}

#[test]
fn the_round_of_a_lid_with_very_wide_corners_is_on_its_balls() {
    domed_lid(16.0);
}

#[test]
fn posts_of_any_outline_get_uprights_feet_and_tops() {
    (1..5).into_par_iter().for_each(|seed| {
        assert_eq!(right("posts", seed, 0).right, 24);
    });
}

/// Every one of these feet around every one of these uprights has to be right
fn soft_posts(plan: &PostPlan, uprights: &[f64], feet: &[f64]) {
    let pairs: Vec<(f64, f64)> = uprights
        .iter()
        .flat_map(|&upright| feet.iter().map(move |&foot| (upright, foot)))
        .collect();
    pairs.par_iter().for_each(|&(upright, foot)| {
        let top = None;
        let post = plan.softened(Softened { upright, foot, top }).unwrap();
        let mut v = EdgeVerdict::default();
        v.soft_post(&post).unwrap();
        assert_eq!(v.wrong, [""; 0]);
        assert_eq!((v.right, v.refused), (2, 0), "{upright} {foot}");
    });
}

#[test]
fn a_square_post_gets_any_foot_around_its_uprights() {
    let plan = PostPlan::new(4, 6.0, None, 0.0).unwrap();
    let uprights = [0.3, 0.6, 1.0, 1.5, 2.5, 4.0, 5.5];
    soft_posts(&plan, &uprights, &[0.4, 1.0, 2.0, 2.5, 3.5, 5.0, 8.0]);
}

#[test]
fn a_round_post_with_flats_gets_any_foot_around_its_uprights() {
    let feet = [0.4, 1.0, 2.5, 5.0, 8.0];
    let one = PostPlan::new(1, 4.0, Some(8.0), 0.0).unwrap();
    soft_posts(&one, &[0.3, 0.6, 1.0, 2.5, 5.5], &feet);
    let two = PostPlan::new(2, 6.0, Some(8.0), 0.0).unwrap();
    soft_posts(&two, &[0.3, 0.6, 1.0, 2.5, 4.0], &feet);
}

/// Asks for sizes that are mostly too large, until 60 refusals named one that works
fn sizes_named(name: &str, first: u64) {
    let verdicts: Vec<EdgeVerdict> = (first..first + 20)
        .into_par_iter()
        .map(|seed| right(name, seed, 12))
        .collect();
    let named: usize = verdicts.iter().map(|v| v.named).sum();
    assert!(named >= 60, "{name}: only {named} refusals name a size");
}

#[test]
fn the_size_that_a_refusal_names_works() {
    sizes_named("refuse-block", 1);
    sizes_named("refuse-pocket", 2);
}

#[test]
fn the_size_that_a_refusal_names_works_where_bodies_meet() {
    sizes_named("refuse-bars", 3);
    sizes_named("refuse-post", 4);
}

#[test]
fn a_foot_that_comes_to_the_edge_of_the_slab_is_refused_with_the_largest_that_fits() {
    let standard = Tolerance::STANDARD;
    let at = |size, z| block(size, BoxPosition::Center(v3(0.0, 0.0, z))).unwrap();
    let sharp = at(v3(30.0, 40.0, 8.0), -4.0)
        .union(&at(v3(12.0, 12.0, 16.0), 4.0))
        .unwrap();
    let round =
        |s: &Solid, places: &[V3], radius| s.fillet(&s.edges_at(places).unwrap(), radius, standard);
    let uprights = [(6.0, 6.0), (-6.0, 6.0), (6.0, -6.0), (-6.0, -6.0)];
    let post = round(&sharp, &uprights.map(|(x, y)| v3(x, y, 6.0)), 1.0).unwrap();
    let foot = [(6.0, 0.0), (0.0, 6.0), (-6.0, 0.0), (0.0, -6.0)].map(|(x, y)| v3(x, y, 0.0));
    let Err(EdgeError::NoRoom(room)) = round(&post, &foot, 9.1) else {
        panic!("9 mm of slab lie beside the walls at x = 6 and x = -6");
    };
    let is_there = |p: V3| (p.x.abs() - 6.0).abs() < 1e-6 && p.z.abs() < 1e-6;
    assert!(is_there(room.place), "{room}");
    let LargestEdge::Radius { radius, .. } = room.largest else {
        panic!("{room}");
    };
    assert!(radius > 8.9 && radius <= 9.0, "{room}");
    let ring = post.edges_at(&foot).unwrap();
    let FilletRoom::Limited { radius, at } = post.fillet_room(&ring, 12.0, standard).unwrap()
    else {
        panic!("12 mm have room");
    };
    assert!(
        radius > 8.9 && radius <= 9.0 && is_there(at),
        "{radius} at {at:?}"
    );
    let made = round(&post, &foot, radius).unwrap();
    assert!(made.volume() > post.volume() && made.euler() == 2);
    // the slab ends 9 mm beside the post, and the round must not go past it
    let (was, is) = (post.bounds(), made.bounds());
    assert!((is.low - was.low).len() < 1e-6 && (is.high - was.high).len() < 1e-6);
}
