//! Holes that get another size or place, and what they may never run into

use std::f64::consts::PI;

use bloodcad_kernel::{
    Affine, Direction, DrillHead, DrillOptions, EditError, FaceName, Feature, FeatureKind, HoleEnd,
    Loop, ORIGIN, Profile, RingOptions, RoundOptions, ShapeErrorKind, Solid, Surface, Tolerance,
    V3, cone, cylinder, revolve, sphere, torus, v2, v3,
};

use super::parts::{
    STANDARD, any, assert_gains, assert_same_part, both_ways, cube, drilled, holed, nearest, only,
    pin, rod, rounded, smooth_faces, with, without,
};
use crate::support::assert_near;

/// Half of the tangent of a drill with a tip of 118 degrees: its radius over the height of the tip
const SLOPE: f64 = 1.664_279_482_350_517_7;

fn only_holes(s: &Solid) -> Vec<Feature> {
    let t = s.topology().unwrap();
    let all = t.features();
    let is_hole = |f: &&Feature| matches!(f.kind(), FeatureKind::Hole { .. });
    all.iter().filter(is_hole).cloned().collect()
}

/// A block with a hole of some kind and radius at some place
fn hole_of(kind: usize, r: f64, x: f64) -> Solid {
    let block = cube([60.0, 40.0, 20.0], [0.0; 3]);
    let at = v3(x, 20.0, 20.0);
    let shaft = pin(r, 12.0, [x, 20.0, 10.0]);
    match kind {
        0 => {
            let head = DrillHead::Countersink {
                radius: 6.0,
                degrees: 90.0,
            };
            drilled(&block, at, r, None, head)
        }
        1 => {
            let head = DrillHead::Counterbore {
                radius: 6.0,
                depth: 4.0,
            };
            drilled(&block, at, r, None, head)
        }
        2 => drilled(&block, at, r, Some(9.0), DrillHead::Plain),
        3 => {
            let at = v3(x, 20.0, 10.0 - r / SLOPE);
            let options = RoundOptions {
                at,
                ..RoundOptions::default()
            };
            let tip = cone(0.0, r, r / SLOPE, options).unwrap();
            without(&block, &with(&shaft, &tip))
        }
        _ => {
            let options = RingOptions {
                at: v3(x, 20.0, 10.0),
                ..RingOptions::default()
            };
            without(&block, &with(&shaft, &sphere(r, options).unwrap()))
        }
    }
}

#[test]
fn holes_with_a_head_or_a_shaped_floor_keep_both_at_another_diameter_and_place() {
    for kind in 0..5 {
        for part in both_ways(hole_of(kind, 3.0, 20.0)) {
            let hole = only(&part, &any().holes());
            let wider = part.resize_feature(&hole, 8.0);
            assert_same_part(&format!("wider {kind}"), wider, &hole_of(kind, 4.0, 20.0));
            let less = part.resize_feature(&hole, 4.0);
            assert_same_part(&format!("narrower {kind}"), less, &hole_of(kind, 2.0, 20.0));
            let moved = part.move_feature(&hole, v3(13.0, 0.0, 0.0));
            assert_same_part(&format!("moved {kind}"), moved, &hole_of(kind, 3.0, 33.0));
        }
    }
}

fn along_x() -> Direction {
    Direction::X
}

#[test]
fn a_hole_in_a_round_or_crossed_wall_gets_another_size_and_place() {
    let tube = without(
        &pin(15.0, 40.0, [0.0; 3]),
        &pin(11.0, 60.0, [0.0, 0.0, -10.0]),
    );
    let cube = cube([40.0; 3], [0.0; 3]);
    let block = without(&cube, &pin(9.0, 60.0, [20.0, 20.0, -10.0]));
    // the drill starts in the bore of the tube, so it goes through one wall only
    let one = |r: f64, z: f64| without(&tube, &rod(r, 30.0, [0.0, 0.0, z], along_x()));
    let both = |r: f64| without(&block, &rod(r, 60.0, [-10.0, 20.0, 20.0], along_x()));
    for r in [2.0, 3.5, 5.0] {
        for (made, want) in [(one(3.0, 20.0), one(r, 20.0)), (both(3.0), both(r))] {
            for part in both_ways(made) {
                // the bore parts one drill hole in two
                let mut done = part.clone();
                let t = part.topology().unwrap();
                let all = t.features();
                let holes = all.find(&any().holes().with_radius(3.0)).unwrap();
                assert!(!holes.as_slice().is_empty());
                for hole in holes.as_slice() {
                    let along = any().holes().along(along_x(), 1.0);
                    let now = nearest(&done, &along, hole.at());
                    done = done.resize_feature(&now, 2.0 * r).unwrap();
                }
                assert_same_part::<EditError>(&format!("{r}"), Ok(done), &want);
            }
        }
    }
    // a hole whose wall goes on into a bend cannot change alone, and must not take the bend along
    let options = RingOptions {
        at: v3(20.0, 30.0, 20.0),
        ..RingOptions::default()
    };
    let bend = torus(10.0, 3.0, options).unwrap();
    let bent = without(
        &cube,
        &with(&rod(3.0, 30.0, [10.0, 0.0, 20.0], Direction::Y), &bend),
    );
    let t = bent.topology().unwrap();
    for hole in t.features().iter() {
        if matches!(hole.kind(), FeatureKind::Hole { .. }) {
            assert!(bent.resize_feature(hole, 7.0).is_err());
            assert!(bent.move_feature(hole, v3(1.0, 0.0, 0.0)).is_err());
        }
    }
    let part = one(3.0, 20.0);
    let hole = only(&part, &any().holes().along(along_x(), 1.0));
    let moved = part.move_feature(&hole, v3(0.0, 0.0, 9.0));
    assert_same_part("moved", moved, &one(3.0, 29.0));
}

#[test]
fn an_edit_that_cannot_work_fails_and_tells_why() {
    let plate = holed(
        &cube([30.0, 20.0, 10.0], [0.0; 3]),
        v3(10.0, 10.0, 10.0),
        2.0,
    );
    let part = rounded(&plate, &[v3(30.0, 0.0, 5.0)], 2.0);
    let other = cube([5.0; 3], [0.0; 3]);
    let hole = only(&part, &any().holes());
    let round = only(&part, &any().rounds());
    let top = smooth_faces(&part, &[v3(20.0, 10.0, 10.0)]);
    let foreign = EditError::Shape(ShapeErrorKind::WrongSolid.into());
    let up = |z: f64| v3(0.0, 0.0, z);
    for (name, made, want) in [
        (
            "no size",
            part.resize_feature(&hole, 0.0),
            EditError::BadSize,
        ),
        (
            "not a number",
            part.resize_feature(&hole, f64::NAN),
            EditError::BadSize,
        ),
        (
            "a round has no diameter",
            part.resize_feature(&round, 6.0),
            EditError::OtherKind,
        ),
        (
            "the same size",
            part.resize_feature(&hole, 4.0),
            EditError::Unchanged,
        ),
        ("another part", other.resize_feature(&hole, 3.0), foreign),
        (
            "nowhere",
            part.move_feature(&hole, ORIGIN),
            EditError::BadSize,
        ),
        (
            "not a place",
            part.move_feature(&hole, up(f64::NAN)),
            EditError::BadSize,
        ),
        (
            "a round has no place",
            part.move_feature(&round, up(1.0)),
            EditError::OtherKind,
        ),
        (
            "along itself",
            part.move_feature(&hole, up(2.0)),
            EditError::Unchanged,
        ),
        ("no way", part.push_faces(&top, 0.0), EditError::BadSize),
        (
            "no number",
            part.push_faces(&top, f64::NAN),
            EditError::BadSize,
        ),
        ("another part", other.push_faces(&top, 1.0), foreign),
    ] {
        assert_eq!(made.map(|s| s.volume()), Err(want), "{name}");
    }
    for (name, made) in [
        ("over the edge", part.resize_feature(&hole, 30.0)),
        (
            "out of the part",
            part.move_feature(&hole, v3(0.0, 9.5, 0.0)),
        ),
    ] {
        assert!(
            matches!(made, Err(EditError::MeetsOther(_))),
            "{name}: {made:?}"
        );
    }
    let through = part.push_faces(&top, -10.0);
    assert!(
        matches!(through, Err(EditError::TooLarge(_))),
        "{through:?}"
    );
    let (far, near) = (28.0 + 2.0_f64.sqrt(), 2.0 - 2.0_f64.sqrt());
    let bend = smooth_faces(&part, &[v3(far, near, 5.0)]);
    let why = part.push_faces(&bend, 1.0);
    assert!(matches!(why, Err(EditError::Parted(_))), "{why:?}");
    let ball = sphere(5.0, RingOptions::default()).unwrap();
    let skin = smooth_faces(&ball, &[v3(0.0, 0.0, 5.0)]);
    let why = ball.push_faces(&skin, 1.0);
    assert!(matches!(why, Err(EditError::NotFlat(_))), "{why:?}");
}

/// A block with a hole along z from the top, given by its wall, its head and its floor, as radii and
/// heights from the bottom up
fn turned_hole(rows: &[[f64; 2]]) -> Solid {
    let mut outline = Vec::new();
    if rows[0][0] > 0.0 {
        outline.push(v2(0.0, rows[0][1]));
    }
    outline.extend(rows.iter().map(|&[r, z]| v2(r, z)));
    outline.push(v2(rows[rows.len() - 1][0], 22.0));
    outline.push(v2(0.0, 22.0));
    let outline = Profile::new(Loop::polygon(&outline).unwrap()).unwrap();
    let tool = revolve(&outline, 360.0, STANDARD).unwrap();
    let place = Affine::shift(v3(20.0, 20.0, 0.0));
    without(
        &cube([60.0, 40.0, 20.0], [0.0; 3]),
        &tool.moved(place).unwrap(),
    )
}

#[test]
fn a_hole_never_swallows_another_one() {
    let plate = cube([40.0, 30.0, 10.0], [0.0; 3]);
    let first = v3(12.0, 15.0, 10.0);
    let two = |r: f64, x: f64| holed(&holed(&plate, first, r), v3(x, 15.0, 10.0), 1.0);
    for part in both_ways(two(2.0, 17.0)) {
        let hole = nearest(&part, &any().holes(), first);
        // one that takes the other in, and one that only cuts into its wall
        for wide in [16.0, 10.0] {
            let made = part.resize_feature(&hole, wide);
            assert!(
                matches!(made, Err(EditError::MeetsOther(_))),
                "{wide}: {made:?}"
            );
        }
        let wide = part.resize_feature(&hole, 7.0).unwrap();
        assert_near(wide.volume(), 12000.0 - 10.0 * PI * (3.5 * 3.5 + 1.0), 2.0);
    }
    for part in both_ways(two(3.0, 18.0)) {
        let hole = nearest(&part, &any().holes(), first);
        for by in [4.5, 2.5, 9.0] {
            let made = part.move_feature(&hole, v3(by, 0.0, 0.0));
            assert!(
                matches!(made, Err(EditError::MeetsOther(_))),
                "{by}: {made:?}"
            );
        }
        // over it to the free side
        let over = part.move_feature(&hole, v3(12.0, 0.0, 0.0)).unwrap();
        assert_gains(&over, &part, 0.0, 1e-3);
    }
}

#[test]
fn a_drill_point_stays_when_the_wall_or_the_mouth_above_it_changes() {
    let tip = 10.0 - 3.0 / SLOPE;
    let headed = turned_hole(&[[0.0, tip], [3.0, 10.0], [3.0, 17.0], [6.0, 20.0]]);
    let head = PI * (36.0 + 18.0 + 9.0);
    for part in both_ways(headed) {
        let t = part.topology().unwrap();
        let walls = t.faces().iter();
        let wall: Vec<_> = walls
            .filter(|f| matches!(f.surface(), Surface::Cylinder { .. }))
            .flat_map(|f| f.triangles().iter().copied())
            .collect();
        let wall = part.choose_faces(&wall).unwrap();
        let wider = part.push_faces(&wall, -1.0).unwrap();
        let at = v3(20.0, 20.0, tip);
        assert!(wider.points().iter().any(|&p| (p - at).len() < 1e-4));
        // the wall got shorter by what the tip needs, and the countersink kept its size
        let gone = PI * 64.0 / SLOPE / 3.0
            + PI * 16.0 * (17.0 - tip - 4.0 / SLOPE)
            + PI * (49.0 + 28.0 + 16.0);
        assert_near(48000.0 - wider.volume(), gone, 0.01 * gone);
        let hole = only(&part, &any().holes());
        let sharp = part
            .change_edge(&hole, bloodcad_kernel::EdgeFinish::Sharp)
            .unwrap();
        assert_gains(&sharp, &part, head - 27.0 * PI, 0.01 * head);
        let left = only(&sharp, &any().holes()).kind();
        let is_plain = matches!(
            left,
            FeatureKind::Hole {
                mouth: HoleEnd::Open,
                floor: HoleEnd::Pointed { .. },
                ..
            }
        );
        assert!(is_plain, "{left}");
    }
}

#[test]
fn only_the_mouth_of_a_hole_with_two_countersinks_changes() {
    let part = turned_hole(&[
        [5.0, -1.0],
        [5.0, 0.0],
        [3.0, 2.0],
        [3.0, 17.0],
        [6.0, 20.0],
    ]);
    let hole = only(&part, &any().holes());
    let sharp = part
        .change_edge(&hole, bloodcad_kernel::EdgeFinish::Sharp)
        .unwrap();
    let low = 2.0 / 3.0 * PI * (25.0 + 15.0 + 9.0) - 18.0 * PI;
    let high = 36.0 * PI;
    let gain = sharp.volume() - part.volume();
    assert!(
        (gain - low).abs() < 0.01 * low || (gain - high).abs() < 0.01 * high,
        "{gain}"
    );
    let left = only(&sharp, &any().holes()).kind();
    let has_one = matches!(
        left,
        FeatureKind::Hole {
            mouth: HoleEnd::Countersink { .. },
            floor: HoleEnd::Open,
            ..
        }
    );
    assert!(has_one, "{left}");
}

#[test]
fn a_blind_hole_needs_a_wall_all_around_at_its_new_place() {
    let step = without(
        &cube([60.0, 40.0, 20.0], [0.0; 3]),
        &cube([40.0, 60.0, 20.0], [35.0, -10.0, 14.0]),
    );
    for depth in [5.0, 5.2, 5.5, 6.0, 8.0] {
        let whole = drilled(
            &step,
            v3(12.0, 20.0, 20.0),
            2.5,
            Some(depth),
            DrillHead::Plain,
        );
        for part in both_ways(whole) {
            let hole = only(&part, &any().holes());
            assert!(part.move_feature(&hole, v3(33.0, 0.0, 0.0)).is_err());
            let moved = part.move_feature(&hole, v3(8.0, 4.0, 0.0)).unwrap();
            assert_gains(&moved, &part, 0.0, 1e-3);
        }
    }
    let options = RoundOptions {
        axis: along_x(),
        tolerance: Tolerance::new(0.01, 6.0).unwrap(),
        ..RoundOptions::default()
    };
    let bar = cylinder(10.0, 60.0, options).unwrap();
    for part in both_ways(without(&bar, &pin(1.0, 20.0, [30.0, 0.0, 7.0]))) {
        let hole = only(&part, &any().holes());
        for by in [8.0, 8.9] {
            assert!(part.move_feature(&hole, v3(0.0, by, 0.0)).is_err());
        }
        let moved = part.move_feature(&hole, v3(9.0, 3.0, 0.0)).unwrap();
        assert_gains(&moved, &part, 0.0, 2.0);
    }
}

#[test]
fn a_side_hole_of_a_tube_never_comes_out_of_its_other_side() {
    let bar = rod(10.0, 60.0, [0.0; 3], along_x());
    let bored = without(&bar, &rod(6.0, 30.0, [-5.0, 0.0, 0.0], along_x()));
    let part = without(&bored, &pin(1.5, 20.0, [12.0, 0.0, 0.0]));
    let oil = only(&part, &any().holes().with_radius(1.5));
    let moved = |by: V3| part.move_feature(&oil, by);
    let why = moved(v3(25.0, 0.0, 0.0));
    assert!(matches!(why, Err(EditError::MeetsOther(_))), "{why:?}");
    for by in [7.6, 8.0] {
        assert!(moved(v3(0.0, by, 0.0)).is_err());
    }
    assert_gains(&moved(v3(5.0, 0.0, 0.0)).unwrap(), &part, 0.0, 0.5);
}

#[test]
fn a_hole_that_runs_past_a_pocket_never_loses_its_far_part() {
    let plain = without(
        &cube([60.0, 40.0, 18.0], [0.0; 3]),
        &cube([8.0, 20.0, 12.0], [32.0, 10.0, 6.0]),
    );
    let with_hole_at = |z: f64, r: f64| without(&plain, &rod(r, 70.0, [-5.0, 20.0, z], along_x()));
    // half of the hole runs in the floor of the pocket
    for part in both_ways(with_hole_at(6.0, 1.25)) {
        let hole = only(&part, &any().holes());
        for by in [0.5, 1.7, 4.0] {
            let up = part.move_feature(&hole, v3(0.0, 0.0, by));
            assert!(matches!(up, Err(EditError::MeetsOther(_))), "{by}: {up:?}");
        }
        let under = part.move_feature(&hole, v3(0.0, 0.0, -2.0));
        assert_same_part("under the pocket", under, &with_hole_at(4.0, 1.25));
    }
}

#[test]
fn one_drill_through_two_walls_leaves_two_holes_that_change_on_their_own() {
    let bracket = |r: [f64; 2]| {
        let block = cube([40.0, 20.0, 20.0], [0.0; 3]);
        let u = without(&block, &cube([28.0, 20.0, 16.0], [6.0, 0.0, 4.0]));
        let axle = |r: f64, x: f64| rod(r, 20.0, [x, 10.0, 12.0], along_x());
        without(&without(&u, &axle(r[0], -10.0)), &axle(r[1], 30.0))
    };
    let u = without(
        &cube([40.0, 20.0, 20.0], [0.0; 3]),
        &cube([28.0, 20.0, 16.0], [6.0, 0.0, 4.0]),
    );
    let drill = rod(2.0, 60.0, [-10.0, 10.0, 12.0], along_x());
    let part = without(&u, &drill.named("axle").unwrap());
    let axle = FaceName::feature("axle");
    for (x, r) in [(0.0, [3.0, 2.0]), (40.0, [2.0, 1.2])] {
        let hole = nearest(&part, &any().holes(), v3(x, 10.0, 12.0));
        let size = if x == 0.0 { r[0] } else { r[1] };
        let made = part.resize_feature(&hole, 2.0 * size).unwrap();
        assert_same_part("bracket", Ok::<_, EditError>(made.clone()), &bracket(r));
        // both walls still go by the name of the drill
        let named = made.choose_named(&axle).unwrap();
        let walls: usize = only_holes(&made).iter().map(|h| h.triangles().len()).sum();
        assert_eq!(named.triangles_on(&made).unwrap().len(), walls);
        // and the other one can change as well
        let other = nearest(&made, &any().holes(), v3(40.0 - x, 10.0, 12.0));
        let both = made.resize_feature(&other, 2.0 * size).unwrap();
        assert_same_part("both", Ok::<_, EditError>(both), &bracket([size; 2]));
    }
}

#[test]
fn a_head_never_goes_away_with_a_hole_that_gets_as_wide() {
    let plate = cube([40.0, 40.0, 10.0], [0.0; 3]);
    let tube = without(
        &rod(15.0, 40.0, [0.0; 3], Direction::Z),
        &rod(10.0, 60.0, [0.0, 0.0, -10.0], Direction::Z),
    );
    let heads = [
        DrillHead::Counterbore {
            radius: 4.0,
            depth: 2.0,
        },
        DrillHead::Countersink {
            radius: 4.0,
            degrees: 90.0,
        },
    ];
    for head in heads {
        let on_plate = DrillOptions {
            head,
            ..DrillOptions::through(v3(20.0, 20.0, 10.0), Direction::Z.reversed(), 2.0)
        };
        let on_tube = DrillOptions {
            head,
            ..DrillOptions::through(v3(15.0, 0.0, 20.0), along_x().reversed(), 2.0)
        };
        for (solid, options) in [(&plate, on_plate), (&tube, on_tube)] {
            let part = solid.drill(&options).unwrap();
            let hole = nearest(&part, &any().holes().with_radius(2.0), options.at);
            for diameter in [7.999_99, 8.0, 9.0] {
                let refused = part.resize_feature(&hole, diameter).map(|s| s.volume());
                assert!(
                    matches!(refused, Err(EditError::TooLarge(_))),
                    "{head:?} to {diameter}: {refused:?}"
                );
            }
            let wider = part.resize_feature(&hole, 6.0).unwrap();
            let kind = nearest(&wider, &any().holes().with_radius(3.0), options.at).kind();
            let FeatureKind::Hole { mouth, .. } = kind else {
                panic!("{kind:?}");
            };
            assert_ne!(mouth, HoleEnd::Open, "{head:?}");
        }
    }
}

#[test]
fn a_head_goes_along_a_round_wall_that_falls_away_below_it() {
    let tube = without(
        &rod(50.0, 40.0, [0.0; 3], Direction::Z),
        &rod(40.0, 60.0, [0.0, 0.0, -10.0], Direction::Z),
    );
    let head = DrillHead::Countersink {
        radius: 5.0,
        degrees: 60.0,
    };
    let options = DrillOptions {
        head,
        // through this side of the tube only
        depth: Some(25.0),
        ..DrillOptions::through(v3(50.0, 0.0, 20.0), along_x().reversed(), 2.0)
    };
    let part = tube.drill(&options).unwrap();
    let hole = nearest(&part, &any().holes().with_radius(2.0), options.at);
    let mouth = hole.at();
    for by in [15.0, 16.0, 18.0] {
        let moved = part.move_feature(&hole, v3(0.0, by, 0.0)).unwrap();
        // the same tool at the new place takes the same from the tube
        let again = DrillOptions {
            at: mouth + v3(0.0, by, 0.0),
            ..options
        };
        let want = tube.drill(&again).unwrap();
        assert_near(moved.volume(), want.volume(), 0.5);
        assert_eq!(moved.euler(), part.euler());
    }
}

#[test]
fn a_blind_hole_moves_down_as_far_as_there_is_material() {
    let block = cube([60.0, 40.0, 20.0], [0.0; 3]);
    let down = |s: &Solid, by: f64| s.move_feature(&only_holes(s)[0], v3(0.0, 0.0, -by));
    let part = drilled(
        &block,
        v3(30.0, 20.0, 20.0),
        3.0,
        Some(9.0),
        DrillHead::Plain,
    );
    let deep = down(&part, 10.5).unwrap();
    let FeatureKind::Hole { depth, .. } = only_holes(&deep)[0].kind() else {
        panic!("no hole");
    };
    assert_near(depth, 19.5, 1e-9);
    // it would come out of the lower face, or end in a hollow on its way
    let hollow = cube([10.0, 10.0, 4.0], [25.0, 15.0, 3.0]);
    let hollowed = without(&part, &hollow);
    for (name, made, height) in [
        ("through the plate", down(&part, 13.0), 0.0..=0.0),
        ("into a hollow", down(&hollowed, 6.0), 5.0..=7.0),
    ] {
        let Err(EditError::RunsInto(p)) = made else {
            panic!("{name}: {made:?}");
        };
        let far = (p - v3(30.0, 20.0, p.z)).len();
        assert!(far < 3.001 && height.contains(&p.z), "{name}: {p:?}");
    }
}
