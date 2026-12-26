//! The bounds on which every proof rests, against many places inside of the play

use std::f64::consts::PI;
use std::sync::Arc;

use feruscad_kernel::{Affine, Axis as Line, PartMove, PartPath, PartTrack, V3, v3};
use feruscad_units::{Angle, Length};

use super::check::{DriveRange, Open, Scene};
use super::envelope::PlayEnvelope;
use super::evidence::{OffCenterPose, PlayEvidence};
use super::offset::{Offset, lean, swing, turn_of, unit};
use super::reach::{farthest, place_at, swept_lever};
use super::source::{BearingPlay, LoadDisplacement, PlaySource, ShaftClearance};
use crate::place::{Axis, Direction};
use crate::point::Point3;

fn mm(x: f64) -> Length {
    Length::mm(x)
}

fn degrees(x: f64) -> Angle {
    Angle::degrees(x)
}

/// An axis that is along no axis of the world and does not go through its origin
fn slanted() -> Axis {
    Axis {
        through: Point3::new(mm(3.0), mm(-4.0), mm(5.0)),
        direction: Direction::toward((mm(1.0), mm(2.0), mm(-0.5))).unwrap(),
    }
}

fn sources() -> Vec<PlaySource> {
    let bearing = BearingPlay::new(slanted(), mm(0.3))
        .and_then(|b| b.with_axial(mm(0.2)))
        .and_then(|b| b.with_tilt(degrees(3.0)))
        .unwrap();
    let shaft = ShaftClearance::radial_gap(slanted(), mm(0.25)).unwrap();
    let least = (mm(-0.1), mm(0.0), mm(-0.4));
    let load = LoadDisplacement::between(least, (mm(0.3), mm(0.2), mm(0.0))).unwrap();
    let turned = load
        .with_turn(slanted(), degrees(-1.0), degrees(2.5))
        .unwrap();
    let sags = LoadDisplacement::toward((mm(0.1), mm(0.0), mm(-0.5))).unwrap();
    vec![
        bearing.into(),
        shaft.into(),
        shaft.over(mm(8.0)).unwrap().into(),
        shaft.with_tilt(degrees(2.0)).unwrap().into(),
        load.into(),
        turned.into(),
        sags.into(),
    ]
}

/// The corners of a box, which are the farthest points of what it holds
fn corners() -> Vec<V3> {
    let ends = [v3(-20.0, -3.0, -6.0), v3(15.0, 9.0, 30.0)];
    (0..8usize)
        .map(|k| v3(ends[k & 1].x, ends[(k >> 1) & 1].y, ends[(k >> 2) & 1].z))
        .collect()
}

/// Evenly spread directions
fn ways() -> impl Iterator<Item = V3> {
    (0..200).map(|k| {
        let z = 1.0 - (f64::from(k) + 0.5) / 100.0;
        let (s, c) = feruscad_kernel::trig::sin_cos(f64::from(k) * 2.4);
        let wide = (1.0 - z * z).sqrt();
        v3(wide * c, wide * s, z)
    })
}

#[test]
fn no_place_of_a_play_moves_a_point_by_more_than_its_bound() {
    for source in sources() {
        let most = |p: V3| source.most_shift(source.lever(p));
        let mut nearest = 0.0f64;
        for p in corners() {
            let aimed = ways().map(|way| source.toward(p, way));
            for pose in aimed.chain(source.extremes()) {
                let shift = (pose.point(p) - p).len();
                assert!(shift <= most(p) + 1e-9, "{source}: {shift} > {}", most(p));
                nearest = nearest.max(shift / most(p));
            }
        }
        // a bound that no place comes near would refuse what holds
        assert!(nearest > 0.75, "{source}: {nearest}");
    }
}

#[test]
fn a_part_that_is_aimed_somewhere_gets_farther_than_in_any_single_extreme() {
    for source in sources() {
        for p in corners() {
            for way in ways().step_by(7) {
                let far = |pose: Affine| (pose.point(p) - p).dot(way);
                let aimed = far(source.toward(p, way));
                let single = source.extremes().into_iter().map(far).fold(0.0, f64::max);
                // aim is taken to the first order, and a tilt of 3 degrees bends the way a little
                assert!(aimed >= single - 0.06, "{source}: {aimed} < {single}");
            }
        }
    }
}

#[test]
fn a_shaft_in_its_bore_never_leaves_it_at_either_end() {
    let shaft = ShaftClearance::radial_gap(slanted(), mm(0.25))
        .and_then(|s| s.over(mm(8.0)))
        .unwrap();
    let axis = slanted();
    let along: V3 = axis.direction.0.vector();
    let source = PlaySource::from(shaft);
    for way in ways() {
        for p in corners() {
            let pose = source.toward(p, way);
            let [low, high] = [-1.0, 1.0].map(|side| {
                // where the axis of the shaft goes through the end of the bore
                let through = pose.point(axis.through.into());
                let leans = pose.vector(along);
                let end = V3::from(axis.through) + along * (4.0 * side);
                let at = through + leans * ((end - through).dot(along) / leans.dot(along));
                (at - end).len()
            });
            assert!(low <= 0.25 + 1e-9 && high <= 0.25 + 1e-9, "{low} {high}");
        }
    }
    assert!((shaft.tilt().in_degrees() - 3.576_334).abs() < 1e-6);
}

#[test]
fn a_lean_goes_to_the_side_that_it_was_asked_for() {
    let axis = Axis::from(Direction::Z);
    let tip = lean(axis, v3(1.0, 0.0, 0.0), 2.0).point(v3(0.0, 0.0, 10.0));
    assert!(
        tip.x > 0.34 && tip.y.abs() < 1e-12 && tip.z < 10.0,
        "{tip:?}"
    );
    assert!((tip - v3(0.0, 0.0, 10.0)).len() - swing(10.0, 2.0) < 1e-12);
    let (way, degrees) = turn_of(lean(axis, v3(1.0, 0.0, 0.0), 2.0)).unwrap();
    assert!((way.vector() - v3(0.0, 1.0, 0.0)).len() < 1e-9 && (degrees - 2.0).abs() < 1e-9);
    assert!(turn_of(Affine::shift(v3(1.0, 2.0, 3.0))).is_none());
    assert_eq!(unit(v3(0.0, 0.0, 1e-15)), v3(0.0, 0.0, 0.0));
}

#[test]
fn the_longest_lever_over_a_range_is_never_too_short() {
    let around = Line {
        through: v3(10.0, 0.0, 0.0),
        direction: feruscad_kernel::Direction::Z,
    };
    let turns = PartMove::Turn { around, ratio: 3.0 };
    let slides = PartMove::Slide {
        along: feruscad_kernel::Direction::X,
        ratio: 0.2,
    };
    let range = [-30.0, 200.0];
    let place = |value: f64| {
        let turn = Affine::turn(value * 1.5, around);
        turn.then(Affine::shift(v3(
            0.0,
            10.0 * feruscad_kernel::trig::sin(value * PI / 90.0),
            0.0,
        )))
    };
    let bounds = feruscad_kernel::block(
        v3(35.0, 12.0, 36.0),
        feruscad_kernel::BoxPosition::Center(v3(-2.5, 3.0, 12.0)),
    )
    .unwrap()
    .bounds();
    let path = PartPath::new(range[0], range[1], bounds, place).unwrap();
    let tracks = [
        PartTrack::Moves(vec![turns, slides]),
        PartTrack::Moves(vec![slides, turns]),
        PartTrack::Path(path),
    ];
    let points = corners();
    for source in sources() {
        for track in &tracks {
            let bound = swept_lever(&source, &points, track, Some(range)).unwrap();
            let mut seen = 0.0f64;
            for k in 0..=5000 {
                let value = range[0] + (range[1] - range[0]) * f64::from(k) / 5000.0;
                let at = place_at(track, value).unwrap();
                seen = seen.max(farthest(&points, |p| source.lever(at.point(p))));
            }
            assert!(bound >= seen - 1e-9, "{source}: {bound} < {seen}");
            // a lever that is much too long would refuse what holds
            let [most, needed] = [bound, seen].map(|lever| source.most_shift(lever));
            assert!(most <= needed * 1.05, "{source}: {bound} > {seen}");
        }
    }
}

#[test]
fn a_motion_with_play_has_each_part_where_its_pose_says() {
    let solid = Arc::new(
        feruscad_kernel::block(
            v3(8.0, 3.0, 5.0),
            feruscad_kernel::BoxPosition::Center(v3(6.0, 1.0, -2.0)),
        )
        .unwrap(),
    );
    let around = Line {
        through: v3(1.0, 2.0, 0.0),
        direction: slanted().direction.0,
    };
    let turns = PartMove::Turn { around, ratio: 2.0 };
    let slides = PartMove::Slide {
        along: feruscad_kernel::Direction::Y,
        ratio: 0.3,
    };
    let ends = [0.0, 50.0];
    let path = PartPath::new(ends[0], ends[1], solid.bounds(), |x| {
        Affine::turn(x, around)
    })
    .unwrap();
    let drive = DriveRange {
        ends,
        counted: |x| Length::mm(x).into(),
    };
    let play = [PlayEnvelope::new("one", sources()).unwrap()];
    let parts = vec![
        ("one", &solid, PartTrack::Moves(vec![turns, slides])),
        ("other", &solid, PartTrack::Path(path)),
    ];
    let scene = Scene::new(parts, Some(drive), Vec::new(), &play).unwrap();
    let off = |at: f64, tilt: f64| {
        Affine::turn(tilt, slanted().into()).then(Affine::shift(v3(at, 0.1, -0.2)))
    };
    let offset = Offset {
        before: off(0.3, 2.0),
        after: off(-0.4, -3.0),
    };
    let made = scene.motion(drive, [0, 1], [offset; 2]).unwrap();
    for value in [0.0, 12.5, 31.0, 50.0] {
        let there = scene.solids([0, 1], [offset; 2], Some(value)).unwrap();
        for (part, there) in made.parts().zip(&there) {
            let place = place_at(part.track, value).unwrap();
            for (p, q) in part.solid.points().iter().zip(there.points()) {
                // a path is followed to within 0.004 mm
                let off = place.point(*p).distance_to(*q);
                assert!(off < 0.005, "{} at {value}: {off}", part.name);
            }
        }
    }
}

#[test]
fn half_a_turn_has_an_axis_too() {
    let ways = [v3(0.0, 0.0, 1.0), v3(-1.0, 0.0, 0.0), v3(1.0, 2.0, -0.5)];
    for along in ways {
        let around = Line {
            through: v3(1.0, 2.0, 3.0),
            direction: feruscad_kernel::Direction::new(along).unwrap(),
        };
        let third = Affine::turn(60.0, around);
        for map in [Affine::turn(180.0, around), third.then(third).then(third)] {
            let (way, degrees) = turn_of(map).unwrap();
            assert!((degrees - 180.0).abs() < 1e-9, "{degrees}");
            // it is the same turn around either end of the axis
            let share = way.vector().dot(around.direction.vector());
            assert!((share.abs() - 1.0).abs() < 1e-12, "{way:?}");

            // the middle of the part stays where it is, and the part does not
            let mut pose = OffCenterPose::default();
            pose.add("part", map, around.through);
            let [off] = &pose.parts[..] else {
                panic!("{pose}");
            };
            assert!((off.turn.in_degrees() - 180.0).abs() < 1e-9);
            assert!(off.turn_axis.is_some() && pose.to_string().contains("180deg"));
        }
    }
    assert!(turn_of(Affine::IDENTITY).is_none());
}

/// Two blocks of 4 mm that pass each other with 0.4 mm between them. A bar of 100 mm that tilts is too
/// long for the bound
fn passes_a_long_bar(gap: Option<f64>) -> PlayEvidence {
    let block = |size: V3, middle: V3| {
        let at = feruscad_kernel::BoxPosition::Center(middle);
        Arc::new(feruscad_kernel::block(size, at).unwrap())
    };
    let bar = block(v3(4.0, 4.0, 100.0), v3(0.0, 0.0, 0.0));
    let post = block(v3(4.0, 4.0, 4.0), v3(4.4, 0.0, 0.0));
    let along = feruscad_kernel::Direction::Y;
    let slides = PartTrack::Moves(vec![PartMove::Slide { along, ratio: 1.0 }]);
    let parts = vec![
        ("bar", &bar, slides),
        ("post", &post, PartTrack::Moves(Vec::new())),
    ];
    let tilts = BearingPlay::new(Direction::Z, mm(0.1)).and_then(|b| b.with_tilt(degrees(0.5)));
    let play = [PlayEnvelope::new("bar", tilts.unwrap()).unwrap()];
    let drive = DriveRange {
        ends: [0.0, 1.0],
        counted: |x| Length::mm(x).into(),
    };
    let scene = Scene::new(parts, Some(drive), Vec::new(), &play).unwrap();
    match gap {
        Some(gap) => scene.evidence(mm(gap)).unwrap(),
        // a search that proves the gap as modeled and gives up on how much larger it is
        None => {
            let open = Open {
                pair: [0, 1],
                near: None,
            };
            scene.looked_at(&[open], None, 0.15).unwrap()
        }
    }
}

#[test]
fn a_gap_that_nobody_could_tell_is_never_taken_from_what_was_asked_for() {
    let known = passes_a_long_bar(Some(0.15));
    let PlayEvidence::Sampled {
        nominal_min_gap, ..
    } = &known
    else {
        panic!("{known}");
    };
    assert!((nominal_min_gap.unwrap().in_mm() - 0.4).abs() < 0.001);
    assert!(known.to_string().contains(" from 0.4"), "{known}");

    let unknown = passes_a_long_bar(None);
    let PlayEvidence::Sampled {
        nominal_min_gap,
        worst_sampled_gap,
        ..
    } = &unknown
    else {
        panic!("{unknown}");
    };
    assert_eq!(*nominal_min_gap, None);
    // more than the 0.15 mm that were asked for, so they cannot be where it came from
    assert!(worst_sampled_gap.in_mm() > 0.2, "{unknown}");
    let text = unknown.to_string();
    assert!(
        !text.contains("as modeled") && !text.contains("0.15"),
        "{text}"
    );
}

#[test]
fn a_flat_part_on_a_path_has_no_facets_to_count() {
    let block = |y: f64| {
        let at = feruscad_kernel::BoxPosition::Center(v3(0.0, y, 0.0));
        Arc::new(feruscad_kernel::block(v3(4.0, 4.0, 4.0), at).unwrap())
    };
    let (slider, post) = (block(0.0), block(4.5));
    let path = PartPath::new(0.0, 5.0, slider.bounds(), |x| {
        Affine::shift(v3(x, 0.0, 0.0))
    })
    .unwrap();
    let still = PartTrack::Moves(Vec::new());
    let parts = vec![
        ("slider", &slider, PartTrack::Path(path)),
        ("post", &post, still),
    ];
    let play =
        [PlayEnvelope::new("slider", BearingPlay::new(Direction::Z, mm(0.1)).unwrap()).unwrap()];
    let drive = DriveRange {
        ends: [0.0, 5.0],
        counted: |x| Length::mm(x).into(),
    };
    let scene = Scene::new(parts, Some(drive), Vec::new(), &play).unwrap();
    let found = scene.evidence(mm(0.2)).unwrap();
    let PlayEvidence::Proven {
        nominal_min_gap,
        max_displacement_margin,
        shape_error,
        path_error,
        proven_min_gap,
        ..
    } = &found
    else {
        panic!("{found}");
    };
    assert_eq!((*shape_error, *path_error), (mm(0.0), mm(0.004)));
    let left = *nominal_min_gap - *max_displacement_margin - *path_error;
    assert!((left.in_mm() - proven_min_gap.in_mm()).abs() < 1e-9);
    let text = found.to_string();
    assert!(
        text.contains("round shapes 0mm, and the paths 0.004mm"),
        "{text}"
    );
}
