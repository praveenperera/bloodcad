//! Walls that are thin at a height where no flat face says so

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use feruscad_kernel::{
    Affine, Budget, Direction, Graded, Implicit, LatticeSurface, LatticeWall, ORIGIN, RoundOptions,
    Sampling, cylinder,
};

use super::super::Outcome::{Failed, Passed, Warned};
use super::super::width::{Least, LeftOut, TrackLimits, narrowest, narrowest_within};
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
    let looked = narrowest(&leaning, Least::of(&Printer::unmeasured())).unwrap();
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

#[test]
fn a_short_thin_foot_on_a_solid_floor_warns_while_an_overhang_tip_in_air_passes() {
    // a symmetric 0.25 mm neck standing on a solid floor whose two 50-degree walls widen past
    // 0.5 mm after only 0.15 mm of height (shorter than one 0.2 mm layer, taller than the
    // 0.005 mm seam sliver) must still fail/warn
    let short_foot = upright(&[
        (0.0, 0.0),
        (20.0, 0.0),
        (20.0, 4.0),
        (10.125, 4.0),
        (12.0, 6.25),
        (12.0, 10.0),
        (8.0, 10.0),
        (8.0, 6.25),
        (9.875, 4.0),
        (0.0, 4.0),
    ]);
    is_thin(&short_foot, 1.0, 0.25);

    // a shallow sloped overhang sticking out from an upright wall, with only air under its sharp
    // tip, is no thin foot
    let overhang = upright(&[
        (0.0, 0.0),
        (8.0, 0.0),
        (8.0, 16.0),
        (18.0, 20.0),
        (18.0, 23.0),
        (0.0, 23.0),
    ]);
    assert_eq!(outcome(&part_width(&overhang)), Some(Passed));

    // a circular arch cut into a thick wall opens steeply at its crown with only air underneath
    let arch = without(
        &span((-20.0, 20.0), (0.0, 4.0), (0.0, 20.0)),
        &cylinder(
            8.0,
            20.0,
            RoundOptions {
                at: v3(0.0, 2.0, 4.0),
                axis: Direction::Y,
                centered: true,
                ..RoundOptions::default()
            },
        )
        .unwrap(),
    );
    assert_eq!(outcome(&part_width(&arch)), Some(Passed));
}

#[test]
fn an_overhanging_wedge_standing_on_a_post_warns_even_when_its_ends_are_in_air() {
    // a 20 mm wedge with a 0.2 mm foot widening to 4 mm, standing on solid posts of various
    // lengths and offsets while its overhanging ends sit over air
    let wedge = prism(&[(9.9, 4.0), (10.1, 4.0), (12.0, 8.0), (8.0, 8.0)], 20.0)
        .moved(Affine::turn_x(90.0))
        .unwrap();
    // note: turn_x(90) maps +Z (extrusion 0..20) to -Y (-20..0); floating in air it passes
    assert!(
        narrowest(&wedge, Least::of(&Printer::unmeasured()))
            .unwrap()
            .narrow
            .is_none()
    );
    for (y0, y1) in [
        (-19.0, -1.0),
        (-15.0, -5.0),
        (-12.0, -8.0),
        (-11.0, -9.0),
        (-10.5, -9.5),
        (-3.0, -1.0),
    ] {
        let post = span((0.0, 20.0), (y0, y1), (0.0, 4.0));
        let part = joined(&wedge, &post);
        is_thin(&part, 1.0, 0.2);
    }
}

#[test]
fn a_parallel_thin_wall_is_not_excused_by_a_pointed_top() {
    // 1.0 mm wide, 13 mm high parallel wall with a 45-degree foot and a 0.5 mm point on top
    let tall = upright(&[
        (0.0, 0.0),
        (20.0, 0.0),
        (20.0, 4.0),
        (11.5, 4.0),
        (10.5, 5.0),
        (10.5, 18.0),
        (10.0, 18.5),
        (9.5, 18.0),
        (9.5, 5.0),
        (8.5, 4.0),
        (0.0, 4.0),
    ]);
    is_thin(&tall, 2.0, 1.0);

    // 0.4 mm wide, 3 mm high parallel wall with a 0.2 mm point on top under the default 0.5 limit
    let narrow = upright(&[
        (0.0, 0.0),
        (20.0, 0.0),
        (20.0, 4.0),
        (11.2, 4.0),
        (10.2, 5.0),
        (10.2, 8.0),
        (10.0, 8.2),
        (9.8, 8.0),
        (9.8, 5.0),
        (8.8, 4.0),
        (0.0, 4.0),
    ]);
    is_thin(&narrow, 0.5, 0.4);
}

#[test]
fn a_thin_foot_on_a_thin_floor_or_midair_shelf_warns() {
    let on_floor = |floor: f64| {
        upright(&[
            (0.0, 0.0),
            (20.0, 0.0),
            (20.0, floor),
            (10.125, floor),
            (12.0, floor + 2.25),
            (12.0, floor + 6.0),
            (8.0, floor + 6.0),
            (8.0, floor + 2.25),
            (9.875, floor),
            (0.0, floor),
        ])
    };
    is_thin(&on_floor(0.28), 1.0, 0.25);
    is_thin(&on_floor(0.20), 1.0, 0.25);

    // the same 0.25 mm foot standing on a 0.28 mm shelf suspended in mid-air
    let shelf = upright(&[
        (0.0, 0.0),
        (2.0, 0.0),
        (2.0, 4.0),
        (20.0, 4.0),
        (20.0, 4.28),
        (10.125, 4.28),
        (12.0, 6.53),
        (12.0, 10.0),
        (8.0, 10.0),
        (8.0, 6.53),
        (9.875, 4.28),
        (0.0, 4.28),
    ]);
    is_thin(&shelf, 1.0, 0.25);
}

#[test]
fn a_lattice_saddle_splits_into_air_above_the_disc() {
    let lattice = Implicit::lattice(
        LatticeSurface::Gyroid,
        &Graded::constant(8.0).unwrap(),
        &LatticeWall::mm(1.0).unwrap(),
    )
    .unwrap();
    let panel = cube(8.0, 6.0, 7.0, v3(0.0, -2.0, 3.5))
        .infilled(&lattice, 1.2, Sampling::cell(0.4).unwrap())
        .unwrap();
    // just above the saddle the two branches flank an air gap
    let probe = panel.probe();
    let center = v3(0.0, -2.0, 5.5714);
    let offset = v3(0.05, -0.04, 0.0);
    assert!(!probe.contains(center));
    assert!(probe.contains(center + offset));
    assert!(probe.contains(center - offset));
    assert_eq!(outcome(&part_width(&panel)), Some(Passed));
}

#[test]
fn a_gently_sloping_or_shallow_thin_foot_is_not_lost() {
    // one upright wall and one side rising 0.1 mm per mm (slope 10), with an unrelated level face
    // 0.001 mm above the foot forcing a vertex-clearing nudge
    let gentle = upright(&[
        (0.0, 0.0),
        (25.0, 0.0),
        (25.0, 4.001),
        (22.0, 4.001),
        (22.0, 4.0),
        (10.25, 4.0),
        (20.25, 5.0),
        (20.25, 10.0),
        (10.0, 10.0),
        (10.0, 4.0),
        (0.0, 4.0),
    ]);
    is_thin(&gentle, 1.0, 0.25);

    // a shallow foot that stays under 0.5 mm for 0.0125 mm of height (well above the 0.005 mm
    // seam-sliver bound) must warn
    let shallow = upright(&[
        (0.0, 0.0),
        (20.0, 0.0),
        (20.0, 4.0),
        (10.125, 4.0),
        (12.0, 4.1875),
        (12.0, 10.0),
        (8.0, 10.0),
        (8.0, 4.1875),
        (9.875, 4.0),
        (0.0, 4.0),
    ]);
    is_thin(&shallow, 1.0, 0.25);
}

#[test]
fn tip_checks_and_cut_cap_respect_budget_and_report_not_clear() {
    // each blunt wedge takes more than two layers to widen, so the search must follow its tip
    let mut outline = vec![(0.0, 0.0), (40.0, 0.0)];
    for i in (0..20).rev() {
        let x = f64::from(i) * 2.0;
        outline.push((x + 2.0, 3.0));
        outline.push((x + 1.15, 7.0));
        outline.push((x + 0.85, 7.0));
    }
    outline.push((0.0, 3.0));
    let comb = upright(&outline);
    let usual = Least::of(&Printer::unmeasured());
    let full = narrowest(&comb, usual).unwrap();
    assert!(full.narrow.is_none() && full.left_out.is_none());

    let is_over = |res: Result<Result<_, feruscad_kernel::ShapeError>, _>| {
        res.is_err() || matches!(res, Ok(Err(e)) if e.is_over_budget())
    };
    let stop = Arc::new(AtomicBool::new(true));
    let stop_budget = Budget {
        stop: Some(stop),
        ..Budget::default()
    };
    assert!(
        is_over(stop_budget.run(|| narrowest(&comb, usual))),
        "expected stopped budget to halt narrowest"
    );

    let zero_budget = Budget {
        time: Some(Duration::ZERO),
        ..Budget::default()
    };
    assert!(
        is_over(zero_budget.run(|| narrowest(&comb, usual))),
        "expected expired budget to halt narrowest"
    );

    let limits = TrackLimits::for_least(usual.above);
    for cap in [
        TrackLimits {
            max_steps: 1,
            ..limits
        },
        TrackLimits {
            max_reach: 0.01,
            ..limits
        },
        TrackLimits {
            max_tracks: 1,
            ..limits
        },
    ] {
        let limited = narrowest_within(&comb, usual, cap).unwrap();
        assert!(limited.narrow.is_none());
        assert_eq!(limited.left_out, Some(LeftOut::Tracking));
    }
}

#[test]
fn leaning_and_partly_supported_necks_do_not_hide_behind_one_end() {
    // a 0.4 mm wide, 1 mm tall leaning web supported along its full 20 mm length
    let leaning = prism(
        &[
            (8.8, 0.0),
            (11.2, 0.0),
            (11.2, 3.0),
            (10.2, 5.0),
            (10.65, 6.0),
            (11.25, 8.0),
            (11.25, 10.0),
            (9.65, 10.0),
            (9.65, 8.0),
            (10.25, 6.0),
            (9.8, 5.0),
            (8.8, 3.0),
        ],
        20.0,
    )
    .moved(Affine::turn_x(90.0))
    .unwrap();
    is_thin(&leaning, 0.5, 0.4);
    is_thin(&leaning, 1.0, 0.4);

    // upper wedge (20 mm) on shorter lower wedge (15 mm), meeting at a 0.4 mm neck
    let upper = prism(&[(9.8, 4.0), (10.2, 4.0), (13.3, 8.0), (6.7, 8.0)], 20.0)
        .moved(Affine::turn_x(90.0))
        .unwrap();
    let lower = prism(&[(6.7, 0.0), (13.3, 0.0), (10.2, 4.0), (9.8, 4.0)], 15.0)
        .moved(Affine::turn_x(90.0))
        .unwrap();
    let hourglass = joined(&upper, &lower);
    is_thin(&hourglass, 1.0, 0.4);

    // tapered neck narrowing from 0.45 mm (y = 0) to 0.25 mm (y = 20) supported only on y = 0..10
    let tapered = {
        let p0 = [
            v3(9.775, 0.0, 4.0),
            v3(10.225, 0.0, 4.0),
            v3(13.0, 0.0, 8.0),
            v3(7.0, 0.0, 8.0),
        ];
        let p1 = [
            v3(9.875, 20.0, 4.0),
            v3(10.125, 20.0, 4.0),
            v3(13.0, 20.0, 8.0),
            v3(7.0, 20.0, 8.0),
        ];
        let mut faces = vec![
            [p0[0], p0[1], p0[2]],
            [p0[0], p0[2], p0[3]],
            [p1[0], p1[2], p1[1]],
            [p1[0], p1[3], p1[2]],
        ];
        for i in 0..4 {
            let j = (i + 1) % 4;
            faces.push([p0[i], p1[i], p1[j]]);
            faces.push([p0[i], p1[j], p0[j]]);
        }
        let top = feruscad_kernel::Mesh::from_places(&faces)
            .unwrap()
            .to_solid()
            .unwrap();
        let base = span((7.0, 13.0), (0.0, 10.0), (0.0, 4.0));
        joined(&top, &base)
    };
    assert_eq!(outcome(&at_least(&tapered, 1.0)), Some(Failed));
    assert_eq!(outcome(&part_width(&tapered)), Some(Warned));

    // a 0.4 mm wide, 0.08 mm tall upright neck on a full floor under a half-length flat ceiling
    let floor = span((6.0, 14.0), (0.0, 20.0), (0.0, 4.0));
    let neck = span((9.8, 10.2), (0.0, 20.0), (4.0, 4.08));
    let ceiling = span((6.0, 14.0), (0.0, 10.0), (4.08, 8.0));
    let hanging = joined(&joined(&floor, &neck), &ceiling);
    is_thin(&hanging, 1.0, 0.4);
}

#[test]
fn a_thin_foot_on_a_sloped_or_tilted_thin_shelf_or_roof_warns() {
    // 0.25 mm foot on a ~0.20 mm shelf whose underside is not level
    let sloped_under = upright(&[
        (0.0, 0.0),
        (2.0, 0.0),
        (2.0, 3.98),
        (20.0, 4.005),
        (20.0, 4.2),
        (10.125, 4.2),
        (12.0, 6.45),
        (12.0, 10.0),
        (8.0, 10.0),
        (8.0, 6.45),
        (9.875, 4.2),
        (0.0, 4.2),
    ]);
    is_thin(&sloped_under, 1.0, 0.25);

    // 0.25 mm neck hanging under a ~0.20 mm roof whose top is sloped
    let sloped_roof = upright(&[
        (0.0, 0.0),
        (2.0, 0.0),
        (2.0, 5.8),
        (9.875, 5.8),
        (8.0, 3.55),
        (8.0, 0.0),
        (12.0, 0.0),
        (12.0, 3.55),
        (10.125, 5.8),
        (20.0, 5.8),
        (20.0, 6.0),
        (0.0, 6.025),
    ]);
    is_thin(&sloped_roof, 1.0, 0.25);

    // 0.25 mm foot standing on a 0.25 mm shelf tilted by 2 degrees (the 0.009 mm step across the
    // 0.25 mm foot widens the first level cut slightly to ~0.258 mm)
    let tilted_shelf = upright(&[
        (0.0, 0.0),
        (2.0, 0.0),
        (2.0, 4.0),
        (20.0, 4.628),
        (20.0, 4.878),
        (10.125, 4.533),
        (12.0, 6.783),
        (12.0, 10.0),
        (8.0, 10.0),
        (8.0, 6.783),
        (9.875, 4.524),
        (0.0, 4.18),
    ]);
    is_thin(&tilted_shelf, 1.0, 0.258);
}

#[test]
fn a_sharp_ridge_that_never_reaches_the_limit_warns_while_a_low_bump_passes() {
    let ridge = |height: f64| {
        upright(&[
            (0.0, 0.0),
            (20.0, 0.0),
            (20.0, 4.0),
            (10.2, 4.0),
            (10.0, 4.0 + height),
            (9.8, 4.0),
            (0.0, 4.0),
        ])
    };
    for h in [0.6, 1.5, 2.8] {
        let s = ridge(h);
        assert_eq!(outcome(&part_width(&s)), Some(Warned), "height {h}");
        assert_eq!(outcome(&at_least(&s, 0.5)), Some(Failed), "height {h}");
    }
    // a tiny 0.2 mm tall bump (< 2 layers) on a plate is a rim and stays silent
    assert_eq!(outcome(&part_width(&ridge(0.2))), Some(Passed));
}

#[test]
fn tilted_thick_boxes_and_sloped_roofs_pass() {
    let b = span((0.0, 20.0), (0.0, 14.0), (0.0, 9.0));
    for (x, y) in [
        (30.0, 2.0),
        (45.0, 0.5),
        (45.0, 2.0),
        (45.0, 5.0),
        (60.0, 2.0),
        (60.0, 5.5),
        (84.0588550607, 328.1458886341797),
        (276.68505829911373, 50.87571393421063),
    ] {
        let t = b.moved(Affine::turn_x(x).then(Affine::turn_y(y))).unwrap();
        let t = t
            .moved(Affine::shift(v3(0.0, 0.0, 5.0 - t.bounds().low.z)))
            .unwrap();
        let looked = narrowest(&t, Least::of(&Printer::unmeasured())).unwrap();
        assert!(
            looked.narrow.is_none() && looked.left_out.is_none(),
            "tilted box ({x}, {y}): narrow={:?} left_out={:?}",
            looked.narrow.map(|n| n.stroke.size),
            looked.left_out
        );
    }

    let roof = upright(&[
        (0.0, 0.0),
        (20.0, 0.0),
        (20.0, 5.0),
        (10.0, 15.0),
        (0.0, 5.0),
    ]);
    let base = span((-50.0, 50.0), (-50.0, 50.0), (-50.0, 0.0));
    for deg in [1.25, 2.0, 3.0, 5.0] {
        let r = without(
            &roof
                .moved(Affine::turn_x(deg))
                .unwrap()
                .moved(Affine::shift(v3(0.0, 0.0, -1.0)))
                .unwrap(),
            &base,
        );
        let looked = narrowest(&r, Least::of(&Printer::unmeasured())).unwrap();
        assert!(
            looked.narrow.is_none() && looked.left_out.is_none(),
            "sloped roof {deg} deg: narrow={:?} left_out={:?}",
            looked.narrow.map(|n| n.stroke.size),
            looked.left_out
        );
    }
}

#[test]
fn tapered_and_leaning_three_and_five_sided_posts_warn() {
    let tower = |n: usize, lo: f64, hi: f64, z0: f64, h: f64, shift: f64| -> Solid {
        let ring = |r: f64, z: f64, dx: f64| -> Vec<V3> {
            let big = r / feruscad_trig::cos(std::f64::consts::PI / n as f64);
            (0..n)
                .map(|i| {
                    let a = 0.1 + std::f64::consts::TAU * i as f64 / n as f64;
                    v3(
                        big * feruscad_trig::cos(a) + dx,
                        big * feruscad_trig::sin(a),
                        z,
                    )
                })
                .collect()
        };
        let (a, b) = (ring(lo, z0, 0.0), ring(hi, z0 + h, shift));
        let mut faces = Vec::new();
        for i in 1..n - 1 {
            faces.push([a[0], a[i + 1], a[i]]);
            faces.push([b[0], b[i], b[i + 1]]);
        }
        for i in 0..n {
            let j = (i + 1) % n;
            faces.push([a[i], a[j], b[j]]);
            faces.push([a[i], b[j], b[i]]);
        }
        feruscad_kernel::Mesh::from_places(&faces)
            .unwrap()
            .to_solid()
            .unwrap()
    };
    let plate = span((-10.0, 10.0), (-10.0, 10.0), (0.0, 3.0));
    for n in [3, 5] {
        // upright tapered posts on bed, on a plate, hanging in air, and leaning
        let cases = [
            (
                "on bed 0.6->0.3",
                tower(n, 0.3, 0.15, 0.0, 20.0, 0.0),
                0.303,
            ),
            (
                "on bed 3.0->0.3",
                tower(n, 1.5, 0.15, 0.0, 40.0, 0.0),
                0.314,
            ),
            ("on bed 2.0->0.2", tower(n, 1.0, 0.1, 0.0, 60.0, 0.0), 0.206),
            (
                "on plate 3.0->0.3",
                joined(&plate, &tower(n, 1.5, 0.15, 2.5, 40.0, 0.0)),
                0.314,
            ),
            (
                "hanging 0.3->3.0",
                tower(n, 0.15, 1.5, 5.0, 40.0, 0.0),
                0.314,
            ),
            (
                "leaning on plate",
                joined(&plate, &tower(n, 0.15, 0.15, 2.5, 20.0, 8.0)),
                0.3,
            ),
            (
                "wide base thin top",
                joined(&plate, &tower(n, 1.0, 0.1, 2.5, 60.0, 5.0)),
                0.206,
            ),
        ];
        for (name, s, want) in cases {
            let looked = narrowest(&s, Least::of(&Printer::unmeasured())).unwrap();
            let got = looked
                .narrow
                .unwrap_or_else(|| panic!("missed {name} n={n}: left_out={:?}", looked.left_out))
                .stroke
                .size;
            assert!(
                (got - want).abs() < 0.02,
                "{name} n={n}: got {got}, expected ~{want}"
            );
        }
    }
}

#[test]
fn corner_to_corner_webs_between_square_pockets_warn() {
    let block = span((0.0, 30.0), (0.0, 30.0), (0.0, 8.0));
    for (la, lb) in [(4.0, 4.0), (3.0, 4.0), (4.0, 2.0)] {
        for mirror in [false, true] {
            let a = span((5.0, 15.0), (10.0, 15.0), (la, 9.0));
            let b = if mirror {
                span((15.27, 25.0), (2.0, 10.0 - 0.24), (lb, 9.0))
            } else {
                span((15.27, 25.0), (15.24, 25.0), (lb, 9.0))
            };
            let s = without(&without(&block, &a), &b);
            is_thin(&s, 0.5, feruscad_trig::hypot(0.27, 0.24));
        }
    }
}

#[test]
fn short_drafted_raised_and_hanging_strokes_warn() {
    for h in [0.05, 0.1, 0.2, 0.3, 0.39] {
        // drafted raised stroke (0.4 mm base -> 0.3 mm top) on a flat plate
        let flat = upright(&[
            (0.0, 0.0),
            (20.0, 0.0),
            (20.0, 4.0),
            (10.2, 4.0),
            (10.15, 4.0 + h),
            (9.85, 4.0 + h),
            (9.8, 4.0),
            (0.0, 4.0),
        ]);
        // same stroke on a slightly sloped plate with no flat level at its base
        let sloped = upright(&[
            (0.0, 0.0),
            (20.0, 0.0),
            (20.0, 4.2),
            (10.2, 4.004),
            (10.15, 4.0 + h),
            (9.85, 4.0 + h),
            (9.8, 3.996),
            (0.0, 3.8),
        ]);
        // hanging drafted stroke under a flat ceiling
        let hanging = upright(&[
            (0.0, 5.0),
            (9.8, 5.0),
            (9.85, 5.0 - h),
            (10.15, 5.0 - h),
            (10.2, 5.0),
            (20.0, 5.0),
            (20.0, 9.0),
            (0.0, 9.0),
        ]);
        for (kind, s) in [("flat", flat), ("sloped", sloped), ("hanging", hanging)] {
            assert_eq!(outcome(&part_width(&s)), Some(Warned), "{kind} h={h}");
            assert_eq!(outcome(&at_least(&s, 0.5)), Some(Failed), "{kind} h={h}");
        }
    }
    // a 45-degree chamfered rim on a thick wall still widens past 0.5 mm and passes
    let chamfer = upright(&[
        (0.0, 0.0),
        (2.0, 0.0),
        (2.0, 4.0),
        (1.15, 4.85),
        (0.85, 4.85),
        (0.0, 4.0),
    ]);
    assert_eq!(outcome(&part_width(&chamfer)), Some(Passed));
}

#[test]
fn drafted_corner_to_corner_pocket_webs_warn() {
    let drafted_pocket = |x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64, draft: f64| {
        let s = draft * (z1 - z0);
        let b = [
            v3(x0 + s, y0 + s, z0),
            v3(x1 - s, y0 + s, z0),
            v3(x1 - s, y1 - s, z0),
            v3(x0 + s, y1 - s, z0),
        ];
        let t = [
            v3(x0, y0, z1),
            v3(x1, y0, z1),
            v3(x1, y1, z1),
            v3(x0, y1, z1),
        ];
        let mut faces = vec![
            [b[0], b[2], b[1]],
            [b[0], b[3], b[2]],
            [t[0], t[1], t[2]],
            [t[0], t[2], t[3]],
        ];
        for i in 0..4 {
            let j = (i + 1) % 4;
            faces.push([b[i], b[j], t[j]]);
            faces.push([b[i], t[j], t[i]]);
        }
        feruscad_kernel::Mesh::from_places(&faces)
            .unwrap()
            .to_solid()
            .unwrap()
    };
    let block = span((0.0, 30.0), (0.0, 30.0), (0.0, 8.0));
    for (draft, gx, gy, want) in [
        (0.02, 0.30, 0.05, 0.362),
        (0.035, 0.27, 0.12, 0.409),
        (0.04, 0.27, 0.12, 0.425),
    ] {
        let a = drafted_pocket(5.0, 15.0, 10.0, 15.0, 4.0, 9.0, draft);
        let b = drafted_pocket(15.0 + gx, 25.0, 15.0 + gy, 25.0, 4.0, 9.0, draft);
        let s = without(&without(&block, &a), &b);
        assert_eq!(outcome(&part_width(&s)), Some(Warned), "draft {draft}");
        let told = at_least(&s, 0.5);
        assert_eq!(outcome(&told), Some(Failed), "{told}");
        let got = number(&told).unwrap();
        assert!(
            (got - want).abs() < 0.015,
            "draft {draft}: got {got}, expected ~{want}"
        );
    }
}

#[test]
fn thin_corner_strands_from_grazing_bores_warn_across_angles_and_tilts() {
    let bore_strand = |deg: f64, left: f64, bore_tilt_y: f64, cube_tilt_x: f64| -> Solid {
        let base = span((0.0, 20.0), (0.0, 20.0), (0.0, 20.0));
        let (sin, cos) = feruscad_trig::sin_cos_degrees(deg);
        let axis_raw = v3(-cos, sin, 0.0);
        let axis = Direction::new(if bore_tilt_y != 0.0 {
            let (ts, tc) = feruscad_trig::sin_cos_degrees(bore_tilt_y);
            v3(axis_raw.x * tc, axis_raw.y, -axis_raw.x * ts)
        } else {
            axis_raw
        })
        .unwrap();
        let center = v3(20.0 - (3.0 + left) * sin, 20.0 - (3.0 + left) * cos, 10.0);
        let tool = cylinder(
            3.0,
            40.0,
            RoundOptions {
                at: center,
                axis,
                centered: true,
                ..RoundOptions::default()
            },
        )
        .unwrap();
        let part = without(&base, &tool);
        if cube_tilt_x != 0.0 {
            let t = part.moved(Affine::turn_x(cube_tilt_x)).unwrap();
            let low = t.bounds().low.z;
            t.moved(Affine::shift(v3(0.0, 0.0, -low))).unwrap()
        } else {
            part
        }
    };
    for (deg, left, bore_ty, cube_tx, want) in [
        (74.0, 0.2, 0.0, 0.0, 0.179),
        (76.0, 0.2, 0.0, 0.0, 0.181),
        (80.0, 0.2, 0.0, 0.0, 0.185),
        (85.0, 0.2, 0.0, 0.0, 0.192),
        (85.0, 0.4, 0.0, 0.0, 0.380),
        (85.0, 0.4, 8.0, 0.0, 0.380),
    ] {
        let s = bore_strand(deg, left, bore_ty, cube_tx);
        assert_eq!(
            outcome(&part_width(&s)),
            Some(Warned),
            "deg={deg} left={left} bore_ty={bore_ty} cube_tx={cube_tx}"
        );
        let told = at_least(&s, 0.5);
        assert_eq!(outcome(&told), Some(Failed), "{told}");
        let got = number(&told).unwrap();
        assert!(
            (got - want).abs() < 0.02,
            "deg={deg} left={left} bore_ty={bore_ty} cube_tx={cube_tx}: got {got}, expected ~{want} ({told})"
        );
    }

    // grazing bores whose breakthrough angle is well below 8 deg (2 deg at deg=88, or ~5 deg
    // when tilted 8 deg around X at deg=85) produce a multi-mm feather edge that is even narrower
    // than the thicker end of the strand; both must warn and fail below the thicker end's width
    for (deg, left, bore_ty, cube_tx, cap) in
        [(85.0, 0.4, 0.0, 8.0, 0.18), (88.0, 0.4, 0.0, 0.0, 0.40)]
    {
        let s = bore_strand(deg, left, bore_ty, cube_tx);
        assert_eq!(
            outcome(&part_width(&s)),
            Some(Warned),
            "deg={deg} left={left} bore_ty={bore_ty} cube_tx={cube_tx}"
        );
        let told = at_least(&s, 0.5);
        assert_eq!(outcome(&told), Some(Failed), "{told}");
        let got = number(&told).unwrap();
        assert!(
            got > 0.0 && got < cap,
            "deg={deg} left={left} bore_ty={bore_ty} cube_tx={cube_tx}: got {got} ({told})"
        );
    }

    // 16-degree thin trapezoid rod (adjacent sides within 15 deg of opposite)
    let (s8, c8) = feruscad_trig::sin_cos_degrees(8.0);
    let len = 1.0;
    let trap = prism(
        &[
            (0.0, 0.0),
            (0.0, 0.38),
            (len * c8, 0.38 - len * s8),
            (len * c8, len * s8),
        ],
        10.0,
    );
    is_thin(&trap, 0.5, 0.38 * c8 / (1.0 + s8));
}

/// A lofted trapezoidal raised stroke of length 18 mm on a 20x20x4 mm plate (optionally sloping
/// by `slope_x` across x and `slope_y` along y across 20 mm)
fn varying_raised_stroke(
    height: f64,
    top: (f64, f64),
    foot: (f64, f64),
    slope_x: f64,
    slope_y: f64,
) -> Solid {
    let plate_z = |x: f64, y: f64| 4.0 + slope_x * (x - 10.0) / 10.0 + slope_y * (y - 10.0) / 10.0;
    let plate = {
        let b = [
            v3(0.0, 0.0, 0.0),
            v3(20.0, 0.0, 0.0),
            v3(20.0, 20.0, 0.0),
            v3(0.0, 20.0, 0.0),
        ];
        let t = [
            v3(0.0, 0.0, plate_z(0.0, 0.0)),
            v3(20.0, 0.0, plate_z(20.0, 0.0)),
            v3(20.0, 20.0, plate_z(20.0, 20.0)),
            v3(0.0, 20.0, plate_z(0.0, 20.0)),
        ];
        let mut faces = vec![
            [b[0], b[2], b[1]],
            [b[0], b[3], b[2]],
            [t[0], t[1], t[2]],
            [t[0], t[2], t[3]],
        ];
        for i in 0..4 {
            let j = (i + 1) % 4;
            faces.push([b[i], b[j], t[j]]);
            faces.push([b[i], t[j], t[i]]);
        }
        feruscad_kernel::Mesh::from_places(&faces)
            .unwrap()
            .to_solid()
            .unwrap()
    };
    let stroke = {
        // embed the foot slightly into the plate so the union stays watertight on sloped plates
        let embed = 0.05;
        let ring = |y: f64, fw: f64, tw: f64| {
            let z0 = plate_z(10.0, y);
            let z_bot = z0 - embed;
            let z_top = z0 + height;
            let fw_bot = fw + (fw - tw) * (embed / height);
            [
                v3(10.0 - 0.5 * fw_bot, y, z_bot),
                v3(10.0 + 0.5 * fw_bot, y, z_bot),
                v3(10.0 + 0.5 * tw, y, z_top),
                v3(10.0 - 0.5 * tw, y, z_top),
            ]
        };
        let p0 = ring(1.0, foot.0, top.0);
        let p1 = ring(19.0, foot.1, top.1);
        let mut faces = vec![
            [p0[0], p0[1], p0[2]],
            [p0[0], p0[2], p0[3]],
            [p1[0], p1[2], p1[1]],
            [p1[0], p1[3], p1[2]],
        ];
        for i in 0..4 {
            let j = (i + 1) % 4;
            faces.push([p0[i], p1[i], p1[j]]);
            faces.push([p0[i], p1[j], p0[j]]);
        }
        feruscad_kernel::Mesh::from_places(&faces)
            .unwrap()
            .to_solid()
            .unwrap()
    };
    joined(&plate, &stroke)
}

#[test]
fn varying_width_steep_and_tapered_raised_strokes_warn() {
    // low raised strokes widening past 0.5 mm along their length, on level and sloped plates
    for (label, h, top, foot, sx, sy) in [
        ("level 0.3->0.5", 0.2, (0.3, 0.5), (0.4, 0.6), 0.0, 0.0),
        ("level 0.3->0.9", 0.2, (0.3, 0.9), (0.4, 1.0), 0.0, 0.0),
        ("level 0.36->0.56", 0.2, (0.36, 0.56), (0.4, 0.6), 0.0, 0.0),
        ("sloped-x 0.3", 0.3, (0.3, 0.41), (0.4, 0.51), 0.2, 0.0),
        ("sloped-x 0.39", 0.39, (0.3, 0.41), (0.4, 0.51), 0.2, 0.0),
        ("sloped-x wide 0.18", 0.18, (0.3, 0.6), (0.4, 0.7), 0.2, 0.0),
        ("sloped-x wide 0.25", 0.25, (0.3, 0.6), (0.4, 0.7), 0.2, 0.0),
        ("sloped-y 0.3", 0.3, (0.3, 0.41), (0.4, 0.51), 0.0, 0.2),
        ("sloped-y 0.39", 0.39, (0.3, 0.41), (0.4, 0.51), 0.0, 0.2),
        ("sloped-y wide 0.18", 0.18, (0.3, 0.6), (0.4, 0.7), 0.0, 0.2),
        ("sloped-y wide 0.25", 0.25, (0.3, 0.6), (0.4, 0.7), 0.0, 0.2),
        ("sloped-y-rev 0.3", 0.3, (0.3, 0.41), (0.4, 0.51), 0.0, -0.2),
    ] {
        let s = varying_raised_stroke(h, top, foot, sx, sy);
        assert_eq!(outcome(&part_width(&s)), Some(Warned), "default {label}");
        assert_eq!(outcome(&at_least(&s, 0.5)), Some(Failed), "asked {label}");
    }

    // steep blunt strokes and steep sharp ridges that never reach an explicit least_width
    for (top, foot, height, asked) in [
        (0.2, 0.8, 0.6, 1.0),
        (0.4, 1.5, 0.8, 2.0),
        (0.2, 1.1, 0.8, 1.2),
        (0.001, 0.8, 0.6, 1.0),
    ] {
        let s = upright(&[
            (0.0, 0.0),
            (20.0, 0.0),
            (20.0, 4.0),
            (10.0 + 0.5 * foot, 4.0),
            (10.0 + 0.5 * top, 4.0 + height),
            (10.0 - 0.5 * top, 4.0 + height),
            (10.0 - 0.5 * foot, 4.0),
            (0.0, 4.0),
        ]);
        assert_eq!(
            outcome(&at_least(&s, asked)),
            Some(Failed),
            "steep blunt {top}/{foot}/{height} @ {asked}"
        );
    }

    // tapered raised strokes whose top narrows from 0.3 mm to 0.001 mm while standing on a
    // 0.4 mm foot must still catch their blunt section below 0.4 mm height (level and sloped)
    for (label, h, sx, sy) in [
        ("level 0.3", 0.3, 0.0, 0.0),
        ("level 0.39", 0.39, 0.0, 0.0),
        ("sloped-x 0.3", 0.3, 0.2, 0.0),
        ("sloped-y 0.3", 0.3, 0.0, 0.2),
    ] {
        let s = varying_raised_stroke(h, (0.3, 0.001), (0.4, 0.4), sx, sy);
        assert_eq!(outcome(&part_width(&s)), Some(Warned), "tapered {label}");
        assert_eq!(outcome(&at_least(&s, 0.5)), Some(Failed), "tapered {label}");
    }
}

#[test]
fn split_coplanar_acute_wedge_rod_warns() {
    // a 20 mm tall 14-degree wedge rod tapering to 0.43 mm at the top whose blunt side is
    // subdivided into 70 coplanar strips (more than 64 raw edges, only 3 merged 2D sides)
    let strips = 70usize;
    let half_angle = 7.0;
    let (s, c) = feruscad_trig::sin_cos_degrees(half_angle);
    let tan = s / c;
    let ring = |blunt_w: f64, z: f64| -> Vec<V3> {
        let depth = 0.5 * blunt_w / tan;
        let mut pts = Vec::with_capacity(strips + 2);
        pts.push(v3(0.0, 0.0, z));
        for i in 0..=strips {
            let t = i as f64 / strips as f64;
            pts.push(v3(depth, -0.5 * blunt_w + t * blunt_w, z));
        }
        pts
    };
    let bot = ring(1.2, 0.0);
    let top = ring(0.43, 20.0);
    let n = bot.len();
    let mut faces = Vec::new();
    for i in 1..n - 1 {
        faces.push([bot[0], bot[i + 1], bot[i]]);
        faces.push([top[0], top[i], top[i + 1]]);
    }
    for i in 0..n {
        let j = (i + 1) % n;
        faces.push([bot[i], bot[j], top[j]]);
        faces.push([bot[i], top[j], top[i]]);
    }
    let rod = feruscad_kernel::Mesh::from_places(&faces)
        .unwrap()
        .to_solid()
        .unwrap();
    assert_eq!(outcome(&part_width(&rod)), Some(Warned));
    assert_eq!(outcome(&at_least(&rod, 0.5)), Some(Failed));
}

#[test]
fn generated_low_drafted_and_tapered_strokes_match_level_cuts() {
    // deterministic generated sweep comparing end-to-end `narrowest` (including tip/rim
    // excusing) against an independent mid-height level cut across varied low, drafted, tapered,
    // and sloped-plate raised and hanging strokes
    let mut seed: u64 = 0x5EED_CAFE_1234_5678;
    let mut next_f64 = |lo: f64, hi: f64| {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let u = ((seed >> 11) as f64) / ((1u64 << 53) as f64);
        lo + (hi - lo) * u
    };
    for case in 0..24 {
        let height = next_f64(0.12, 0.85);
        let top0 = next_f64(0.15, 0.42);
        let top1 = if case % 4 == 0 {
            0.002
        } else {
            next_f64(top0, 0.85)
        };
        let foot0 = next_f64(top0 + 0.02, 0.95);
        let foot1 = next_f64(foot0, foot0 + 0.45);
        let slope_x = if case % 3 == 1 {
            next_f64(-0.2, 0.2)
        } else {
            0.0
        };
        let slope_y = if case % 3 == 2 {
            next_f64(-0.2, 0.2)
        } else {
            0.0
        };
        let asked = (foot0 + 0.15).max(0.5);
        let mut s = varying_raised_stroke(height, (top0, top1), (foot0, foot1), slope_x, slope_y);
        let hanging = case % 5 == 0;
        if hanging {
            s = s.moved(Affine::turn_x(180.0)).unwrap();
            let low = s.bounds().low.z;
            s = s.moved(Affine::shift(v3(0.0, 0.0, -low))).unwrap();
        }
        // independent check: mid-height width at the thin end (y = 1) is strictly below `asked`
        // and the air end is blunt (`top0 >= 0.15`), so `narrowest` must never silently pass
        let mid_expected = 0.5 * (top0 + foot0);
        assert!(mid_expected < asked - 0.05);
        let looked = narrowest(
            &s,
            Least {
                above: asked,
                on_bed: asked,
            },
        )
        .unwrap();
        assert!(
            looked.narrow.is_some() || looked.left_out.is_some(),
            "case {case} passed silently: h={height:.3} top=({top0:.3},{top1:.3}) foot=({foot0:.3},{foot1:.3}) slope=({slope_x:.3},{slope_y:.3}) hanging={hanging} asked={asked:.3}"
        );
    }
}

#[test]
fn diagonal_upright_webs_report_exact_width_across_z_turns() {
    for (height, width, asked) in [(0.15, 0.3, 0.5), (0.25, 0.35, 0.5), (0.8, 0.8, 1.2)] {
        let web = without(
            &span((0.0, 30.0), (0.0, 30.0), (0.0, 20.0)),
            &span((width, 3.0), (-5.0, 35.0), (12.0, 12.0 + height)),
        );
        let mut widths = Vec::new();
        for k in 0..8 {
            let deg = 22.5 * f64::from(k);
            let turned = web.moved(Affine::turn_z(deg)).unwrap();
            let looked = narrowest(
                &turned,
                Least {
                    above: asked,
                    on_bed: asked,
                },
            )
            .unwrap();
            let got = looked
                .narrow
                .unwrap_or_else(|| panic!("h={height} w={width} deg={deg} passed"))
                .stroke
                .size;
            assert!(
                (got - width).abs() < 0.002,
                "h={height} w={width} deg={deg}: got {got}"
            );
            widths.push(got);
        }
        let spread = widths.iter().copied().fold(f64::NEG_INFINITY, f64::max)
            - widths.iter().copied().fold(f64::INFINITY, f64::min);
        assert!(
            spread < 0.001,
            "h={height} w={width}: Z-turn spread {spread}"
        );
    }
}

#[test]
fn rotated_thick_solids_and_concave_prisms_pass_in_air_and_on_a_base() {
    let concave_l = prism(
        &[
            (0.0, 0.0),
            (20.0, 0.0),
            (20.0, 8.0),
            (8.0, 8.0),
            (8.0, 20.0),
            (0.0, 20.0),
        ],
        10.0,
    );
    let concave_t = prism(
        &[
            (0.0, 12.0),
            (8.0, 12.0),
            (8.0, 0.0),
            (16.0, 0.0),
            (16.0, 12.0),
            (24.0, 12.0),
            (24.0, 20.0),
            (0.0, 20.0),
        ],
        10.0,
    );
    let concave_u = prism(
        &[
            (0.0, 0.0),
            (24.0, 0.0),
            (24.0, 20.0),
            (17.0, 20.0),
            (17.0, 7.0),
            (7.0, 7.0),
            (7.0, 20.0),
            (0.0, 20.0),
        ],
        10.0,
    );
    let hex = prism(
        &(0..6)
            .map(|k| {
                let (s, c) = feruscad_trig::sin_cos_degrees(60.0 * f64::from(k));
                (8.0 * c, 8.0 * s)
            })
            .collect::<Vec<_>>(),
        12.0,
    );
    for (name, shape, rx, ry, rz) in [
        (
            "cube_in_air",
            cube(20.0, 20.0, 20.0, ORIGIN),
            37.0,
            52.0,
            19.0,
        ),
        ("hex_in_air", hex, 41.0, 28.0, 73.0),
        ("concave_l", concave_l, 33.0, 48.0, 21.0),
        ("concave_t", concave_t, 54.0, 26.0, 65.0),
        ("concave_u", concave_u, 29.0, 61.0, 14.0),
    ] {
        let turned = shape
            .moved(
                Affine::turn_x(rx)
                    .then(Affine::turn_y(ry))
                    .then(Affine::turn_z(rz)),
            )
            .unwrap();
        let lifted = turned
            .moved(Affine::shift(v3(0.0, 0.0, 5.0 - turned.bounds().low.z)))
            .unwrap();
        for asked in [0.5, 1.2, 2.0] {
            assert_eq!(
                outcome(&at_least(&lifted, asked)),
                Some(Passed),
                "{name} failed at {asked}"
            );
        }
    }

    // thick cube rotated 45 deg around X and 45 deg around Y standing on a solid base
    let base = span((-25.0, 25.0), (-25.0, 25.0), (0.0, 20.0));
    let standing = joined(
        &base,
        &cube(20.0, 20.0, 20.0, ORIGIN)
            .moved(
                Affine::turn_x(45.0)
                    .then(Affine::turn_y(45.0))
                    .then(Affine::shift(v3(0.0, 0.0, 20.0))),
            )
            .unwrap(),
    );
    for asked in [0.5, 1.2, 2.0] {
        assert_eq!(
            outcome(&at_least(&standing, asked)),
            Some(Passed),
            "45/45 cube on base failed at {asked}"
        );
    }
}

#[test]
fn crowned_thin_bars_and_domed_pins_warn_while_arches_bevels_and_roofs_pass() {
    let crowned = |w: f64, h: f64, crown: f64| -> Solid {
        let (a, z) = (0.5 * w, 4.0);
        let mut outline = vec![(0.0, 0.0), (20.0, 0.0), (20.0, z), (10.0 + a, z)];
        if crown == 0.0 {
            outline.extend([(10.0 + a, z + h), (10.0 - a, z + h)]);
        } else {
            let r = (a * a + crown * crown) / (2.0 * crown);
            for k in 0..=12 {
                let x = a - w * f64::from(k) / 12.0;
                outline.push((10.0 + x, z + h - r + f64::sqrt(r * r - x * x)));
            }
        }
        outline.extend([(10.0 - a, z), (0.0, z)]);
        prism(&outline, 20.0).moved(Affine::turn_x(90.0)).unwrap()
    };

    for h in [0.2, 0.39] {
        for crown in [0.002, 0.02, 0.05] {
            for deg in [0.0, 37.0] {
                let s = crowned(0.4, h, crown).moved(Affine::turn_z(deg)).unwrap();
                assert_eq!(
                    outcome(&at_least(&s, 0.5)),
                    Some(Failed),
                    "crowned bar h={h} crown={crown} deg={deg} passed"
                );
            }
        }
    }

    // thin 0.3 mm domed pin on a solid plate
    let n = 16usize;
    let ring = |r: f64, z: f64| -> Vec<V3> {
        (0..n)
            .map(|k| {
                let (s, c) = feruscad_trig::sin_cos_degrees(360.0 * k as f64 / n as f64);
                v3(10.0 + r * c, 10.0 + r * s, z)
            })
            .collect()
    };
    let mut rings = vec![ring(0.15, 3.5), ring(0.15, 4.2)];
    for a in [20.0, 40.0, 60.0, 80.0] {
        let (s, c) = feruscad_trig::sin_cos_degrees(a);
        rings.push(ring(0.15 * c, 4.2 + 0.15 * s));
    }
    let mut faces = Vec::new();
    let (bot, top) = (&rings[0], &rings[rings.len() - 1]);
    for i in 1..n - 1 {
        faces.push([bot[0], bot[i + 1], bot[i]]);
        faces.push([top[0], top[i], top[i + 1]]);
    }
    for w in rings.windows(2) {
        for i in 0..n {
            let j = (i + 1) % n;
            faces.push([w[0][i], w[0][j], w[1][j]]);
            faces.push([w[0][i], w[1][j], w[1][i]]);
        }
    }
    let pin = feruscad_kernel::Mesh::from_places(&faces)
        .unwrap()
        .to_solid()
        .unwrap();
    let pinned = joined(&span((0.0, 20.0), (0.0, 20.0), (0.0, 4.0)), &pin);
    assert_eq!(outcome(&at_least(&pinned, 0.5)), Some(Failed));

    // thick arch, 45-degree bevel, and gable roof stay clean
    let arch = without(
        &span((0.0, 20.0), (0.0, 20.0), (0.0, 12.0)),
        &cylinder(
            4.0,
            30.0,
            RoundOptions {
                at: v3(10.0, 10.0, 4.0),
                axis: Direction::Y,
                centered: true,
                ..RoundOptions::default()
            },
        )
        .unwrap(),
    );
    let bevel = prism(
        &[
            (0.0, 0.0),
            (20.0, 0.0),
            (20.0, 6.0),
            (14.0, 12.0),
            (0.0, 12.0),
        ],
        20.0,
    )
    .moved(Affine::turn_x(90.0))
    .unwrap();
    let roof = prism(
        &[
            (0.0, 0.0),
            (20.0, 0.0),
            (20.0, 6.0),
            (10.0, 14.0),
            (0.0, 6.0),
        ],
        20.0,
    )
    .moved(Affine::turn_x(90.0))
    .unwrap();
    for (name, s) in [("arch", arch), ("bevel", bevel), ("roof", roof)] {
        assert_eq!(outcome(&at_least(&s, 0.5)), Some(Passed), "{name} failed");
    }
}

#[test]
fn random_cut_parts_keep_their_verdict_across_z_turns() {
    let next = |state: &mut u64, lo: f64, hi: f64| -> f64 {
        *state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let mut x = *state;
        x ^= x >> 33;
        x = x.wrapping_mul(0xff51afd7ed558ccd);
        x ^= x >> 33;
        lo + (hi - lo) * ((x >> 11) as f64 / (1u64 << 53) as f64)
    };
    let mut passed_parts = 0usize;
    let mut failed_parts = 0usize;
    for seed in [
        5000u64, 5001, 5002, 5003, 5004, 5005, 5007, 5011, 5015, 5019, 5023, 5031, 5247,
    ] {
        let mut state = seed;
        let mut s = span((0.0, 30.0), (0.0, 30.0), (0.0, 20.0));
        for _ in 0..3 {
            let at = v3(
                next(&mut state, 0.0, 30.0),
                next(&mut state, 0.0, 30.0),
                next(&mut state, 0.0, 20.0),
            );
            let tool = if next(&mut state, 0.0, 1.0) < 0.5 {
                cube(
                    next(&mut state, 3.0, 20.0),
                    next(&mut state, 3.0, 20.0),
                    next(&mut state, 3.0, 20.0),
                    ORIGIN,
                )
            } else {
                cylinder(
                    next(&mut state, 2.0, 7.0),
                    40.0,
                    RoundOptions {
                        centered: true,
                        ..RoundOptions::default()
                    },
                )
                .unwrap()
            };
            let t = tool
                .moved(
                    Affine::turn_x(next(&mut state, 0.0, 360.0))
                        .then(Affine::turn_y(next(&mut state, 0.0, 360.0)))
                        .then(Affine::shift(at)),
                )
                .unwrap();
            if let Ok(c) = s.cut(&t) {
                s = c;
            }
        }
        let mut first = None;
        for deg in [0.0, 19.0, 47.3, 90.0, 131.7, 217.5, 283.0, 341.2] {
            let turned = s.moved(Affine::turn_z(deg)).unwrap();
            let looked = narrowest(
                &turned,
                Least {
                    above: 0.5,
                    on_bed: 0.5,
                },
            )
            .unwrap();
            let verdict = (looked.narrow.is_some(), looked.left_out.is_some());
            if let Some(prev) = first {
                assert_eq!(
                    verdict, prev,
                    "seed {seed} flipped verdict at Z turn {deg}: {verdict:?} vs {prev:?}"
                );
            } else {
                first = Some(verdict);
            }
        }
        if first == Some((true, false)) {
            failed_parts += 1;
        } else if first == Some((false, false)) {
            passed_parts += 1;
        }
    }
    assert!(passed_parts > 0 && failed_parts > 0);
}

#[test]
fn rib_reach_flips_at_one_mm_and_scale_and_bed_limits_hold() {
    // a thin wedge standing on a floor and arriving at >= least above flips cleanly once across
    // the 1.0 mm rib reach limit
    let wall = span((0.0, 10.0), (0.0, 20.0), (0.0, 10.0));
    let floor = span((0.0, 20.0), (0.0, 20.0), (0.0, 4.0));
    let wall_and_floor = joined(&wall, &floor);
    for (name, outline) in [
        (
            "upright_taper",
            vec![(9.85, 4.0), (10.15, 4.0), (10.45, 5.5), (9.55, 5.5)],
        ),
        (
            "leaning_taper",
            vec![(9.85, 4.0), (10.15, 4.0), (10.75, 5.5), (9.85, 5.5)],
        ),
        (
            "tall_dovetail",
            vec![(9.85, 4.0), (10.15, 4.0), (10.45, 7.0), (9.55, 7.0)],
        ),
    ] {
        for (reach, want) in [
            (0.95, Passed),
            (0.99, Passed),
            (1.01, Failed),
            (1.05, Failed),
        ] {
            let dove = prism(&outline, reach + 0.5)
                .moved(
                    Affine::turn_x(90.0)
                        .then(Affine::turn_z(90.0))
                        .then(Affine::shift(v3(9.5, 0.0, 0.0))),
                )
                .unwrap();
            let s = joined(&wall_and_floor, &dove);
            assert_eq!(
                outcome(&at_least(&s, 0.5)),
                Some(want),
                "{name} at reach={reach}"
            );
        }
    }

    // scaling both the part and `least_width` scales the reported width proportionally
    let web = without(
        &span((0.0, 30.0), (0.0, 30.0), (0.0, 20.0)),
        &span((0.35, 3.0), (-5.0, 35.0), (12.0, 12.6)),
    );
    for scale in [0.5, 1.0, 2.0, 4.0] {
        let scaled = web
            .moved(Affine::scale(scale, scale, scale, ORIGIN))
            .unwrap();
        let looked = narrowest(
            &scaled,
            Least {
                above: 0.5 * scale,
                on_bed: 0.5 * scale,
            },
        )
        .unwrap();
        let got = looked.narrow.unwrap().stroke.size / scale;
        assert!((got - 0.35).abs() < 1e-3, "scale={scale}: normalized {got}");
    }

    // `on_bed` below `above` keeps tracking strictly above the first layer
    let thin_foot = joined(
        &span((0.0, 0.35), (0.0, 20.0), (0.0, 0.2)),
        &span((0.0, 5.0), (0.0, 20.0), (0.2, 10.0)),
    );
    for on_bed in [0.0, 0.2] {
        let looked = narrowest(&thin_foot, Least { above: 0.5, on_bed }).unwrap();
        assert!(
            looked.narrow.is_none() && looked.left_out.is_none(),
            "on_bed={on_bed} should pass a 0.35 mm first-layer foot"
        );
    }
    let at_same = narrowest(
        &thin_foot,
        Least {
            above: 0.5,
            on_bed: 0.5,
        },
    )
    .unwrap();
    assert!((at_same.narrow.unwrap().stroke.size - 0.35).abs() < 1e-3);
}

#[test]
fn upright_triangular_blade_fails_consistently_across_z_turns() {
    let base = cube(150.0, 15.0, 4.0, v3(65.0, 0.0, 2.0));
    let tri = prism(&[(0.0, 0.0), (60.0, -0.55), (60.0, 0.55)], 10.0);
    let part = joined(&base, &tri);
    let mut widths = Vec::new();
    for deg in [0.0, 15.0, 41.0, 73.5, 90.0, 137.0, 221.0, 311.0] {
        let turned = part.moved(Affine::turn_z(deg)).unwrap();
        let told = at_least(&turned, 0.5);
        assert_eq!(outcome(&told), Some(Failed), "deg={deg}: {told}");
        let w = number(&told).unwrap();
        assert!(w < 0.5, "deg={deg}: w={w}");
        widths.push(w);
    }
    let spread = widths.iter().copied().fold(f64::NEG_INFINITY, f64::max)
        - widths.iter().copied().fold(f64::INFINITY, f64::min);
    assert!(
        spread < 0.01,
        "Z-turn width spread {spread} across {widths:?}"
    );
}

#[test]
fn large_least_width_block_fails_at_every_z_turn_without_search_cap() {
    let block = span((0.0, 70.0), (0.0, 70.0), (0.0, 10.0));
    for deg in [0.0, 15.0, 41.0, 45.0, 90.0] {
        let turned = block.moved(Affine::turn_z(deg)).unwrap();
        let told = at_least(&turned, 80.0);
        assert_eq!(outcome(&told), Some(Failed), "deg={deg}: {told}");
        let got = number(&told).unwrap();
        assert!(
            (got - 70.0).abs() < 0.05,
            "deg={deg}: expected ~70 mm, got {got}"
        );
    }
}

#[test]
fn low_trapezoid_with_any_flat_top_fails_across_z_turns_while_sharp_ridge_passes() {
    let trap = |top: f64| {
        upright(&[
            (0.0, 0.0),
            (20.0, 0.0),
            (20.0, 4.0),
            (10.2, 4.0),
            (10.0 + 0.5 * top, 4.3),
            (10.0 - 0.5 * top, 4.3),
            (9.8, 4.0),
            (0.0, 4.0),
        ])
    };
    for top in [0.01, 0.038, 0.042] {
        let s = trap(top);
        for deg in [0.0, 29.0, 41.0, 90.0] {
            let turned = s.moved(Affine::turn_z(deg)).unwrap();
            let told = at_least(&turned, 0.5);
            assert_eq!(
                outcome(&told),
                Some(Failed),
                "top={top} deg={deg} should fail: {told}"
            );
        }
    }
    let sharp = upright(&[
        (0.0, 0.0),
        (20.0, 0.0),
        (20.0, 4.0),
        (10.2, 4.0),
        (10.0, 4.3),
        (9.8, 4.0),
        (0.0, 4.0),
    ]);
    for deg in [0.0, 29.0, 41.0, 90.0] {
        let turned = sharp.moved(Affine::turn_z(deg)).unwrap();
        assert_eq!(
            outcome(&at_least(&turned, 0.5)),
            Some(Passed),
            "sharp ridge deg={deg} should pass"
        );
    }
}
