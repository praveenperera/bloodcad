//! Walls and offsets, measured from the faces of the part, and the judge that does so

use std::f64::consts::PI;

use bloodcad_kernel::trig::sin_cos;
use bloodcad_kernel::{
    Affine, BoxPosition, Loop, Mesh, ORIGIN, Profile, RoundOptions, Solid, Tolerance, V2, V3,
    WallWay, block, cylinder, extrude, v2, v3,
};
use bloodcad_stress::shells::family::Shells;
use bloodcad_stress::shells::judge::{WallCalls, WallLook, shell_judge};
use bloodcad_stress::shells::{Opening, WallCase, WallWork};

const UP: V3 = v3(0.0, 0.0, 1.0);

/// A case from a box or a rod whose wall is known
fn known_case(part: &Solid, open: &[Opening], work: WallWork, wall: f64) -> WallCase {
    WallCase {
        part: part.clone(),
        open: open.to_vec(),
        work,
        wall,
        cell: None,
        label: "known".into(),
    }
}

fn rod(radius: f64, height: f64, from: f64) -> Solid {
    let options = RoundOptions {
        at: v3(0.0, 0.0, from),
        ..RoundOptions::default()
    };
    cylinder(radius, height, options).unwrap()
}

/// A cup of 24 mm with a wall of `side` and a floor of 2 mm
fn known_cup(side: f64) -> Solid {
    rod(12.0, 30.0, 0.0)
        .cut(&rod(12.0 - side, 40.0, 2.0))
        .unwrap()
}

fn judged(case: &WallCase, made: &Solid) -> WallLook {
    let look = case.look(made, 0.05, 1);
    assert!(look.spots > 1000, "{look:?}");
    look
}

/// Checks that a wall is off by at most so much, with every place right
#[track_caller]
fn assert_right(look: WallLook, most: f64) {
    assert!(look.thin.by < most && look.thick.by < most, "{look:?}");
    assert_eq!((look.missing.count, look.extra.count), (0, 0), "{look:?}");
}

#[track_caller]
fn assert_near(is: f64, should: f64, slack: f64) {
    assert!((is - should).abs() < slack, "{is} and not {should}");
}

#[test]
fn the_judge_passes_a_right_wall_and_finds_each_kind_of_wrong_one() {
    let top = Opening {
        at: v3(0.0, 0.0, 30.0),
        out: UP,
    };
    let whole = rod(12.0, 30.0, 0.0);
    let case = known_case(&whole, &[top], WallWork::Inside, 2.0);
    assert_right(judged(&case, &known_cup(2.0)), 0.02);
    let thin = judged(&case, &known_cup(1.7));
    assert_near(thin.thin.by, 0.3, 0.02);
    assert!(thin.missing.count > 100, "{thin:?}");
    let thick = judged(&case, &known_cup(2.4));
    assert_near(thick.thick.by, 0.4, 0.02);
    assert!(thick.extra.count > 100, "{thick:?}");
    // a hollow that was forgotten leaves no new face to measure
    assert!(judged(&case, &whole).extra.count > 500);
}

#[test]
fn the_judge_knows_walls_around_a_part_and_parts_that_grow_and_shrink() {
    let centered = |x, y, z| block(v3(x, y, z), BoxPosition::Center(ORIGIN)).unwrap();
    let whole = centered(20.0, 16.0, 12.0);
    let shrunk = known_case(&whole, &[], WallWork::Shrunk, 1.5);
    assert_right(judged(&shrunk, &centered(17.0, 13.0, 9.0)), 1e-6);
    // sharp corners stand out farther than a distance allows
    let grown = known_case(&whole, &[], WallWork::Grown, 1.5);
    let corners = judged(&grown, &centered(23.0, 19.0, 15.0)).thick.by;
    assert_near(corners, 1.5 * (3.0_f64.sqrt() - 1.0), 1e-6);
    let ends = [
        Opening {
            at: ORIGIN,
            out: UP * -1.0,
        },
        Opening {
            at: v3(0.0, 0.0, 25.0),
            out: UP,
        },
    ];
    let tube = rod(11.0, 25.0, 0.0).cut(&rod(10.0, 27.0, -1.0)).unwrap();
    let around = known_case(&rod(10.0, 25.0, 0.0), &ends, WallWork::Around, 1.0);
    assert_right(judged(&around, &tube), 0.02);
}

/// A bar along z with this outline, which starts at a height
fn bar_of(outline: &[V2], from: f64, long: f64) -> Solid {
    let profile = Profile::new(Loop::polygon(outline).unwrap()).unwrap();
    extrude(&profile, long, Tolerance::STANDARD)
        .unwrap()
        .moved(Affine::shift(v3(0.0, 0.0, from)))
        .unwrap()
}

#[test]
fn the_judge_finds_a_wall_without_its_foot_over_an_open_step() {
    let outline = [
        v2(0.0, 0.0),
        v2(40.0, 0.0),
        v2(40.0, 15.0),
        v2(20.0, 15.0),
        v2(30.0, 35.0),
        v2(0.0, 35.0),
    ];
    let part = bar_of(&outline, 0.0, 30.0);
    let step = Opening {
        at: v3(30.0, 15.0, 15.0),
        out: v3(0.0, 1.0, 0.0),
    };
    let case = known_case(&part, &[step], WallWork::Inside, 3.0);
    // the inner face crosses the height of the step 3 mm behind the leaning face, as measured
    // square to it
    let foot = 20.0 - 1.5 * 5.0_f64.sqrt();
    let below = [v2(3.0, 3.0), v2(37.0, 3.0), v2(37.0, 15.0)];
    let above = [v2(foot + 8.5, 32.0), v2(3.0, 32.0)];
    let hollow = |feet: &[V2]| {
        let outline = [&below[..], feet, &above[..]].concat();
        part.cut(&bar_of(&outline, 3.0, 24.0)).unwrap()
    };
    assert_right(judged(&case, &hollow(&[v2(foot, 15.0)])), 1e-6);
    let sine = 1.0 / 5.0_f64.sqrt();
    let gone = [v2(20.0, 15.0), v2(20.0 - 6.0 * sine, 15.0 + 3.0 * sine)];
    assert!(judged(&case, &hollow(&gone)).thin.by > 1.0);
}

/// Checks the exact wall of a seed, which another version refused or took minutes for
fn check_exact_wall(family: Shells, seed: u64) {
    let v = shell_judge(family, WallCalls::Exact, seed);
    assert_eq!((v.wrong, v.refused), (Vec::new(), Vec::new()));
    assert_eq!(v.right, 1);
    assert!(v.spots > 3000, "{} places", v.spots);
}

#[test]
fn a_dome_shrinks_by_more_than_the_round_on_its_edge() {
    check_exact_wall(Shells::Domes, 51);
}

#[test]
fn a_wall_around_a_rounded_box_whose_edge_has_a_narrow_strip_of_facets() {
    check_exact_wall(Shells::Domes, 63);
}

#[test]
fn a_wall_in_a_domed_box_whose_steps_cannot_all_go_without_bending_flat_facets() {
    check_exact_wall(Shells::Domes, 50);
}

#[test]
fn a_domed_box_with_a_step_beside_its_corner_grows_evenly() {
    check_exact_wall(Shells::Domes, 2025);
}

#[test]
fn a_wall_over_an_open_step_that_leans_out() {
    check_exact_wall(Shells::Steps, 2);
}

#[test]
fn a_wall_in_a_goblet_whose_foot_is_open_on_top() {
    check_exact_wall(Shells::Steps, 4);
}

#[test]
fn a_wall_in_a_pipe_that_twists_from_round_to_oval() {
    check_exact_wall(Shells::Pipes, 19);
}

#[test]
fn a_wall_in_a_pipe_with_an_oval_end_sharper_than_the_wall() {
    check_exact_wall(Shells::Pipes, 5);
}

#[test]
fn a_wall_in_a_short_pipe_whose_oval_is_little_wider_than_its_round_end() {
    check_exact_wall(Shells::Pipes, 1016);
}

#[test]
fn a_hollow_in_a_vase_whose_rim_flares() {
    check_exact_wall(Shells::Vases, 57);
}

#[test]
fn a_handle_whose_narrow_facets_only_have_to_turn_grows_without_a_grid() {
    let [case] = &Shells::Handles.cases(42).unwrap()[..] else {
        panic!("a seed is one handle");
    };
    assert_eq!(case.work, WallWork::Grown);
    let made = case.any().unwrap();
    assert_eq!(made.way, WallWay::Exact);
    // about one triangle over each of the old ones, as no step got rounds
    let triangles = made.solid.triangle_count();
    assert!((5000..9000).contains(&triangles), "{triangles} triangles");
}

#[test]
fn random_turned_parts_get_walls_and_grow_and_shrink() {
    // some slabs of 409 and 422 go twice along the same side before they are parted, and corners in
    // the valleys of 134 and 339 would stray to the side
    for seed in [1, 2, 3, 134, 339, 409, 422] {
        let v = shell_judge(Shells::Random, WallCalls::Any, seed);
        assert_eq!((v.wrong, v.refused), (Vec::new(), Vec::new()));
        assert_eq!(v.right, 3);
    }
}

/// A pipe from round to oval as other programs write it, with one long facet pair for each step of
/// 30 degrees
fn jagged_pipe() -> Solid {
    let mut points = vec![ORIGIN, v3(0.0, 0.0, 40.0)];
    for i in 0..12 {
        let (s, c) = sin_cos(PI / 6.0 * f64::from(i));
        points.push(v3(12.0 * c, 12.0 * s, 0.0));
        points.push(v3(7.0 * c, 22.0 * s, 40.0));
    }
    let around = (0..12).flat_map(|i| {
        let (a, b) = (2 + 2 * i, 2 + 2 * ((i + 1) % 12));
        [
            [0, b, a],
            [1, a + 1, b + 1],
            [a, b, b + 1],
            [a, b + 1, a + 1],
        ]
    });
    Mesh::new(points, around.collect())
        .unwrap()
        .to_solid()
        .unwrap()
}

#[test]
fn a_wall_from_a_grid_is_as_good_as_it_says() {
    let ends = [
        Opening {
            at: ORIGIN,
            out: UP * -1.0,
        },
        Opening {
            at: v3(0.0, 0.0, 40.0),
            out: UP,
        },
    ];
    let case = known_case(&jagged_pipe(), &ends, WallWork::Inside, 4.0);
    let made = case.any().unwrap();
    let WallWay::Grid(grid) = made.way else {
        panic!("made without a grid");
    };
    let look = case.look(&made.solid, 0.05 + grid.error, 1);
    assert_right(look, 0.05 + grid.error);
    assert!(look.spots > 1000, "{look:?}");
}
