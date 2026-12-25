//! Walls that are thin at a height where no flat face says so

use bloodcad_kernel::{Affine, Direction, RoundOptions, cylinder};

use super::super::Outcome::{Failed, Passed, Warned};
use super::super::width::{Least, LeftOut, narrowest};
use super::width::{at_least, part_width};
use super::*;

/// A bore of 5 mm along a direction through everything
fn bored(s: &Solid, axis: Direction, at: V3) -> Solid {
    let tool = RoundOptions {
        at,
        axis,
        centered: true,
        ..RoundOptions::default()
    };
    without(s, &cylinder(2.5, 100.0, tool).unwrap())
}

fn block_of_20() -> Solid {
    span((0.0, 40.0), (0.0, 20.0), (0.0, 20.0))
}

/// A part whose outline seen from the front has these corners, 30 mm deep
fn upright(corners: &[(f64, f64)]) -> Solid {
    prism(corners, 30.0).moved(Affine::turn_x(90.0)).unwrap()
}

/// Fails with a limit of its own, and warns without one
#[track_caller]
fn is_thin(s: &Solid, asked: f64, width: f64) {
    let told = at_least(s, asked);
    assert_eq!(outcome(&told), Some(Failed), "{told}");
    let found = number(&told).unwrap();
    assert!(
        found > width - 1e-3 && found < 1.02 * width + 2e-3,
        "{found} and not {width}"
    );
    if width < 0.49 {
        assert_eq!(outcome(&part_width(s)), Some(Warned));
    }
}

#[test]
fn a_web_between_two_level_bores_is_thin_at_any_height() {
    for (z, web) in [(5.0, 0.2), (7.0, 0.1), (14.3, 0.35), (10.0, 0.2)] {
        let one = bored(&block_of_20(), Direction::Y, v3(15.0, 10.0, z));
        let two = bored(&one, Direction::Y, v3(20.0 + web, 10.0, z));
        is_thin(&two, 1.0, web);
    }
    let apart = bored(&block_of_20(), Direction::Y, v3(15.0, 10.0, 5.0));
    let apart = bored(&apart, Direction::Y, v3(20.6, 10.0, 5.0));
    assert_eq!(outcome(&part_width(&apart)), Some(Passed));
    is_thin(&apart, 1.0, 0.6);
}

#[test]
fn a_level_bore_comes_too_close_to_a_side_or_to_an_upright_bore() {
    let beside = bored(&block_of_20(), Direction::Y, v3(2.65, 10.0, 5.0));
    is_thin(&beside, 1.0, 0.15);
    let one = bored(&block_of_20(), Direction::Y, v3(15.0, 10.0, 5.0));
    let crossed = bored(&one, Direction::Z, v3(20.2, 10.0, 0.0));
    is_thin(&crossed, 1.0, 0.2);
}

#[test]
fn a_wall_beside_a_dovetail_slot_stands_on_a_thin_foot() {
    let slot = |web: f64| {
        let foot = 20.0 - web;
        upright(&[
            (0.0, 0.0),
            (20.0, 0.0),
            (20.0, 10.0),
            (foot - 3.464, 10.0),
            (foot, 4.0),
            (4.0, 4.0),
            (4.0, 10.0),
            (0.0, 10.0),
        ])
    };
    is_thin(&slot(0.25), 1.0, 0.25);
    assert_eq!(outcome(&at_least(&slot(1.1), 1.0)), Some(Passed));
}

#[test]
fn a_groove_for_a_snap_leaves_a_thin_wall() {
    let wall = upright(&[
        (0.0, 0.0),
        (1.6, 0.0),
        (1.6, 6.45),
        (1.05, 7.0),
        (1.6, 7.55),
        (1.6, 20.0),
        (0.0, 20.0),
    ]);
    is_thin(&wall, 1.2, 1.05);
    assert_eq!(outcome(&at_least(&wall, 1.0)), Some(Passed));
}

#[test]
fn a_neck_beside_more_levels_than_are_cut_is_found() {
    // 300 steps, and beside them a post that has a thin neck between two level bores
    let mut outline = vec![(0.0, 0.0)];
    for i in 0..300 {
        let i = f64::from(i);
        outline.push((60.0 - 0.1 * i, 0.1 * i));
        outline.push((60.0 - 0.1 * i, 0.1 * (i + 1.0)));
    }
    outline.push((0.0, 30.0));
    let stair = upright(&outline);
    assert_eq!(outcome(&part_width(&stair)), Some(Passed));
    let one = bored(&stair, Direction::Y, v3(10.0, -15.0, 12.34));
    let necked = bored(&one, Direction::Y, v3(15.2, -15.0, 12.34));
    is_thin(&necked, 1.0, 0.2);
    // along a direction that leans, nobody looks between the levels, so it cannot say that the part
    // is thick enough
    let leaning = stair.moved(Affine::turn_x(20.0)).unwrap();
    let looked = narrowest(&leaning, Least::STANDARD).unwrap();
    assert_eq!(looked.left_out, Some(LeftOut::Levels));
    let told = part_width(&leaning);
    assert_eq!(told.verdict, Verdict::NotClear);
    assert_says(&told, "more than 256 flat faces that lean the same way");
}

#[test]
fn a_first_layer_that_is_narrower_on_purpose_has_its_own_limit() {
    // a wall of 1 mm whose first layer of 0.2 mm is 0.15 mm narrower on each side
    let wall = |wide: f64| {
        let x = wide / 2.0;
        joined(
            &span((-x, x), (0.0, 20.0), (0.2, 10.0)),
            &span((0.15 - x, x - 0.15), (0.15, 19.85), (0.0, 0.2)),
        )
    };
    let look = |s: &Solid, on_bed: f64| {
        let least = Least { above: 0.9, on_bed };
        narrowest(s, least).unwrap().narrow.map(|n| n.stroke.size)
    };
    for on_bed in [0.0, 0.4] {
        assert_eq!(look(&wall(1.0), on_bed), None);
        assert!(look(&wall(0.8), on_bed).is_some_and(|w| (w - 0.8).abs() < 1e-6));
    }
    assert!(look(&wall(1.0), 0.9).is_some_and(|w| (w - 0.7).abs() < 1e-6));
}

#[test]
fn ridges_and_points_stay_what_they_are() {
    // a plate with ridges of 60 degrees, one with rows of pyramids, and a cube on its corner
    let ridges: Vec<(f64, f64)> = (0..20)
        .flat_map(|i| {
            let x = f64::from(20 - i) * 2.0;
            [(x, 3.0), (x - 1.0, 4.7)]
        })
        .collect();
    let mut outline = vec![(0.0, 0.0), (40.0, 0.0)];
    outline.extend(ridges);
    outline.push((0.0, 3.0));
    let ridged = upright(&outline);
    let crossed = ridged.moved(Affine::turn_z(90.0)).unwrap();
    let pyramids = shifted(&ridged, -20.0, 15.0, 0.0)
        .intersect(&shifted(&crossed, -15.0, -20.0, 0.0))
        .unwrap();
    let lean = Affine::turn_x(45.0).then(Affine::turn_y(35.264));
    let cube = cube(20.0, 20.0, 20.0, v3(0.0, 0.0, 0.0))
        .moved(lean)
        .unwrap();
    for s in [ridged, pyramids, cube] {
        assert_eq!(outcome(&part_width(&s)), Some(Passed));
    }
}
