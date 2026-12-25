use bloodcad_kernel::{
    Affine, Axis, FeatureKind, HoleEnd, Loop, ORIGIN, OutlineShape, Path, Profile,
    RectanglePosition, RingOptions, RoundOptions, Solid, Tolerance, V3, cone, cylinder, revolve,
    sphere, v2, v3,
};

use super::super::support::{around, assert_at, assert_near, raised, stood};
use super::parts::{any, bar, cube, drilled, funnel, joined, only, pin, prism, rod, told, without};
use crate::files::stored;
use bloodcad_kernel::Direction;

#[test]
fn a_plate_tells_every_kind_of_hole_in_it() {
    let mut part = stood(100.0, 50.0, 10.0);
    part = drilled(&part, v3(10.0, 25.0, 10.0), 2.1, None);
    part = drilled(&part, v3(20.0, 25.0, 10.0), 2.0, Some(6.0));
    part = drilled(&part, v3(32.0, 25.0, 10.0), 1.5, None);
    part = drilled(&part, v3(44.0, 25.0, 10.0), 1.7, None);
    part = drilled(&part, v3(44.0, 25.0, 10.0), 3.0, Some(4.0));
    let ball = RingOptions {
        at: v3(68.0, 25.0, 5.0),
        ..RingOptions::default()
    };
    part = without(
        &part,
        &[
            funnel(1.5, 3.0, 1.5, v3(32.0, 25.0, 8.5)),
            // the tip of a drill, and the end of a ball cutter
            joined(&[
                pin(2.5, 6.0, v3(56.0, 25.0, 5.0)),
                funnel(0.0, 2.5, 1.5, v3(56.0, 25.0, 3.5)),
            ]),
            joined(&[
                pin(3.0, 6.0, v3(68.0, 25.0, 5.0)),
                sphere(3.0, ball).unwrap(),
            ]),
            rod(1.0, 60.0, v3(80.0, 0.0, 5.0), Direction::Y),
        ],
    );
    let expected = [
        "hole, 2 mm, through, 50 mm long, at (80, 50, 5) along -y",
        "hole, 3 mm, through, 10 mm long, countersink 6 mm wide at 90 degrees, \
             at (32, 25, 10) along -z",
        "hole, 3.4 mm, through, 10 mm long, counterbore 6 mm wide and 4 mm deep, \
             at (44, 25, 10) along -z",
        "hole, 4 mm, blind, 6 mm deep, flat floor, at (20, 25, 10) along -z",
        "hole, 4.2 mm, through, 10 mm long, at (10, 25, 10) along -z",
        "hole, 5 mm, blind, 5 mm deep, pointed floor of 118.072 degrees, \
             at (56, 25, 10) along -z",
        "hole, 6 mm, blind, 5 mm deep, round floor, at (68, 25, 10) along -z",
    ];
    assert_eq!(told(&part), expected);
    assert_eq!(told(&stored(&part)), expected);
}

#[test]
fn a_hole_goes_through_only_where_a_drill_could_leave() {
    let top = v3(10.0, 10.0, 10.0);
    let block = stood(20.0, 20.0, 10.0);
    // two holes from both sides that leave a wall of 0.0005 mm
    let blind = without(
        &drilled(&block, top, 2.0, Some(4.999_75)),
        &[pin(2.0, 5.999_75, v3(10.0, 10.0, -1.0))],
    );
    // a wall that narrows to a floor, to a blind hole and to a hole that goes on
    let narrow = joined(&[
        pin(3.0, 6.0, v3(10.0, 10.0, 5.0)),
        funnel(1.0, 3.0, 2.0, v3(10.0, 10.0, 3.0)),
    ]);
    let taper = block.cut(&narrow).unwrap();
    let onward = drilled(&taper, top, 1.0, Some(9.0));
    let out = drilled(&taper, top, 1.0, None);
    // the same with a step in between
    let stepped = drilled(&taper, top, 0.7, Some(9.0));
    let below = drilled(&taper, top, 0.7, None);
    // two bores from one mouth that leave each other over 100 mm
    let lean = Direction::new(v3(-0.008, 0.0, 1.0)).unwrap();
    let foot = v3(10.0, 10.0, 100.0) - lean.vector() * 101.0;
    let bores = without(
        &stood(20.0, 20.0, 100.0),
        &[
            pin(0.2, 102.0, v3(10.0, 10.0, -1.0)),
            rod(0.2, 102.0, foot, lean),
        ],
    );
    for (n, (s, through, shut)) in [
        (blind, 0, 2),
        (taper.clone(), 0, 1),
        (onward, 0, 2),
        (out, 2, 0),
        (stepped, 0, 2),
        (below, 2, 0),
        (bores, 2, 0),
    ]
    .into_iter()
    .enumerate()
    {
        for s in [stored(&s), s] {
            let t = s.topology().unwrap();
            let count = |finder| t.features().find(&finder).unwrap().count();
            let found = (count(any().holes().through()), count(any().holes().blind()));
            assert_eq!(found, (through, shut), "part {n}: {:?}", told(&s));
        }
    }
    assert_eq!(
        told(&taper)[0],
        "hole, 6 mm, blind, 5 mm deep, narrows to 2 mm, at (10, 10, 10) along -z"
    );
}

#[test]
fn a_wide_bore_over_two_narrower_ones_narrows_and_a_hole_aside_leaves_its_floor_flat() {
    let block = drilled(&stood(40.0, 40.0, 10.0), v3(20.0, 20.0, 10.0), 2.0, None);
    let steps = drilled(&block, v3(20.0, 20.0, 10.0), 4.0, Some(5.0));
    let steps = drilled(&steps, v3(20.0, 20.0, 10.0), 7.0, Some(2.0));
    let expected = [
        "hole, 4 mm, through, 8 mm long, counterbore 8 mm wide and 3 mm deep, \
             at (20, 20, 8) along -z",
        "hole, 14 mm, through, 2 mm long, narrows to 8 mm, at (20, 20, 10) along -z",
    ];
    assert_eq!(told(&steps), expected);
    assert_eq!(told(&stored(&steps)), expected);
    let aside = drilled(&block, v3(22.0, 20.0, 10.0), 6.0, Some(5.0));
    let expected = [
        "hole, 4 mm, through, 5 mm long, at (20, 20, 5) along -z",
        "hole, 12 mm, blind, 5 mm deep, flat floor, at (22, 20, 10) along -z",
    ];
    assert_eq!(told(&aside), expected);
    assert_eq!(told(&stored(&aside)), expected);
}

#[test]
fn a_cone_tells_how_much_of_a_turn_it_covers_and_its_pieces_count_once() {
    let whole = funnel(10.0, 5.0, 20.0, ORIGIN);
    let tip = funnel(10.0, 0.0, 20.0, ORIGIN);
    let corner = stood(30.0, 30.0, 30.0);
    let slit = around(40.0, 5.0, 40.0, ORIGIN);
    for (s, line) in [
        (
            whole.clone(),
            "cone, 20 to 10 mm, 20 mm high, at (0, 0, 0) along z",
        ),
        (
            tip.clone(),
            "cone, 20 to 0 mm, 20 mm high, at (0, 0, 0) along z",
        ),
        // the cut crosses the middle of a facet at the top, and the cone keeps its exact radius
        (
            whole.intersect(&corner).unwrap(),
            "part of a cone, 20 to 10 mm, 90 degrees, 20 mm high, at (0, 0, 0) along z",
        ),
        (
            tip.intersect(&corner).unwrap(),
            "part of a cone, 20 to 0 mm, 90 degrees, 20 mm high, at (0, 0, 0) along z",
        ),
        // half of 5 mm at the radius 10 of the foot is 14.5 degrees, twice on both sides
        (
            whole.cut(&slit).unwrap(),
            "part of a cone, 20 to 10 mm, 302 degrees, 20 mm high, at (0, 0, 0) along z",
        ),
    ] {
        assert_eq!(told(&s), [line]);
    }
}

#[test]
fn pockets_posts_rounds_and_chamfers_have_their_sizes() {
    let hollow = Loop::rounded_rectangle(16.0, 10.0, 2.0, RectanglePosition::default()).unwrap();
    let plate = stood(80.0, 50.0, 10.0);
    let part = joined(&[
        plate
            .cut(&prism(hollow, 0.0, 20.0, v3(40.0, 25.0, 6.0)))
            .unwrap(),
        cube([8.0, 8.0, 7.0], [60.0, 20.0, 8.0]),
    ]);
    assert_eq!(
        told(&part),
        [
            "pocket, 10 x 16 mm, 4 mm deep, at (40, 25, 10) along -z",
            "post, 8 x 8 mm, 5 mm high, at (64, 24, 10) along z",
            "inner round, radius 2 mm, 4 mm long, at (32.586, 20.586, 8) along z",
            "inner round, radius 2 mm, 4 mm long, at (32.586, 29.414, 8) along z",
            "inner round, radius 2 mm, 4 mm long, at (47.414, 20.586, 8) along z",
            "inner round, radius 2 mm, 4 mm long, at (47.414, 29.414, 8) along z",
        ]
    );
    // a corner that was cut off, across from one that was filled
    let outline = Loop::polygon(&[
        v2(0.0, 0.0),
        v2(30.0, 0.0),
        v2(30.0, 18.0),
        v2(28.0, 20.0),
        v2(12.0, 20.0),
        v2(12.0, 11.0),
        v2(11.0, 10.0),
        v2(0.0, 10.0),
    ])
    .unwrap();
    assert_eq!(
        told(&raised(outline, 6.0, Tolerance::default())),
        [
            "inner chamfer, 1.414 mm wide, 6 mm long, at (11.5, 10.5, 3) along z",
            "chamfer, 2.828 mm wide, 6 mm long, at (29, 19, 3) along z",
        ]
    );
}

#[test]
fn a_thin_round_on_a_boss_is_a_round_and_a_thin_cone_is_a_chamfer() {
    for size in [0.35, 0.1] {
        let half = 0.5f64.sqrt();
        for is_round in [true, false] {
            let mut side = Path::start(ORIGIN2).unwrap();
            side.line_to(v2(8.0, 0.0)).unwrap();
            side.line_to(v2(8.0, 5.0 - size)).unwrap();
            let end = v2(8.0 - size, 5.0);
            if is_round {
                let middle = v2(8.0 - size + size * half, 5.0 - size + size * half);
                side.arc_through(middle, end).unwrap();
            } else {
                side.line_to(end).unwrap();
            }
            side.line_to(v2(0.0, 5.0)).unwrap();
            let profile = Profile::new(side.close().unwrap()).unwrap();
            let s = revolve(&profile, 360.0, Tolerance::default()).unwrap();
            let edge = if is_round {
                any().rounds()
            } else {
                any().chamfers()
            };
            match only(&s, edge).kind() {
                FeatureKind::Round { radius, inner, .. } => {
                    assert!(is_round && !inner);
                    assert_near(radius, size, 1e-9);
                }
                FeatureKind::Chamfer { width, inner, .. } => {
                    assert!(!is_round && !inner);
                    assert_near(width, size * 2.0f64.sqrt(), 1e-9);
                }
                other => panic!("{other}"),
            }
            // the round does not count into the height of the pin
            let pin = only(&s, any().bosses());
            assert!(matches!(pin.kind(), FeatureKind::Boss { height, .. }
                if (height - (5.0 - size)).abs() < 1e-9));
        }
    }
}

#[test]
fn a_conical_rim_sliver_is_neither_a_chamfer_nor_a_cone() {
    let bevelled = |size: f64| {
        let mut side = Path::start(ORIGIN2).unwrap();
        side.line_to(v2(8.0, 0.0)).unwrap();
        side.line_to(v2(8.0, 5.0 - size)).unwrap();
        side.line_to(v2(8.0 - size, 5.0)).unwrap();
        side.line_to(v2(0.0, 5.0)).unwrap();
        let profile = Profile::new(side.close().unwrap()).unwrap();
        revolve(&profile, 360.0, Tolerance::default()).unwrap()
    };
    // slant width is 0.004 * sqrt(2) ≈ 0.0057 mm < 0.01 mm: neither chamfer nor cone
    let sliver = bevelled(0.004);
    let t = sliver.topology().unwrap();
    let all = t.features();
    assert!(
        !all.iter().any(|f| matches!(
            f.kind(),
            FeatureKind::Chamfer { .. } | FeatureKind::Cone { .. }
        )),
        "unexpected chamfer or cone: {:?}",
        told(&sliver)
    );
    assert_eq!(all.iter().count(), 1);
    // above 0.01 mm it is still listed as a chamfer
    let real = bevelled(0.02);
    assert!(matches!(
        only(&real, any().chamfers()).kind(),
        FeatureKind::Chamfer { .. }
    ));
}

const ORIGIN2: bloodcad_kernel::V2 = v2(0.0, 0.0);

#[test]
fn a_corner_of_a_cubic_curve_is_a_round_where_it_comes_close_to_a_circle() {
    // a drawing program takes this number for a quarter of a circle
    for (grip, is_round) in [(0.552_284_749_8, true), (0.45, false)] {
        let k = 3.0 * (1.0 - grip);
        let mut p = Path::start(ORIGIN2).unwrap();
        p.line_to(v2(20.0, 0.0)).unwrap();
        p.line_to(v2(20.0, 9.0)).unwrap();
        p.cubic_to(v2(20.0, 12.0 - k), v2(20.0 - k, 12.0), v2(17.0, 12.0))
            .unwrap();
        p.line_to(v2(0.0, 12.0)).unwrap();
        let s = raised(p.close().unwrap(), 5.0, Tolerance::default());
        let lines = told(&s);
        if is_round {
            let half = 0.5f64.sqrt();
            let round = only(&s, any().rounds());
            assert!(
                matches!(round.kind(), FeatureKind::Round { radius, inner: false, length }
                if (radius - 3.0).abs() < 0.001 && (length - 5.0).abs() < 0.01)
            );
            // a point on it, at some height
            let at = v3(17.0 + 3.0 * half, 9.0 + 3.0 * half, round.at().z);
            assert!((round.at() - at).len() < 0.02, "{lines:?}");
        } else {
            assert_eq!(lines, [""; 0]);
        }
    }
}

#[test]
fn a_hole_over_a_wider_groove_has_the_size_of_its_mouth() {
    let part = without(
        &stood(30.0, 20.0, 10.0),
        &[
            around(4.0, 6.0, 20.0, v3(15.0, 10.0, 5.0)),
            around(40.0, 6.0, 4.0, v3(15.0, 10.0, 0.0)),
        ],
    );
    let found = only(&part, any().pockets()).kind();
    let wanted = OutlineShape::Rectangle {
        width: 4.0,
        length: 6.0,
    };
    assert!(matches!(found, FeatureKind::Pocket { shape, through: true, .. } if shape == wanted));
}

#[test]
fn a_hole_over_the_step_of_a_plate_is_as_deep_as_the_side_that_most_of_it_is_in() {
    let plate = stood(20.0, 30.0, 10.0)
        .union(&stood(50.0, 30.0, 4.0))
        .unwrap();
    let s = plate.cut(&pin(5.0, 40.0, v3(23.0, 15.0, -10.0))).unwrap();
    let hole = only(&s, any().holes());
    assert!(matches!(hole.kind(), FeatureKind::Hole { depth, .. } if (depth - 4.0).abs() < 1e-6));
    assert!((hole.at() - v3(23.0, 15.0, 4.0)).len() < 1e-6);
    let s = pin(5.0, 20.0, ORIGIN)
        .cut(&cube([20.0; 3], [-2.0, -10.0, 14.0]))
        .unwrap();
    let boss = only(&s, any().bosses()).kind();
    assert!(matches!(boss, FeatureKind::Boss { height, .. } if (height - 14.0).abs() < 1e-6));
}

#[test]
fn features_go_along_with_a_turned_part() {
    let part = drilled(&stood(20.0, 20.0, 10.0), v3(5.0, 5.0, 10.0), 1.5, Some(4.0));
    let line = Axis {
        through: v3(1.0, 2.0, 3.0),
        direction: Direction::new(v3(1.0, 1.0, 1.0)).unwrap(),
    };
    let to = Affine::turn(41.0, line);
    let (was, now) = (only(&part, any()), only(&part.moved(to).unwrap(), any()));
    assert!((now.at() - to.point(was.at())).len() < 1e-9);
    let (
        FeatureKind::Hole { radius, depth, .. },
        FeatureKind::Hole {
            radius: r,
            depth: d,
            ..
        },
    ) = (was.kind(), now.kind())
    else {
        panic!("{was} and {now}")
    };
    assert_near(r, radius, 1e-9);
    assert_near(d, depth, 1e-9);
}

#[test]
fn a_bar_across_a_hole_stops_the_drill() {
    let plate = stood(40.0, 40.0, 10.0);
    let hole = |s: &Solid| {
        let f = only(s, any().holes());
        let FeatureKind::Hole {
            depth,
            mouth,
            floor,
            ..
        } = f.kind()
        else {
            panic!("{f}")
        };
        (depth, mouth, floor, f.at(), f.axis().unwrap())
    };
    let drilled = plate.cut(&pin(5.0, 20.0, v3(20.0, 20.0, -5.0))).unwrap();
    let with_bar = |low: f64| {
        let bar = cube([20.0, 2.0, 3.0], [10.0, 19.0, low]);
        hole(&joined(&[drilled.clone(), bar]))
    };
    // from above to the upper side of the bar
    let (depth, mouth, floor, at, axis) = with_bar(4.0);
    assert_near(depth, 3.0, 1e-9);
    assert_eq!((mouth, floor), (HoleEnd::Open, HoleEnd::Closed));
    assert_at(at, v3(20.0, 20.0, 10.0), 1e-9);
    assert_eq!(axis, Direction::Z.reversed());
    // level with the upper face, so that the drill has to come from below
    let (depth, mouth, floor, at, axis) = with_bar(7.0);
    assert_near(depth, 7.0, 1e-9);
    assert_eq!((mouth, floor), (HoleEnd::Open, HoleEnd::Closed));
    assert_at(at, v3(20.0, 20.0, 0.0), 1e-9);
    assert_eq!(axis, Direction::Z);
    // level with the lower one it is the floor
    assert_near(with_bar(0.0).0, 7.0, 1e-9);
}

#[test]
fn what_leaves_the_middle_of_a_hole_free_stops_nothing() {
    let plate = stood(40.0, 40.0, 10.0);
    let drilled = plate.cut(&pin(5.0, 20.0, v3(20.0, 20.0, -5.0))).unwrap();
    let goes_through = |s: &Solid| {
        only(s, any().holes().with_radius(5.0))
            .kind()
            .goes_through()
    };
    // a key in a hub
    let key = cube([4.0, 3.0, 10.0], [23.0, 18.5, 0.0]);
    let keyed = joined(&[drilled.clone(), key]);
    assert_eq!(goes_through(&keyed), Some(true));
    // a pin that turns in the hole belongs to another body
    let turning = joined(&[drilled, pin(4.0, 30.0, v3(20.0, 20.0, -10.0))]);
    assert_eq!(goes_through(&turning), Some(true));
}

#[test]
fn a_bar_across_a_slot_or_a_window_stops_the_mill() {
    let plate = stood(60.0, 40.0, 10.0);
    // off the middle, where only a tool that goes along the slot meets it
    let with_bar = |s: Solid, low: f64| {
        let s = joined(&[s, cube([2.0, 20.0, 3.0], [40.0, 10.0, low])]);
        // the bar in a window can be a post as well
        let is_slot = s
            .topology()
            .unwrap()
            .features()
            .find(&any().slots())
            .unwrap()
            .count()
            > 0;
        let f = only(
            &s,
            if is_slot {
                any().slots()
            } else {
                any().pockets()
            },
        );
        let (through, depth) = match f.kind() {
            FeatureKind::Slot { through, depth, .. }
            | FeatureKind::Pocket { through, depth, .. } => (through, depth),
            _ => panic!("{f}"),
        };
        assert!(!through, "{f}");
        (depth, f.at().z, f.axis().unwrap())
    };
    let slot = plate
        .cut(&bar(30.0, 6.0, 40.0, v3(30.0, 20.0, -5.0)))
        .unwrap();
    let window = plate
        .cut(&cube([30.0, 6.0, 20.0], [15.0, 17.0, -5.0]))
        .unwrap();
    // one that runs out of the plate toward x
    let open = plate
        .cut(&bar(80.0, 6.0, 40.0, v3(60.0, 20.0, -5.0)))
        .unwrap();
    for s in [slot, window, open] {
        let (depth, z, axis) = with_bar(s.clone(), 4.0);
        assert_near(depth, 3.0, 1e-9);
        assert_near(z, 10.0, 1e-9);
        assert_eq!(axis, Direction::Z.reversed());
        let (depth, z, axis) = with_bar(s, 7.0);
        assert_near(depth, 7.0, 1e-9);
        assert_near(z, 0.0, 1e-9);
        assert_eq!(axis, Direction::Z);
    }
}

#[test]
fn an_odd_window_with_a_bar_in_it_is_one_that_stops_the_mill() {
    // the bar is wider than the straight part of the slot, so both of its flat walls fall in two
    let s = stood(40.0, 40.0, 10.0)
        .cut(&bar(6.5, 6.0, 40.0, v3(20.0, 20.0, -5.0)))
        .unwrap();
    let s = joined(&[s, cube([1.0, 10.0, 3.0], [19.5, 15.0, 4.0])]);
    let f = only(&s, any().pockets());
    let FeatureKind::Pocket { depth, through, .. } = f.kind() else {
        panic!("{f}")
    };
    assert!(!through);
    assert_near(depth, 3.0, 1e-9);
}

#[test]
fn a_window_with_even_sides_keeps_its_size_with_a_bar_in_a_wall() {
    let hexagon = prism(
        Loop::polysides(5.0, 6, 0.0).unwrap(),
        0.0,
        40.0,
        v3(20.0, 20.0, -5.0),
    );
    let s = stood(40.0, 40.0, 10.0).cut(&hexagon).unwrap();
    let s = joined(&[s, cube([1.0, 20.0, 3.0], [21.0, 10.0, 4.0])]);
    let FeatureKind::Pocket { shape, .. } = only(&s, any().pockets()).kind() else {
        panic!("no pocket")
    };
    let OutlineShape::Regular { sides: 6, across } = shape else {
        panic!("{shape:?}")
    };
    assert_near(across, 5.0 * 3f64.sqrt(), 1e-9);
}

#[test]
fn a_hole_with_a_bar_at_each_end_lets_no_drill_in() {
    let bar = |low| cube([20.0, 2.0, 3.0], [10.0, 19.0, low]);
    let s = stood(40.0, 40.0, 10.0)
        .cut(&pin(5.0, 20.0, v3(20.0, 20.0, -5.0)))
        .unwrap();
    let f = only(&joined(&[s, bar(0.0), bar(7.0)]), any().holes());
    let FeatureKind::Hole { mouth, floor, .. } = f.kind() else {
        panic!("{f}")
    };
    assert_eq!([mouth, floor], [HoleEnd::Closed; 2]);
    assert!(f.to_string().contains("closed at both ends"), "{f}");
}

#[test]
fn a_window_around_a_corner_goes_through_though_its_middle_is_filled() {
    // the middle of its box lies in the corner that the two arms leave
    let arms = joined(&[
        cube([20.0, 5.0, 20.0], [10.0, 10.0, -5.0]),
        cube([5.0, 20.0, 20.0], [10.0, 10.0, -5.0]),
    ]);
    let window = stood(40.0, 40.0, 10.0).cut(&arms).unwrap();
    // a block on the corner lets the walls there reach higher than the others
    let raised = joined(&[window.clone(), cube([5.0, 5.0, 2.0], [15.0, 15.0, 9.0])]);
    for s in [window, raised] {
        let f = only(&s, any().pockets());
        assert_eq!(f.kind().goes_through(), Some(true), "{f}");
    }
}

/// A soft plate with an open slot, a pocket and a post on a soft foot
fn mixed_plate() -> Solid {
    let sharp = stood(80.0, 50.0, 10.0);
    let rim = [
        v3(40.0, 0.0, 10.0),
        v3(40.0, 50.0, 10.0),
        v3(0.0, 25.0, 10.0),
        v3(80.0, 25.0, 10.0),
        v3(0.0, 0.0, 5.0),
        v3(80.0, 0.0, 5.0),
        v3(0.0, 50.0, 5.0),
        v3(80.0, 50.0, 5.0),
    ];
    let soft = rounded(&sharp, &rim, 2.0);
    let slot = Loop::soft_rectangle(20.0, 6.0, 3.0, 3.0).unwrap();
    let pocket = Loop::rounded_rectangle(16.0, 10.0, 2.0, RectanglePosition::default()).unwrap();
    let open = without(
        &soft,
        &[
            prism(slot, 90.0, 20.0, v3(20.0, 46.0, -5.0)),
            prism(pocket, 0.0, 20.0, v3(40.0, 25.0, 6.0)),
        ],
    );
    let part = joined(&[open, cube([8.0, 8.0, 7.0], [60.0, 20.0, 8.0])]);
    let foot = [
        v3(64.0, 20.0, 10.0),
        v3(64.0, 28.0, 10.0),
        v3(60.0, 24.0, 10.0),
        v3(68.0, 24.0, 10.0),
    ];
    rounded(&part, &foot, 1.0)
}

fn rounded(s: &Solid, places: &[V3], radius: f64) -> Solid {
    let edges = s.edges_at(places).unwrap();
    s.fillet(&edges, radius, Tolerance::STANDARD).unwrap()
}

#[test]
fn chains_of_rounds_are_one_round_with_the_length_of_all() {
    let part = mixed_plate();
    let lines = |foot: &str| {
        [
            "open slot, 6 x 14 mm, through, 10 mm deep, at (20, 43, 10) along -z",
            "pocket, 10 x 16 mm, 4 mm deep, at (40, 25, 10) along -z",
            "post, 8 x 8 mm, 5 mm high, at (64, 24, 10) along z",
            foot,
            "inner round, radius 2 mm, 4 mm long, at (32.586, 20.586, 8) along z",
            "inner round, radius 2 mm, 4 mm long, at (32.586, 29.414, 8) along z",
            "round, radius 2 mm, 269.8 mm long, at (40, 0.586, 9.414)",
            "inner round, radius 2 mm, 4 mm long, at (47.414, 20.586, 8) along z",
            "inner round, radius 2 mm, 4 mm long, at (47.414, 29.414, 8) along z",
        ]
        .map(str::to_owned)
    };
    let read = "inner round, radius 1 mm, 34.9 mm long, at (64, 19.684, 10.27)";
    assert_eq!(told(&stored(&part)), lines(read));
    // the round at the foot of the post is one face in the part itself, and tells another place on it
    let built = "inner round, radius 1 mm, 34.9 mm long, at (68.293, 25.667, 10.293)";
    let [mut own, mut want] = [told(&part), lines(built).to_vec()];
    own.sort();
    want.sort();
    assert_eq!(own, want);
}

#[test]
fn a_chamfer_around_a_plate_is_one_with_its_corners() {
    let mut posts = Vec::new();
    let options = |x, y, z| RoundOptions {
        at: v3(x, y, z),
        tolerance: Tolerance::new(0.1, 5.0).unwrap(),
        ..RoundOptions::default()
    };
    for (x, y) in [(2.0, 2.0), (2.0, 48.0), (78.0, 2.0), (78.0, 48.0)] {
        posts.push(cylinder(2.0, 9.0, options(x, y, 1.0)).unwrap());
        posts.push(cone(1.0, 2.0, 1.0, options(x, y, 0.0)).unwrap());
    }
    let plate = Solid::hull_of(&posts).unwrap();
    // the strips and the cones between them are one chamfer
    assert_eq!(
        told(&stored(&plate)),
        [
            "round, radius 2 mm, 9 mm long, at (0.586, 0.586, 5.5) along z",
            "round, radius 2 mm, 9 mm long, at (0.586, 49.414, 5.5) along z",
            "round, radius 2 mm, 9 mm long, at (79.414, 0.586, 5.5) along z",
            "round, radius 2 mm, 9 mm long, at (79.414, 49.414, 5.5) along z",
            "chamfer, 1.414 mm wide, 253.4 mm long, at (40, 49.5, 0.5)",
        ]
    );
}
