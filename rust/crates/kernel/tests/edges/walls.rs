//! Rounds at walls that lean, narrow to a tip or end beside a corner

use std::f64::consts::PI;

use bloodcad_kernel::trig::{cos, hypot, sin, tan};
use bloodcad_kernel::{
    Affine, ChamferSize, EdgeError, EdgeRound, FilletRoom, Loop, ORIGIN, Solid, Tolerance, V2, V3,
    v2, v3,
};

use super::support::{
    GAP, STANDARD, around, assert_near, assert_no_room, cornered, fineness, flat, foot_post,
    raised, rod_of, round, round_to, rounds_at, slanted, sound, stood,
};

/// A prism over a triangle with a side of 20 mm and two of 40 mm
pub(crate) fn sharp_prism() -> Solid {
    let corners = [v2(-10.0, 0.0), v2(10.0, 0.0), v2(0.0, 1500.0_f64.sqrt())];
    raised(Loop::polygon(&corners).unwrap(), 30.0)
}

/// How much two rounds made at once differ from what is left when each is made on its own
fn pair_miss(part: &Solid, [one, other]: [V3; 2], radius: f64) -> f64 {
    let both = round(part, &[one, other], radius).unwrap();
    let right = round(part, &[one], radius)
        .unwrap()
        .intersect(&round(part, &[other], radius).unwrap())
        .unwrap();
    (both.volume() - right.volume()).abs()
}

#[test]
fn two_rounds_on_a_block_that_meet_at_a_sharp_edge_are_what_each_leaves_of_the_other() {
    let block = stood(20.0, 14.0, 12.0);
    let edges = [v3(10.0, 0.0, 12.0), v3(0.0, 7.0, 12.0)];
    for r in [1.0, 4.0, 6.0] {
        assert!(pair_miss(&block, edges, r) < 1e-4, "{r}");
    }
    // every slice of the round takes a strip off two sides: 4 mm wide at the top and nothing 4 mm
    // below it
    let both = round_to(&block, &edges, 4.0, fineness(0.0005, 4.0)).unwrap();
    // the area under a quarter circle in a square of 1 mm, of the square of the gap
    let square = 5.0 / 3.0 - PI / 2.0;
    let gone = 34.0 * 16.0 * GAP - 64.0 * square;
    assert_near(block.volume() - both.volume(), gone, 0.12);
}

#[test]
fn two_rounds_in_a_narrow_corner_are_what_each_leaves_of_the_other() {
    let y = 0.5 * 1500.0_f64.sqrt();
    let edges = [v3(-5.0, y, 30.0), v3(5.0, y, 30.0)];
    for r in [2.0, 5.0, 8.0, 9.3] {
        assert!(pair_miss(&sharp_prism(), edges, r) < 1e-4, "{r}");
    }
    // at 9.68 mm both would meet on the short side, so nothing of the flat top is left
    assert_no_room(round(&sharp_prism(), &edges, 10.5));
}

#[test]
fn a_round_fits_where_its_face_is_wide_enough_at_one_end() {
    // the top narrows to a tip, so half way along the edge it is only 11 mm wide
    let edge = v3(-5.0, 0.5 * 1500.0_f64.sqrt(), 30.0);
    let made = sound(round(&sharp_prism(), &[edge], 14.0));
    // a sum over 200000 slices of the round
    assert_near(made.volume(), 10208.17, 8.0);
}

/// A post on a slab whose foot stands out by some mm at low x, low y, high x and high y, without
/// and with rounds there
fn leaning_post([a, b, c, d]: [f64; 4], t: Tolerance) -> (Solid, Solid) {
    let square = |x: f64, y: f64, z: f64, u: f64| [v2(x, y), v2(z, y), v2(z, u), v2(x, u)];
    let (x, y, z, u) = (9.0 - a, 9.0 - b, 21.0 + c, 21.0 + d);
    let post = slanted(
        &square(x, y, z, u),
        &square(9.0, 9.0, 21.0, 21.0),
        [8.0, 20.0],
    );
    let s = stood(30.0, 30.0, 8.0).union(&post).unwrap();
    let foot = [
        v3(15.0, y, 8.0),
        v3(15.0, u, 8.0),
        v3(x, 15.0, 8.0),
        v3(z, 15.0, 8.0),
    ];
    let made = sound(round_to(&s, &foot, 2.0, t));
    (s, made)
}

#[test]
fn two_rounds_go_on_around_a_corner_until_they_cross() {
    let s = foot_post();
    let rounds = [
        (v3(9.0, 15.0, 8.0), 1.0),
        (v3(21.0, 15.0, 8.0), 3.0),
        (v3(15.0, 9.0, 8.0), 2.0),
        (v3(15.0, 21.0, 8.0), 3.0),
    ];
    let foot = sound(s.fillet_each(&rounds_at(&s, &rounds), fineness(0.0005, 2.0)));
    // a sum of the lower of both rounds over 1500 x 1500 places at each corner gives 4.643 for all
    // four
    let sides = 12.0 * (1.0 + 9.0 + 4.0 + 9.0) * GAP;
    assert_near(foot.volume(), s.volume() + sides + 4.643, 0.05);
}

#[test]
fn rounds_at_faces_that_lean_differently_go_around_their_corner() {
    let fine = fineness(0.0005, 2.0);
    // on an upright post, a quarter circle beside each side and the lower of both rounds at each
    // corner
    let (_, upright) = leaning_post([0.0; 4], fine);
    assert_near(upright.volume() - foot_post().volume(), 44.271, 0.05);
    // a lean of a few micrometers changes the way it is made and not the shape
    for (one, other) in [
        ([0.0; 4], [0.001, 0.0, 0.0, 0.0]),
        ([1.0; 4], [1.001, 1.0, 0.999, 1.0]),
        ([2.0, 0.0, 1.0, 3.0], [2.0, 0.001, 1.0, 3.0]),
    ] {
        let gain = |lean| {
            let (s, made) = leaning_post(lean, fine);
            made.volume() - s.volume()
        };
        assert_near(gain(one), gain(other), 0.05);
    }
}

/// A triangle whose sides are `far` from the middle, where the later ones stand `lean` more out
fn triangle(far: f64, lean: f64) -> Vec<V2> {
    (0..3)
        .map(|k| {
            let [a, b] = [k, k + 1].map(|k| f64::from(k) * 2.0 * PI / 3.0);
            let [p, q] = [k, (k + 1) % 3].map(|k| far + lean * f64::from(k));
            let sine = sin(b - a);
            v2(
                (p * sin(b) - q * sin(a)) / sine,
                (q * cos(a) - p * cos(b)) / sine,
            )
        })
        .collect()
}

#[test]
fn rounds_that_leave_nothing_of_a_face_are_refused() {
    // a triangle whose sides are 3.46 mm from its middle, upright and with sides that lean out by
    // up to 0.02 mm
    for lean in [0.0, 0.01] {
        let high = triangle(3.464, lean);
        let s = slanted(&triangle(3.464, 0.0), &high, [0.0, 20.0]);
        let rim: Vec<V3> = (0..3)
            .map(|k| (high[k] + high[(k + 1) % 3]) * 0.5)
            .map(|p| v3(p.x, p.y, 20.0))
            .collect();
        sound(round(&s, &rim, 3.0));
        for r in [4.0, 8.0] {
            assert_no_room(round(&s, &rim, r));
            assert_no_room(flat(&s, &rim, r));
        }
        let edges = s.edges_at(&rim).unwrap();
        let room = s.fillet_room(&edges, 8.0, STANDARD).unwrap();
        let FilletRoom::Limited { radius, .. } = room else {
            panic!("8 mm have room");
        };
        assert_near(radius, 3.45, 0.08);
    }
}

#[test]
fn one_unlike_corner_does_not_spoil_a_loop_of_edges() {
    // an L on a slab, with one wall beside the inward corner that leans by a hair
    for lean in [0.0, 0.0001, 1.0] {
        let wide = |x: f64| [v2(0.0, 0.0), v2(x, 0.0), v2(x, 30.0), v2(0.0, 30.0)];
        let tall = slanted(&wide(12.0 + lean), &wide(12.0), [0.0, 20.0]);
        let post = stood(30.0, 12.0, 20.0).union(&tall).unwrap();
        let s = cornered(60.0, 60.0, 8.0, v3(-15.0, -15.0, -8.0))
            .union(&post)
            .unwrap();
        let foot = [
            v3(15.0, 0.0, 0.0),
            v3(30.0, 6.0, 0.0),
            v3(21.0, 12.0, 0.0),
            v3(12.0 + lean, 21.0, 0.0),
            v3(6.0, 30.0, 0.0),
            v3(0.0, 15.0, 0.0),
        ];
        let made = sound(round_to(&s, &foot, 2.0, fineness(0.001, 3.0)));
        // 120 mm of quarter circles, with 0.767 more at each of five outer corners and as much less
        // at the inner one
        let more = 120.0 * 4.0 * GAP + 4.0 * 0.767;
        let slack = if lean < 0.5 { 0.3 } else { 3.0 };
        assert_near(made.volume() - s.volume(), more, slack);
        let cut = sound(flat(&s, &foot, 2.0));
        assert!(cut.volume() > made.volume());
        let radii = [2.0, 2.0, 2.0, 1.0, 1.0, 1.0];
        let rounds: Vec<(V3, f64)> = foot.into_iter().zip(radii).collect();
        let two = sound(s.fillet_each(&rounds_at(&s, &rounds), STANDARD));
        assert!(two.volume() < made.volume() && two.volume() > s.volume() + 30.0 * GAP);
        let rim = foot.map(|p| v3(if p.y == 21.0 { 12.0 } else { p.x }, p.y, 20.0));
        assert!(sound(round(&s, &rim, 2.0)).volume() < s.volume() - 90.0);
    }
}

/// A round post of 10 mm cut off at an x, on a slab, with a round at its flat wall and one at its
/// curved wall
fn cut_post(at: f64, [on_flat, on_arc]: [f64; 2]) -> (Solid, Result<Solid, EdgeError>) {
    let t = fineness(0.002, 3.0);
    let post = rod_of(10.0, 10.0, ORIGIN, t)
        .cut(&cornered(30.0, 30.0, 30.0, v3(at, -15.0, -5.0)))
        .unwrap();
    let s = cornered(50.0, 50.0, 5.0, v3(-25.0, -25.0, -5.0))
        .union(&post)
        .unwrap();
    let rounds = [(v3(at, 0.0, 0.0), on_flat), (v3(-10.0, 0.0, 0.0), on_arc)];
    let made = s.fillet_each(&rounds_at(&s, &rounds), t);
    (s, made)
}

/// How far a place lies in the air in front of a wall on a floor with a round in the corner between
/// them, for its distance from the wall and its height
fn air_at_foot(from_wall: f64, height: f64, radius: f64) -> f64 {
    if height >= radius {
        from_wall
    } else if from_wall >= radius {
        height
    } else {
        radius - hypot(radius - from_wall, radius - height)
    }
}

/// The most that the foot of a cut post lies off its exact surface
fn off_cut_post(made: &Solid, at: f64, [on_flat, on_arc]: [f64; 2]) -> f64 {
    let off = |p: V3| {
        let flat = air_at_foot(p.x - at, p.z, on_flat);
        let arc = air_at_foot(hypot(p.x, p.y) - 10.0, p.z, on_arc);
        flat.max(arc).abs()
    };
    made.places()
        .flat_map(|[a, b, c]| [a, b, c, (a + b + c) * (1.0 / 3.0)])
        .filter(|p| p.z > 1e-6 && p.z < 9.99)
        .map(off)
        .fold(0.0, f64::max)
}

#[test]
fn unlike_rounds_meet_at_a_curved_and_a_flat_wall() {
    // a round post cut off through its axis and beside it, with what another CAD tool adds
    for (at, radii, more) in [
        (-5.0, [2.0, 2.0], 36.182),
        (0.0, [3.0, 1.0], 46.229),
        (0.0, [1.0, 3.0], 69.885),
        (5.0, [2.0, 2.0], 53.312),
    ] {
        let (s, made) = cut_post(at, radii);
        let m = sound(made);
        assert_near(m.volume() - s.volume(), more, 0.15);
        let off = off_cut_post(&m, at, radii);
        assert!(off < 0.004, "{off} mm off at {at}");
    }
}

/// Rounds of these sizes at the feet of a post cut off anywhere, against the exact surface
///
/// Both sides of the foot have facets of 0.002 mm, and where they meet one adds to the other
fn assert_cut_posts_are_exact(radii: [f64; 2]) {
    for at in [
        -8.0, -6.5, -5.0, -3.0, -1.0, -0.1, 0.0, 0.1, 2.0, 5.0, 7.0, 9.0,
    ] {
        let made = sound(cut_post(at, radii).1);
        assert_eq!((made.euler(), made.shell_count()), (2, 1));
        let off = off_cut_post(&made, at, radii);
        assert!(off < 0.004, "{off} mm off at {at} for {radii:?}");
    }
}

#[test]
fn like_rounds_meet_at_a_post_that_is_cut_off_anywhere() {
    assert_cut_posts_are_exact([1.0, 1.0]);
    assert_cut_posts_are_exact([3.0, 3.0]);
}

#[test]
fn a_wide_round_on_the_flat_side_meets_a_narrow_one_on_the_arc() {
    assert_cut_posts_are_exact([3.0, 0.5]);
    assert_cut_posts_are_exact([2.0, 1.0]);
}

#[test]
fn a_narrow_round_on_the_flat_side_meets_a_wide_one_on_the_arc() {
    assert_cut_posts_are_exact([0.5, 3.0]);
    assert_cut_posts_are_exact([1.0, 2.0]);
}

/// A block of 200 mm whose lowest wall in x stands on a place of the ground, turned by 30 degrees
fn turned_half(at: V3) -> Solid {
    let turn = Affine::turn_z(30.0).then(Affine::shift(at));
    around(200.0, 200.0, 200.0, v3(100.0, 0.0, 0.0))
        .moved(turn)
        .unwrap()
}

/// All of a slab of 80 mm that lies over it up to 14 mm
fn over_slab() -> Solid {
    around(80.0, 80.0, 14.0, v3(0.0, 0.0, 7.0))
}

fn slab() -> Solid {
    around(80.0, 80.0, 5.0, v3(0.0, 0.0, -2.5))
}

/// The result must not go past two sides of the slab
#[track_caller]
fn assert_on_slab(made: Result<Solid, EdgeError>) -> Solid {
    let m = sound(made);
    assert_near(m.bounds().low.x, -40.0, 1e-9);
    assert_near(m.bounds().high.y, 40.0, 1e-9);
    m
}

const SIN: f64 = 0.5;

fn cosine() -> f64 {
    0.75_f64.sqrt()
}

#[test]
fn a_filling_that_would_stand_out_past_the_side_of_a_slab_is_refused() {
    // the edge of the wall ends on one side of the slab, `off` before its corner, and leans by 30
    // degrees from the other
    for (off, size, fits) in [(1.0, 2.0, false), (1.0, 0.8, true), (5.0, 2.0, true)] {
        let block = over_slab()
            .intersect(&turned_half(v3(off - 40.0, 40.0, 0.0)))
            .unwrap();
        let s = slab().union(&block).unwrap();
        let edge = [v3(off - 40.0 + 30.0 * SIN, 40.0 - 30.0 * cosine(), 0.0)];
        for made in [round(&s, &edge, size), flat(&s, &edge, size)] {
            if fits {
                assert_on_slab(made);
            } else {
                assert_no_room(made);
            }
        }
        if fits {
            continue;
        }
        // the corner of the slab is so far away from the edge. Up to 0.02 mm count as facets
        let edges = s.edges_at(&edge).unwrap();
        let room = s.fillet_room(&edges, size, STANDARD).unwrap();
        let FilletRoom::Limited { radius, .. } = room else {
            panic!("{size} mm have room");
        };
        assert_near(radius, off * cosine(), 0.03);
    }
}

/// A slab, and on it a block whose wall ends 1 mm before a corner of the slab and leans by 30
/// degrees from its side
fn slab_with_block() -> Solid {
    let block = over_slab()
        .intersect(&turned_half(v3(-39.0, 40.0, 0.0)))
        .unwrap();
    slab().union(&block).unwrap()
}

#[test]
fn a_filling_that_would_stand_out_is_refused_beside_a_miter_elsewhere_on_the_part() {
    let s = slab_with_block()
        .union(&around(8.0, 8.0, 14.0, v3(-20.0, -20.0, 7.0)))
        .unwrap();
    let edge = v3(-24.0, 40.0 - 30.0 * cosine(), 0.0);
    let feet = [(v3(-24.0, -20.0, 0.0), 1.0), (v3(-20.0, -24.0, 0.0), 1.5)];
    let with = |size: f64| [&[(edge, size)], &feet[..]].concat();
    let made = |rounds: &[(V3, f64)]| s.fillet_each(&rounds_at(&s, rounds), STANDARD);
    let places = [edge, feet[0].0, feet[1].0];
    assert_no_room(made(&with(2.0)));
    assert_no_room(flat(&s, &places, 2.0));
    let alone = made(&feet).unwrap();
    let both = assert_on_slab(made(&with(0.8)));
    assert_on_slab(flat(&s, &places, 0.8));
    // the round at the block runs from y = 40 to y = -40
    let area = 0.64 * GAP;
    let gained = both.volume() - alone.volume();
    assert_near(gained, area * 80.0 / cosine(), 0.02 * area * 93.0);
}

#[test]
fn a_filling_that_would_stand_out_is_refused_where_its_own_edge_has_a_miter() {
    // the block has a second wall, which meets the first one 10 mm further in
    let second = around(200.0, 200.0, 200.0, v3(0.0, 140.0 - 10.0 * cosine(), 0.0));
    let block = over_slab()
        .intersect(&turned_half(v3(-39.0, 40.0, 0.0)))
        .unwrap()
        .intersect(&second)
        .unwrap();
    let s = slab().union(&block).unwrap();
    let edges = [
        v3(-36.5, 40.0 - 5.0 * cosine(), 0.0),
        v3(0.0, 40.0 - 10.0 * cosine(), 0.0),
    ];
    for (radii, fits) in [
        ([2.0, 1.5], false),
        ([2.0, 2.0], false),
        ([0.8, 0.6], true),
        ([0.8, 2.0], true),
    ] {
        let rounds = [(edges[0], radii[0]), (edges[1], radii[1])];
        let made = s.fillet_each(&rounds_at(&s, &rounds), STANDARD);
        if fits {
            assert_on_slab(made);
        } else {
            assert_no_room(made);
        }
    }
    assert_no_room(flat(&s, &edges, 2.0));
    assert_on_slab(flat(&s, &edges, 0.8));
}

#[test]
fn uprights_of_very_different_sizes_and_sharp_ones_stand_on_one_foot() {
    let s = around(40.0, 40.0, 8.0, v3(0.0, 0.0, -4.0))
        .union(&around(12.0, 12.0, 20.0, v3(0.0, 0.0, 2.0)))
        .unwrap();
    let ring = [(6.0, 0.0), (-6.0, 0.0), (0.0, 6.0), (0.0, -6.0)].map(|(x, y)| v3(x, y, 0.0));
    let ring = s.edges_at(&ring).unwrap();
    let corners = [(6.0, 6.0), (-6.0, 6.0), (-6.0, -6.0), (6.0, -6.0)];
    let around = 5.0 / 6.0 - PI / 4.0;
    for uprights in [
        [0.3, 0.0, 0.0, 0.0],
        [0.5, 0.0, 4.0, 0.0],
        [0.5, 1.0, 4.0, 5.0],
    ] {
        for foot in [0.5, 2.5, 8.0] {
            let mut rounds = vec![EdgeRound {
                edges: ring.clone(),
                radius: foot,
            }];
            // around a sharp upright the lower one of two rounds counts, and around a soft one the
            // foot turns with the wall
            let (square, cube) = (foot * foot, foot * foot * foot);
            let mut want = GAP * square * 48.0 + 8.0 * around * cube;
            for (r, (x, y)) in uprights.into_iter().zip(corners).filter(|(r, _)| *r > 0.0) {
                rounds.extend(rounds_at(&s, &[(v3(x, y, 6.0), r)]));
                let turned = 0.5 * PI - 2.0;
                want += turned * (GAP * square * r + around * cube) - 12.0 * GAP * r * r;
            }
            let made = sound(s.fillet_each(&rounds, STANDARD));
            assert_eq!(made.euler(), 2);
            // facets of up to 0.01 mm on the foot and on the uprights
            let slack = 0.01 * (1.6 * foot * (48.0 + 7.0 * foot) + 12.0 * 1.6 * 10.0);
            assert_near(made.volume() - s.volume(), want, slack);
        }
    }
}

#[test]
fn a_wide_foot_around_very_sharp_uprights_keeps_to_the_tolerance() {
    for (t, most) in [(STANDARD, 0.015), (fineness(0.001, 5.0), 0.0015)] {
        let bare = around(12.0, 12.0, 50.0, v3(0.0, 0.0, 10.0));
        let uprights = [(6.0, 6.0), (-6.0, 6.0), (-6.0, -6.0), (6.0, -6.0)];
        let post = round_to(&bare, &uprights.map(|(x, y)| v3(x, y, 10.0)), 0.3, t).unwrap();
        let s = around(200.0, 200.0, 40.0, v3(0.0, 0.0, -20.0))
            .union(&post)
            .unwrap();
        let foot = [(6.0, 0.0), (0.0, 6.0), (-6.0, 0.0), (0.0, -6.0)];
        let made = sound(round_to(&s, &foot.map(|(x, y)| v3(x, y, 0.0)), 8.0, t));
        assert_eq!(made.euler(), 2);
        let (mut seen, mut worst) = (0, 0.0_f64);
        for [a, b, c] in made.places() {
            // the places in the middle of an edge lie deepest. Both ways that the round bends add
            // to it
            for p in [(a + b) * 0.5, (b + c) * 0.5, (c + a) * 0.5] {
                let (x, y) = ((p.x.abs() - 5.7).max(0.0), (p.y.abs() - 5.7).max(0.0));
                let away = v3(x, y, 0.0).len() - 0.3;
                if !(0.05..=7.95).contains(&p.z) || !(0.05..=7.95).contains(&away) {
                    continue;
                }
                let deep = 8.0 - v3(8.0 - away, 8.0 - p.z, 0.0).len();
                worst = worst.max(deep.abs());
                seen += 1;
            }
        }
        assert!(worst < most && seen > 1000, "{worst} at {seen} places");
    }
}

#[test]
fn a_size_of_the_flat_reaches_the_same_places_as_the_round() {
    // at a square foot both touch the faces 2 mm from the edge
    let s = foot_post();
    let foot = [
        v3(15.0, 9.0, 8.0),
        v3(15.0, 21.0, 8.0),
        v3(9.0, 15.0, 8.0),
        v3(21.0, 15.0, 8.0),
    ];
    let edges = s.edges_at(&foot).unwrap();
    let cut = sound(s.chamfer(&edges, ChamferSize::Even(2.0), None));
    // a prism beside each wall, and at each corner the lower of two slopes
    let more = 4.0 * 12.0 * 2.0 + 4.0 * 2.0 * 2.0 * 2.0 / 3.0;
    assert_near(cut.volume() - s.volume(), more, 1e-6);
}

#[test]
fn unlike_rounds_meet_where_the_wall_that_cuts_a_post_leans() {
    // a wall that leans meets the post at another place at every height
    let slope = |degrees: f64, z: f64| z * tan(degrees * PI / 180.0);
    for (at, degrees, [on_flat, on_arc]) in [
        (6.55, 6.0, [1.2, 1.9]),
        (4.6, 9.0, [1.6, 2.0]),
        (-3.0, -4.0, [1.0, 1.5]),
        (3.0, 15.0, [1.0, 3.0]),
    ] {
        let t = fineness(0.002, 3.0);
        let wall = |z: f64| {
            let x = at + slope(degrees, z);
            [v2(x, -15.0), v2(30.0, -15.0), v2(30.0, 15.0), v2(x, 15.0)]
        };
        let post = rod_of(10.0, 12.0, ORIGIN, t)
            .cut(&slanted(&wall(-1.0), &wall(13.0), [-1.0, 13.0]))
            .unwrap();
        let s = cornered(50.0, 50.0, 5.0, v3(-25.0, -25.0, -5.0))
            .union(&post)
            .unwrap();
        let rounds = [(v3(at, 0.0, 0.0), on_flat), (v3(-10.0, 0.0, 0.0), on_arc)];
        let made = sound(s.fillet_each(&rounds_at(&s, &rounds), t));
        // where the wall is upright over the end of its round only the other round is left
        let corner = |p: V3| {
            let wall = (p.x - at - slope(degrees, p.z)) * cos(degrees * PI / 180.0);
            wall.max(air_at_foot(hypot(p.x, p.y) - 10.0, p.z, on_arc))
                .abs()
        };
        let high = on_flat / tan(PI / 4.0 - degrees * PI / 360.0) + 0.01;
        let off = made
            .places()
            .flat_map(|[a, b, c]| [a, b, c, (a + b + c) * (1.0 / 3.0)])
            .filter(|p| p.z > high && p.z < 11.99)
            .map(corner)
            .fold(0.0, f64::max);
        assert!(off < 0.004, "{off} mm off at {at} with {degrees} degrees");
    }
}
