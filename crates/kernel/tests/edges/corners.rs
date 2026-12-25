//! Edges that end or meet at curved and slanted faces

use std::f64::consts::PI;

use feruscad_kernel::trig::{asin, atan2, cos, sin, tan};
use feruscad_kernel::{
    Affine, ChamferSize, FilletStop, Loop, ORIGIN, Path, Plane, PlaneName, RectanglePosition,
    RingOptions, Solid, sphere, v2, v3,
};

use super::support::{
    GAP, MIDDLE, STANDARD, around, assert_near, assert_no_room, bar, cornered, disc_piece,
    disc_prism, every_edge, flat, places_on_edges, raised, refused, rod, round, sound, stood,
};

/// Volume of the prism over a piece of a disc after a ball of radius `d` rounded all edges
///
/// The ball reaches all points within `d` of the prism that is `d` smaller on all sides, which the
/// formula of Steiner counts
fn rounded_prism(r: f64, x: f64, height: f64, d: f64) -> f64 {
    let (area, around) = disc_piece(r - d, x + d);
    let h = height - 2.0 * d;
    area * h
        + (2.0 * area + around * h) * d
        + PI * (around / 2.0 + h) * d * d
        + 4.0 / 3.0 * PI * d * d * d
}

/// The mean of a function over 1000 steps from 0 to 1
fn mean(of: impl Fn(f64) -> f64) -> f64 {
    (0..1000)
        .map(|i| of((f64::from(i) + 0.5) / 1000.0))
        .sum::<f64>()
        / 1000.0
}

#[test]
fn corners_at_a_curved_wall_get_a_piece_of_a_ball() {
    for (r, x, d) in [
        (10.0, 0.0, 1.0),
        (10.0, 0.0, 3.0),
        (5.0, 3.0, 0.5),
        (5.0, -2.0, 1.0),
    ] {
        let s = disc_prism(r, x, 8.0);
        let made = sound(s.fillet(&every_edge(&s), d, STANDARD));
        assert_eq!(made.shell_count(), 1);
        // both lose the same little to their facets
        let gone = disc_piece(r, x).0 * 8.0 - rounded_prism(r, x, 8.0, d);
        assert_near(s.volume() - made.volume(), gone, 0.016 * gone);
    }
}

#[test]
fn a_ball_cut_in_eight_gets_all_edges_rounded() {
    let s = sphere(10.0, RingOptions::default())
        .unwrap()
        .intersect(&stood(20.0, 20.0, 20.0))
        .unwrap();
    let made = sound(s.fillet(&every_edge(&s), 1.0, STANDARD));
    assert_eq!(made.shell_count(), 1);
    // a corner of the ball that is 1 mm smaller lies on its surface and 1 mm off two walls
    let reach = 1.0 + 79.0_f64.sqrt();
    assert_near(made.bounds().high.x, reach, 0.02);
    assert_near(made.bounds().low.x, 0.0, 1e-9);
    let gone = s.volume() - made.volume();
    assert!(gone > 15.0 && gone < 20.0, "{gone}");
    let cut = sound(s.chamfer(&every_edge(&s), ChamferSize::Even(1.0), None));
    assert!(cut.volume() < made.volume() && cut.volume() > s.volume() - 40.0);
}

#[test]
fn a_round_under_a_dome_may_be_nearly_as_wide_as_the_corners_of_the_walls() {
    let outline = Loop::rounded_rectangle(90.0, 60.0, 12.0, RectanglePosition::default()).unwrap();
    let dome = RingOptions {
        at: v3(0.0, 0.0, -110.0),
        ..RingOptions::default()
    };
    let block = raised(outline, 50.0)
        .intersect(&sphere(150.0, dome).unwrap())
        .unwrap();
    let rim = [v3(0.0, -30.0, 21600.0_f64.sqrt() - 110.0)];
    // what another CAD tool takes off the exact shapes. The facets of the round lie up to 0.01 mm
    // deeper on up to 3500 mm²
    for (radius, taken) in [(6.0, 1217.989), (10.0, 3469.559)] {
        let made = sound(round(&block, &rim, radius));
        assert_eq!(made.shell_count(), 1);
        let more = block.volume() - made.volume() - taken;
        assert!(more > 0.0 && more < 0.01 * 3500.0, "{radius}: {more}");
    }
    // no ball of more than 12 mm fits into the corners
    assert_no_room(round(&block, &rim, 13.0));
    assert_no_room(round(&block, &rim, 16.0));
}

#[test]
fn a_pocket_with_a_curved_wall_is_rounded_in_its_corners() {
    let plate = around(40.0, 40.0, 8.0, v3(0.0, 0.0, 1.0));
    for (r, x, d) in [(10.0, 0.0, 1.0), (5.0, 3.0, 0.5)] {
        let s = plate.cut(&disc_prism(r, x, 20.0)).unwrap();
        let edges = places_on_edges(&s, |p| {
            p.z < 4.9 && p.z > -2.9 && p.x.abs() < 19.0 && p.y.abs() < 19.0
        });
        let made = sound(round(&s, &edges, d));
        assert_eq!(made.shell_count(), 1);
        // as deep as half of a prism with all edges rounded, and straight from there on
        let (area, around) = disc_piece(r - d, x + d);
        let left =
            0.5 * rounded_prism(r, x, 2.0 * d, d) + (5.0 - d) * (area + around * d + PI * d * d);
        let gained = disc_piece(r, x).0 * 5.0 - left;
        assert_near(made.volume() - s.volume(), gained, 0.02 * gained);
    }
}

#[test]
fn the_rim_of_a_drop_is_rounded_up_to_its_narrow_tip() {
    let (r, far) = (3.0, 16.0);
    let half = asin(r / far);
    let foot = v2(r * sin(half), r * cos(half));
    let mut line = Path::start(v2(far, 0.0)).unwrap();
    line.line_to(foot).unwrap();
    line.tangent_arc_to(v2(foot.x, -foot.y)).unwrap();
    let s = raised(line.close().unwrap(), 6.0);
    let rim = places_on_edges(&s, |p| p.z == 6.0);
    // moved in by some distance on all sides, the drop keeps its shape
    let whole = r * r * (1.0 / tan(half) + PI / 2.0 + half);
    let left = |by: f64| whole * (1.0 - (1.0 - by / r) * (1.0 - by / r));
    let soft_gone = mean(|x| left(1.0 - (1.0 - x * x).sqrt()));
    let flat_gone = mean(left);
    let soft = sound(round(&s, &rim, 1.0));
    assert_near(s.volume() - soft.volume(), soft_gone, 0.02 * soft_gone);
    let cornered = sound(flat(&s, &rim, 1.0));
    assert_near(s.volume() - cornered.volume(), flat_gone, 0.005 * flat_gone);
}

#[test]
fn the_foot_of_half_a_boss_is_rounded_around_both_corners() {
    let half = disc_prism(10.0, 0.0, 12.0);
    let s = cornered(50.0, 50.0, 5.0, v3(-25.0, -25.0, -5.0))
        .union(&half)
        .unwrap();
    let foot = places_on_edges(&s, |p| p.z == 0.0 && p.x.abs() < 20.0 && p.y.abs() < 20.0);
    let made = sound(round(&s, &foot, 2.0));
    assert_eq!(made.shell_count(), 1);
    // at each height the outline has moved out by this much, with sharp corners
    let start = disc_piece(10.0, 0.0).0;
    let gained = 2.0
        * mean(|share| {
            let z = 2.0 * share;
            let by = 2.0 - (4.0 - (2.0 - z) * (2.0 - z)).sqrt();
            disc_piece(10.0 + by, -by).0 - start
        });
    assert_near(made.volume() - s.volume(), gained, 0.02 * gained);
}

#[test]
fn an_edge_that_ends_at_a_slanted_face_is_worked_on_up_to_there() {
    let turn = Affine::turn_z(atan2(6.0, 10.0).to_degrees());
    let half = cornered(30.0, 30.0, 30.0, v3(0.0, -30.0, -1.0))
        .moved(turn)
        .unwrap();
    let s = stood(10.0, 6.0, 5.0).intersect(&half).unwrap();
    let along = [v3(5.0, 3.0, 5.0)];
    let long = 136.0_f64.sqrt();
    // each slice is as much shorter as the slanted ends are at its distance from the edge
    let ends = 10.0 / 6.0 + 6.0 / 10.0;
    let cut = sound(flat(&s, &along, 1.0));
    assert_near(s.volume() - cut.volume(), 0.5 * long - ends / 6.0, 1e-6);
    let made = sound(round(&s, &along, 1.0));
    assert_near(s.volume() - made.volume(), GAP * long, 0.1);
}

#[test]
fn sizes_that_do_not_fit_into_a_curved_corner_are_refused() {
    let s = disc_prism(5.0, 3.0, 8.0);
    assert_no_room(s.fillet(&every_edge(&s), 1.5, STANDARD));
    assert_no_room(s.chamfer(&every_edge(&s), ChamferSize::Even(2.0), None));
}

#[test]
fn a_radius_that_changes_goes_on_around_a_corner() {
    let s = disc_prism(10.0, 0.0, 8.0);
    // the upper rim from (0, -10, 8) to (0, 10, 8), and the upright edge from there down
    let places = places_on_edges(&s, |p| {
        p.x > 0.0 && p.z == 8.0 || p.x == 0.0 && p.y > 9.0 && p.z > 0.0 && p.z < 8.0
    });
    let edges = s.edges_at(&places).unwrap();
    let rim = 10.0 * PI;
    for (from, to) in [(0.5, 1.0), (1.0, 0.5)] {
        let stops = [(0.0, from), (1.0, to)].map(|(share, radius)| FilletStop { share, radius });
        let made = sound(s.fillet_varying(&edges, &stops, STANDARD));
        let lost = (rim + 8.0)
            * mean(|share| {
                let r = from + (to - from) * share;
                if share * (rim + 8.0) < rim {
                    // a square without a quarter of a disc, whose middle lies a little inside
                    GAP * r * r * (1.0 - 0.0223 * r)
                } else {
                    // one corner of half a disc that a ball rounded
                    let (area, around) = disc_piece(10.0 - r, r);
                    0.5 * (disc_piece(10.0, 0.0).0 - area - around * r - PI * r * r)
                }
            });
        assert_near(s.volume() - made.volume(), lost, 0.03 * lost);
    }
}

#[test]
fn a_rod_beside_a_cut_one_keeps_its_rounded_end() {
    let half = disc_prism(10.0, 0.0, 8.0);
    let s = half.union(&rod(3.0, 8.0, v3(40.0, 0.0, 0.0))).unwrap();
    let topped = |s: &Solid| sound(round(s, &places_on_edges(s, |p| p.z == 8.0), 3.0));
    let (made, alone) = (topped(&s), topped(&half));
    assert_eq!(made.shell_count(), 2);
    // the rod ends in half a ball
    let ball = PI * 9.0 * 5.0 + 18.0 * PI;
    assert_near(made.volume() - alone.volume(), ball, 0.005 * ball);
}

#[test]
fn a_foot_around_sharper_uprights_is_round_to_the_tolerance_everywhere() {
    let part = around(30.0, 30.0, 8.0, v3(0.0, 0.0, -4.0))
        .union(&around(12.0, 12.0, 20.0, v3(0.0, 0.0, 2.0)))
        .unwrap();
    let uprights = [(6.0, 6.0), (-6.0, 6.0), (6.0, -6.0), (-6.0, -6.0)];
    let soft = round(&part, &uprights.map(|(x, y)| v3(x, y, 6.0)), 1.0).unwrap();
    let foot = [(6.0, 0.0), (-6.0, 0.0), (0.0, 6.0), (0.0, -6.0)];
    let made = sound(round(&soft, &foot.map(|(x, y)| v3(x, y, 0.0)), 2.5));
    assert_eq!(made.euler(), 2);
    let mut seen = 0;
    for [a, b, c] in made.places() {
        let p = (a + b + c) * (1.0 / 3.0);
        // how far the place is from the wall, which turns by 1 mm around the uprights
        let (x, y) = ((p.x.abs() - 5.0).max(0.0), (p.y.abs() - 5.0).max(0.0));
        let away = v3(x, y, 0.0).len() - 1.0;
        if p.z < 1e-6 || p.z > 2.5 || !(1e-3..=2.5).contains(&away) {
            continue;
        }
        let deep = 2.5 - v3(2.5 - away, 2.5 - p.z, 0.0).len();
        assert!(deep.abs() < 0.01, "{deep} at {p:?}");
        seen += 1;
    }
    assert!(seen > 200);
}

#[test]
fn a_flat_along_a_curved_face_leaves_no_crumbs() {
    let half = rod(10.0, 20.0, ORIGIN)
        .cut(&cornered(40.0, 40.0, 40.0, v3(-20.0, -40.0, -10.0)))
        .unwrap();
    let slope = Affine::shift(v3(-30.0, -30.0, 0.0))
        .then(Affine::turn_y(30.0))
        .then(Affine::shift(v3(0.0, 0.0, 12.0)));
    let s = half
        .cut(&stood(60.0, 60.0, 30.0).moved(slope).unwrap())
        .unwrap();
    let made = sound(s.chamfer(&every_edge(&s), ChamferSize::Even(1.0), None));
    assert_eq!(made.shell_count(), 1);
    assert!(made.volume() < s.volume() - 50.0 && made.volume() > 0.8 * s.volume());
}

/// A post in the middle of a slab
fn post_on_slab() -> Solid {
    stood(20.0, 20.0, 6.0)
        .union(&cornered(8.0, 8.0, 14.0, v3(6.0, 6.0, 0.0)))
        .unwrap()
}

#[test]
fn all_edges_of_a_post_on_a_slab_get_a_flat() {
    let s = post_on_slab();
    let made = sound(s.chamfer(&every_edge(&s), ChamferSize::Even(1.0), None));
    assert_eq!((made.shell_count(), made.euler()), (1, 2));
    // the slab loses 12 edges less what they share at 8 corners
    let slab = 4.0 * (20.0 + 20.0 + 6.0) * 0.5 - 8.0 * 2.0 / 3.0;
    // the post becomes an octagon with an area of 62. Moved out by d, it has 62 + a d + b d²
    let short = 2.0 - 2.0_f64.sqrt();
    let (a, b) = (32.0 - 4.0 * short, 4.0 - 2.0 * short * short);
    let post = 2.0 * 8.0 + (a / 2.0 - b / 3.0) - (a / 2.0 + b / 3.0);
    assert_near(s.volume() - made.volume(), slab + post, 1e-6);
}

#[test]
fn all_edges_of_a_post_on_a_slab_get_a_round() {
    let s = post_on_slab();
    let fine = super::support::fineness(0.001, 3.0);
    let made = sound(s.fillet(&every_edge(&s), 1.0, fine));
    assert_eq!((made.shell_count(), made.euler()), (1, 2));
    // the block that is 1 mm smaller on all sides, and what the ball reaches around it
    let (x, z) = (18.0, 4.0);
    let slab = x * x * z + 2.0 * (x * x + 2.0 * x * z) + PI * (2.0 * x + z) + 4.0 / 3.0 * PI;
    // four upright edges, and at the top four straight pieces and the difference of a cylinder and
    // half a ball. Around the foot the area between corner and ball turns around each upright round
    let top = 4.0 * 6.0 * GAP + PI / 3.0;
    let foot = 4.0 * 6.0 * GAP + 2.0 * PI * (1.0 + MIDDLE) * GAP;
    let gone = 2400.0 - slab + 4.0 * 8.0 * GAP + top - foot;
    assert_near(s.volume() - made.volume(), gone, 0.15);
}

#[test]
fn all_edges_of_a_pocket_and_a_step_get_a_flat_or_a_round() {
    let pocket = stood(30.0, 30.0, 12.0)
        .cut(&cornered(16.0, 16.0, 12.0, v3(7.0, 7.0, 4.0)))
        .unwrap();
    let step = stood(20.0, 12.0, 6.0)
        .union(&stood(8.0, 12.0, 14.0))
        .unwrap();
    for s in [pocket, step] {
        let cut = sound(s.chamfer(&every_edge(&s), ChamferSize::Even(1.0), None));
        let made = sound(s.fillet(&every_edge(&s), 1.0, STANDARD));
        assert_eq!((cut.shell_count(), made.shell_count()), (1, 1));
        // a round takes away less than the flat that touches at the same places
        assert!(cut.volume() < made.volume() - 10.0 && made.volume() < s.volume() - 10.0);
    }
}

#[test]
fn a_rim_is_rounded_up_to_the_radius_of_its_corners() {
    let s = stood(8.0, 8.0, 14.0);
    let uprights = [
        v3(0.0, 0.0, 7.0),
        v3(8.0, 0.0, 7.0),
        v3(0.0, 8.0, 7.0),
        v3(8.0, 8.0, 7.0),
    ];
    // facets take away a little more, and less so the finer they are
    let fine = super::support::fineness(0.002, 3.0);
    for (t, slack) in [(STANDARD, 0.08), (fine, 0.012)] {
        let post = super::support::round_to(&s, &uprights, 1.0, t).unwrap();
        let rim = post.edges_at(&[v3(4.0, 0.0, 14.0)]).unwrap();
        for r in [0.5, 0.9, 0.99, 1.0] {
            let made = sound(post.fillet(&rim, r, t));
            // Pappus for the corner around a rod of 1 mm
            let gone = (24.0 + 2.0 * PI * (1.0 - r * MIDDLE)) * GAP * r * r;
            assert_near(post.volume() - made.volume(), gone, slack);
        }
        assert_no_room(post.fillet(&rim, 1.01, t));
    }
    // a rod ends in half a ball
    let whole = rod(3.0, 8.0, ORIGIN);
    let rim = [v3(3.0, 0.0, 8.0)];
    let dome = sound(round(&whole, &rim, 3.0));
    assert_near(whole.volume() - dome.volume(), 9.0 * PI, 0.3);
    assert_eq!(dome.euler(), 2);
    assert_no_room(round(&whole, &rim, 3.02));
}

#[test]
fn a_boss_beside_the_middle_of_a_tube_gets_a_round() {
    let boss = bar(6.0, 60.0, feruscad_kernel::Direction::X)
        .intersect(&cornered(50.0, 50.0, 50.0, v3(0.0, -25.0, -25.0)))
        .unwrap()
        .moved(Affine::shift(v3(0.0, 10.0, 0.0)))
        .unwrap();
    let s = bar(20.0, 60.0, feruscad_kernel::Direction::Z)
        .union(&boss)
        .unwrap();
    // the volumes with facets of 0.001 mm
    for (r, want) in [(0.5, 1.9533), (2.0, 30.664), (4.0, 119.92)] {
        let made = sound(round(&s, &[v3(12.0, 16.0, 0.0)], r));
        let slack = 0.004 * 2.0 * PI * (6.0 + r) * 1.5 * r;
        assert_near(made.volume() - s.volume(), want, slack);
    }
}

#[test]
fn a_round_may_be_wider_than_half_of_a_plate() {
    // the ball reaches through the plate, but rolls on its top and its side only
    let outline = Loop::rounded_rectangle(80.0, 140.0, 14.0, RectanglePosition::default()).unwrap();
    let sheet = feruscad_kernel::Drawing::filled(&[outline])
        .unwrap()
        .on(Plane::named(PlaneName::Xy, 0.0).unwrap());
    let plate = sheet.extrude(3.0, STANDARD).unwrap();
    let made = sound(round(&plate, &[v3(40.0, 0.0, 3.0)], 2.0));
    // Pappus around the corners, and four straight sides
    let around = 2.0 * (52.0 + 112.0) + 2.0 * PI * (14.0 - 2.0 * MIDDLE);
    let gone = 4.0 * GAP * around;
    assert_near(plate.volume() - made.volume(), gone, 0.01 * 3.2 * around);
}

#[test]
fn a_round_between_two_walls_of_a_thin_tube_takes_the_right_volume() {
    // the ball is as wide as half of the wall, and touches the far side of it as well
    let tube = rod(3.0, 10.0, ORIGIN).cut(&rod(2.6, 10.0, ORIGIN)).unwrap();
    let made = sound(round(&tube, &[v3(3.0, 0.0, 10.0)], 0.2));
    let area = 0.04 * GAP;
    let gone = 2.0 * PI * (3.0 - 0.2 * MIDDLE) * area;
    assert_near(tube.volume() - made.volume(), gone, 0.02 * area * 19.0);
}

#[test]
fn an_edge_that_no_round_can_go_around_is_refused() {
    // a post that just touches a round wall: its edge fades out there
    let floor = cornered(60.0, 60.0, 4.0, v3(-4.0, -30.0, -4.0));
    let wall = cornered(4.0, 60.0, 24.0, v3(-4.0, -30.0, -4.0));
    let bare = floor.union(&wall).unwrap();
    let ground = round(&bare, &[ORIGIN], 6.0).unwrap();
    let s = ground.union(&rod(4.0, 17.0, v3(4.0, 0.0, -2.0))).unwrap();
    let at = v3(8.0, 0.0, 0.0);
    let error = refused(round(&s, &[at], 0.5));
    assert_eq!(error, feruscad_kernel::EdgeError::BadEdge);
}
