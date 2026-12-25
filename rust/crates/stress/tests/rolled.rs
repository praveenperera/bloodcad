//! Rounds in the crotch between two solids, against the balls that roll along both

use std::f64::consts::PI;

use feruscad_kernel::trig::{cos, hypot, sin};
use feruscad_kernel::{
    Affine, BoxPosition, Direction, EdgeError, FilletRoom, FilletStop, ORIGIN, RoundOptions, Solid,
    Tolerance, V3, block, cylinder, v3,
};
use feruscad_stress::edges::CaseError;
use feruscad_stress::edges::ball::Crotch;
use feruscad_stress::edges::family::Edges;
use feruscad_stress::edges::rolled::{arm_on_pipe, post_on_round};
use feruscad_stress::edges::verdict::EdgeVerdict;
use rayon::prelude::*;

const STANDARD: Tolerance = Tolerance::STANDARD;

fn judged(name: &str, seed: u64) -> EdgeVerdict {
    let family = Edges::ALL.into_iter().find(|f| f.name() == name);
    let v = family.expect("a family").judge(seed).expect("a case");
    assert_eq!(v.wrong, [""; 0], "{name} {seed}");
    v
}

fn assert_no_room(made: Result<Solid, CaseError>) {
    assert!(
        matches!(made, Err(CaseError::Edge(EdgeError::NoRoom(_)))),
        "{made:?}"
    );
}

/// The round between both, in one piece and at most so many mm off its balls
fn rounded(crotch: &Crotch, radius: f64, tolerance: Tolerance, most: f64) -> Solid {
    let made = crotch.rounded(radius, tolerance).unwrap();
    let (off, places) = crotch.off_the_ball(&made, radius);
    let name = &crotch.name;
    assert!(off < most, "{name} radius {radius}: {off} mm off");
    assert!(places > 100, "{name} radius {radius}: {places} places");
    assert!(made.to_mesh().to_solid().is_ok() && made.shell_count() == 1);
    made
}

#[test]
fn rounds_around_steep_arms_are_those_of_a_rolling_ball() {
    assert!(judged("arms-steep", 3).right >= 12);
}

#[test]
fn rounds_around_leaning_arms_are_those_of_a_rolling_ball() {
    assert!(judged("arms-leaning", 5).right >= 10);
}

#[test]
fn rounds_around_arms_that_lie_low_are_those_of_a_rolling_ball() {
    assert!(judged("arms-low", 9).right >= 5);
}

#[test]
fn feet_of_posts_on_a_round_are_those_of_a_ball() {
    let made: usize = (1..5).map(|seed| judged("stands", seed).right).sum();
    assert_eq!(made, 8);
}

#[test]
fn unlike_rounds_meet_at_posts_that_are_cut_off() {
    let made: usize = (1..3).map(|seed| judged("cut-posts", seed).right).sum();
    assert!(made >= 36, "{made}");
}

#[test]
fn a_round_between_coarse_facets_is_right_as_far_as_they_are() {
    // facets of 20 degrees stand off the pipe and the arm by up to 0.08 mm, and in the crotch they
    // move the ball by 2.6 times as much. Two rounds that end at its tip like at a corner are 0.5 to
    // 0.7 mm off there
    let crotch = arm_on_pipe(24.0, 18.0, 45.0, Tolerance::new(0.1, 20.0).unwrap()).unwrap();
    for r in [2.0, 3.0, 4.0] {
        let made = crotch.rounded(r, STANDARD).unwrap();
        let beside = crotch.beside_way(&made, r).unwrap();
        assert!(
            beside.off < 0.165 && beside.places > 1000,
            "{r}: {beside:?}"
        );
        assert!(made.to_mesh().to_solid().is_ok() && made.shell_count() == 1);
    }
}

#[test]
fn a_ball_runs_through_a_narrow_crotch_faster_than_along_its_edge() {
    let crotch = arm_on_pipe(24.0, 18.0, 45.0, STANDARD).unwrap();
    for r in [1.0, 3.0, 5.0] {
        rounded(&crotch, r, STANDARD, 0.025);
    }
    // from about 6 mm on it comes back into its own round
    for r in [7.0, 8.0] {
        assert_no_room(crotch.rounded(r, STANDARD));
    }
}

#[test]
fn an_edge_that_is_almost_flat_in_places_gets_a_right_round() {
    // an arm nearly as wide as its pipe meets it at a few degrees on both sides, but in a narrow
    // crotch at the tip
    let crotch = arm_on_pipe(30.48, 26.91, 50.0, STANDARD).unwrap();
    for r in [2.0, 3.0, 4.44] {
        rounded(&crotch, r, STANDARD, 0.02);
    }
}

#[test]
fn an_arm_that_leans_on_a_flat_wall_gets_the_round_of_a_true_ball() {
    // behind the arm the ball lies far from the edge, on the other side of the plane in which the
    // arm starts
    let turn = 50.0 * PI / 180.0;
    let axis = Direction::new(v3(sin(turn), 0.0, cos(turn))).unwrap();
    let wall = block(
        v3(200.0, 80.0, 60.0),
        BoxPosition::Center(v3(0.0, 0.0, -30.0)),
    );
    let arm = RoundOptions {
        axis,
        at: axis.vector() * -30.0,
        ..RoundOptions::default()
    };
    let arm = cylinder(8.0, 100.0, arm).unwrap();
    let crotch = Crotch::between("arm on a wall".into(), wall.unwrap(), arm).unwrap();
    for r in [1.5, 5.0, 8.0] {
        rounded(&crotch, r, STANDARD, 0.01 + 0.003 * r);
    }
    assert_no_room(crotch.rounded(12.0, STANDARD));
}

#[test]
fn a_radius_that_changes_steeply_is_no_ball_that_comes_back() {
    let stops = |scale: f64| {
        [(0.0, 1.0), (0.49, 1.0), (0.5, 5.0), (0.51, 1.0), (1.0, 1.0)].map(|(share, radius)| {
            FilletStop {
                share,
                radius: radius * scale,
            }
        })
    };
    let cube = block(v3(30.0, 30.0, 30.0), BoxPosition::Corner(ORIGIN)).unwrap();
    let edge = cube.edges_at(&[v3(0.0, 0.0, 15.0)]).unwrap();
    let made = cube.fillet_varying(&edge, &stops(1.0), STANDARD).unwrap();
    // the square of the radius over the two slopes of 0.3 mm, and 1 mm over the rest
    let gone = (1.0 - PI / 4.0) * (29.4 + 0.6 * (1.0 + 5.0 + 25.0) / 3.0);
    let is_gone = cube.volume() - made.volume();
    assert!((is_gone - gone).abs() < 0.1, "{is_gone} and not {gone}");
    // around the rim of half a disc, whose ends give the radius a place to start
    let half = cylinder(10.0, 8.0, RoundOptions::default())
        .unwrap()
        .intersect(
            &block(
                v3(30.0, 30.0, 30.0),
                BoxPosition::Center(v3(15.0, 0.0, 0.0)),
            )
            .unwrap(),
        )
        .unwrap();
    let rim = half.edges_at(&[v3(10.0, 0.0, 8.0)]).unwrap();
    let made = half.fillet_varying(&rim, &stops(0.5), STANDARD).unwrap();
    assert!(made.volume() < half.volume() && made.euler() == 2);
    // the crotch of a leaning arm is as narrow for a radius that changes a little. It has no end, so
    // a wall cuts it
    let crotch = arm_on_pipe(24.0, 18.0, 45.0, STANDARD).unwrap();
    let wall = block(
        v3(400.0, 100.0, 400.0),
        BoxPosition::Center(v3(0.0, -50.0, 0.0)),
    )
    .unwrap();
    let [ground, stem] = [&crotch.ground, &crotch.stem].map(|s| s.cut(&wall).unwrap());
    let open = Crotch::between("half of an arm".into(), ground, stem).unwrap();
    let s = open.case(1.0).unwrap().solid;
    let foot = s.edges_at(&open.places).unwrap();
    let ends = [(0.0, 5.0), (1.0, 4.6)].map(|(share, radius)| FilletStop { share, radius });
    let made = s.fillet_varying(&foot, &ends, STANDARD);
    assert!(matches!(made, Err(EdgeError::NoRoom(_))), "{made:?}");
}

/// A slab and a post of 2x by 2y mm that leans in it, with uprights of the radii `soft`
fn slab_and_post([x, y]: [f64; 2], soft: [f64; 4], [turn, tilt]: [f64; 2]) -> Crotch {
    let mut post = block(
        v3(2.0 * x, 2.0 * y, 50.0),
        BoxPosition::Center(v3(0.0, 0.0, 10.0)),
    )
    .unwrap();
    for ((a, b), r) in [(x, y), (-x, y), (-x, -y), (x, -y)].into_iter().zip(soft) {
        let edge = post.edges_at(&[v3(a, b, 10.0)]).unwrap();
        post = post.fillet(&edge, r, STANDARD).unwrap();
    }
    let stands = Affine::turn_z(turn).then(Affine::turn_x(tilt));
    let slab = block(
        v3(200.0, 200.0, 40.0),
        BoxPosition::Center(v3(0.0, 0.0, -20.0)),
    )
    .unwrap();
    let name = format!("post {x} {y} leans {tilt}");
    Crotch::between(name, slab, post.moved(stands).unwrap()).unwrap()
}

#[test]
fn the_foot_of_a_post_that_leans_any_way_is_on_its_ball() {
    let even = slab_and_post([6.0, 6.0], [1.0; 4], [30.0, 20.0]);
    for r in [0.5, 1.0, 2.5, 4.0] {
        assert_eq!(rounded(&even, r, STANDARD, 0.02).euler(), 2);
    }
    // four different uprights
    let wide = slab_and_post([4.76, 25.38], [0.58, 1.79, 2.41, 2.65], [159.0, 18.6]);
    assert_eq!(rounded(&wide, 5.12, STANDARD, 0.02).euler(), 2);
}

#[test]
fn a_foot_that_a_leaning_post_has_no_room_for_is_refused_with_the_largest_that_works() {
    let post = slab_and_post(
        [8.1626, 14.7582],
        [0.3297, 0.4651, 2.3162, 1.1858],
        [13.1025, 21.615],
    );
    let s = post.case(1.0).unwrap().solid;
    let ring = s.edges_at(&post.places).unwrap();
    let room = s.fillet_room(&ring, 5.5547, STANDARD).unwrap();
    let FilletRoom::Limited { radius, at } = room else {
        panic!("5.55 mm have room");
    };
    assert!(radius > 4.0 && radius < 5.5547, "{radius}");
    assert!(at.z.abs() < 1e-9, "{at:?}");
    assert_eq!(rounded(&post, radius, STANDARD, 0.03).euler(), 2);
}

#[test]
fn a_post_on_the_round_between_floor_and_wall_gets_a_foot_as_wide_as_it_fits() {
    [12.0, 9.0, 3.0].into_par_iter().for_each(|x| {
        let foot = post_on_round(x, 4.0, 6.0).unwrap();
        for r in [0.5, 1.0, 2.0] {
            let slack = foot.slack(r).unwrap() + 1e-9;
            let made = rounded(&foot, r, STANDARD, slack);
            assert!(made.volume() > foot.case(r).unwrap().solid.volume());
        }
    });
    // 3 mm of air between post and wall leave no room for a ball of 2 mm. The round below makes it
    // narrower still
    let foot = post_on_round(7.0, 4.0, 6.0).unwrap();
    assert_no_room(foot.rounded(2.0, STANDARD));
    let s = foot.case(2.0).unwrap().solid;
    let edge = s.edges_at(&foot.places).unwrap();
    let room = s.fillet_room(&edge, 2.0, STANDARD).unwrap();
    let FilletRoom::Limited { radius, at } = room else {
        panic!("2 mm have room");
    };
    assert!(radius > 1.2 && radius < 1.5, "{radius}");
    let away = hypot(at.x - 7.0, at.y);
    assert!((away - 4.0).abs() < 0.02 && at.x < 7.0, "{at:?}");
    // the edge of a post that just touches the wall fades out on it
    let touching = post_on_round(4.0, 4.0, 6.0).unwrap();
    let made = touching.rounded(0.5, STANDARD);
    assert!(
        matches!(made, Err(CaseError::Edge(EdgeError::BadEdge))),
        "{made:?}"
    );
}

#[test]
fn the_foot_of_a_post_on_a_round_lies_on_the_exact_path_of_its_ball() {
    let fine = Tolerance::new(0.003, 6.0).unwrap();
    let at_corner = |size| block(size, BoxPosition::Corner(v3(-4.0, -30.0, -4.0))).unwrap();
    let bare = at_corner(v3(60.0, 60.0, 4.0))
        .union(&at_corner(v3(4.0, 60.0, 24.0)))
        .unwrap();
    let post = RoundOptions {
        at: v3(9.0, 0.0, -2.0),
        tolerance: fine,
        ..RoundOptions::default()
    };
    let s = bare
        .fillet(&bare.edges_at(&[ORIGIN]).unwrap(), 6.0, fine)
        .unwrap()
        .union(&cylinder(4.0, 17.0, post).unwrap())
        .unwrap();
    let edge = s.edges_at(&[v3(13.0, 0.0, 0.0)]).unwrap();
    // a ball of 2 mm almost fills the 5 mm between post and wall, and there facets move it by more
    // than they are off
    for (r, most) in [(1.0, 0.004), (2.0, 0.006)] {
        let foot = s.fillet(&edge, r, fine).unwrap();
        let way: Vec<V3> = (0..3600)
            .map(|i| {
                let turn = f64::from(i) * PI / 1800.0;
                let x = 9.0 + (4.0 + r) * cos(turn);
                let height = if x < 6.0 {
                    6.0 - ((6.0 - r) * (6.0 - r) - (x - 6.0) * (x - 6.0)).sqrt()
                } else {
                    r
                };
                v3(x, (4.0 + r) * sin(turn), height)
            })
            .collect();
        let (mut off, mut count) = (0.0_f64, 0);
        for &p in foot.points() {
            // places on the post, the round, the wall and the floor do not belong to the foot
            let over = if p.x < 6.0 && p.z < 6.0 {
                6.0 - hypot(p.x - 6.0, p.z - 6.0)
            } else {
                p.z.min(p.x)
            };
            if over < 0.01 || p.z > r + 2.0 || hypot(p.x - 9.0, p.y) < 4.01 {
                continue;
            }
            let near = way.iter().map(|c| c.distance_to(p));
            let near = near.fold(f64::INFINITY, f64::min);
            if near < r + 0.5 {
                off = off.max((near - r).abs());
                count += 1;
            }
        }
        assert!(count > 1000 && off < most, "{count} places, {off} mm off");
    }
}
