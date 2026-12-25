//! Curves in space against their formulas

use std::f64::consts::{PI, TAU};

use feruscad_kernel::trig::sin_cos_degrees;
use feruscad_kernel::{
    Affine, Direction, FreePatch, FreeSurface, GuidedLoftOptions, Hand, Loop, ORIGIN, PatchOptions,
    Path, Plane, PlaneName, RectanglePosition, ShapeErrorKind, Tolerance, TurnOptions, V3,
    WallSide, Wire, v2, v3,
};

fn is_near(a: f64, b: f64, slack: f64) -> bool {
    (a - b).abs() <= slack
}

#[track_caller]
fn assert_at(p: V3, wanted: V3, slack: f64) {
    assert!((p - wanted).len() <= slack, "{p:?} and not {wanted:?}");
}

fn kind<T: std::fmt::Debug>(r: Result<T, feruscad_kernel::ShapeError>) -> ShapeErrorKind {
    r.unwrap_err().kind
}

#[test]
fn helices_climb_and_turn_as_their_formula() {
    let screw = Wire::helix(2.0, 5.0, 3.0, Hand::Right, TurnOptions::default()).unwrap();
    let slope = (9.0 + 1.0 / (PI * PI)).sqrt();
    assert!(is_near(screw.length(), 5.0 * PI * slope, 1e-9));
    assert_at(screw.first_place(), v3(3.0, 0.0, 0.0), 1e-12);
    assert_at(screw.last_place(), v3(-3.0, 0.0, 5.0), 1e-9);
    // halfway up, after one and a quarter turns
    assert_at(screw.at(0.5).unwrap(), v3(0.0, 3.0, 2.5), 1e-9);
    let way = v3(-3.0 / slope, 0.0, 1.0 / PI / slope);
    assert_at(screw.tangent(0.5).unwrap().vector(), way, 1e-9);
    let raised = TurnOptions {
        at: v3(0.0, 0.0, 1.0),
        ..TurnOptions::default()
    };
    let left = Wire::helix(2.0, 5.0, 3.0, Hand::Left, raised).unwrap();
    assert_at(left.at(0.5).unwrap(), v3(0.0, -3.0, 3.5), 1e-9);
    // a tiny part of one turn is still a curve
    let start = Wire::helix(1e6, 1e-4, 1.0, Hand::Right, TurnOptions::default()).unwrap();
    assert_eq!(start.curves().len(), 1);
    assert!(is_near(start.length(), 1e-4, 1e-12));
    assert!(is_near(start.last_place().z, 1e-4, 1e-15));

    let flat = Wire::helix(0.0, 5.0, 3.0, Hand::Right, TurnOptions::default());
    assert_eq!(kind(flat), ShapeErrorKind::Degenerate);
    let endless = Wire::helix(1e-3, 50.0, 3.0, Hand::Right, TurnOptions::default());
    assert_eq!(kind(endless), ShapeErrorKind::TooFine);
    assert_eq!(kind(screw.at(1.5)), ShapeErrorKind::OutOfReach);
}

#[test]
fn circles_start_where_their_axis_says() {
    let ring = Wire::circle(
        2.0,
        TurnOptions {
            at: v3(1.0, 0.0, 0.0),
            axis: Direction::X,
            x: None,
        },
    )
    .unwrap();
    assert!(ring.is_closed() && is_near(ring.length(), 4.0 * PI, 1e-12));
    assert!(is_near(ring.at(0.3).unwrap().x, 1.0, 1e-12));
    let half = 0.5f64.sqrt();
    let slanted = |v| Direction::new(v).unwrap();
    for (axis, start) in [
        (Direction::X, v3(0.0, 0.0, 1.0)),
        (Direction::Y, v3(0.0, 0.0, 1.0)),
        (Direction::Z, v3(1.0, 0.0, 0.0)),
        (Direction::X.reversed(), v3(0.0, 0.0, -1.0)),
        (Direction::Y.reversed(), v3(0.0, 0.0, -1.0)),
        (Direction::Z.reversed(), v3(-1.0, 0.0, 0.0)),
        (slanted(v3(1.0, 1.0, 1.0)), v3(half, 0.0, -half)),
        (slanted(v3(-1.0, 5.0, 5.0)), v3(0.0, half, -half)),
    ] {
        let options = TurnOptions {
            axis,
            ..TurnOptions::default()
        };
        assert_at(
            Wire::circle(1.0, options).unwrap().first_place(),
            start,
            1e-12,
        );
    }
    let turned = TurnOptions {
        x: Some(Direction::Y),
        ..TurnOptions::default()
    };
    let bow = Wire::ellipse_arc(4.0, 2.0, 0.0, 90.0, turned).unwrap();
    assert_at(bow.first_place(), v3(0.0, 4.0, 0.0), 1e-12);
    assert_at(bow.last_place(), v3(-2.0, 0.0, 0.0), 1e-12);
}

#[test]
fn arcs_run_through_their_points() {
    let arc = Wire::arc_through(v3(1.0, 0.0, 1.0), v3(0.0, 1.0, 1.0), v3(-1.0, 0.0, 1.0)).unwrap();
    assert!(is_near(arc.length(), PI, 1e-12));
    assert_at(arc.tangent(0.5).unwrap().vector(), v3(-1.0, 0.0, 0.0), 1e-9);
    let turn = Wire::tangent_arc(ORIGIN, Direction::Z, v3(2.0, 0.0, 2.0)).unwrap();
    assert!(is_near(turn.length(), PI, 1e-12));
    assert_at(turn.tangent(1.0).unwrap().vector(), v3(1.0, 0.0, 0.0), 1e-9);
    let straight = Wire::arc_through(ORIGIN, v3(1.0, 0.0, 0.0), v3(2.0, 0.0, 0.0));
    assert_eq!(kind(straight), ShapeErrorKind::StraightArc);
    let ahead = Wire::tangent_arc(ORIGIN, Direction::Z, v3(0.0, 0.0, 2.0));
    assert_eq!(kind(ahead), ShapeErrorKind::StraightArc);
    // facets of a circle stay within the tolerance
    let circle = Wire::circle(10.0, TurnOptions::default()).unwrap();
    let points = circle.points(Tolerance::new(0.05, 30.0).unwrap()).unwrap();
    assert!(points.len() > 12);
    for w in points.windows(2) {
        assert!(10.0 - ((w[0] + w[1]) * 0.5).len() <= 0.05);
    }
    // more points than any curve may have are refused, and not left out
    let wide = Wire::circle(500.0, TurnOptions::default()).unwrap();
    let fine = wide.points(Tolerance::new(0.00002, 8.0).unwrap());
    assert_eq!(kind(fine), ShapeErrorKind::TooFine);
}

#[test]
fn wires_join_in_any_order() {
    let a = Wire::line(ORIGIN, v3(3.0, 0.0, 0.0)).unwrap();
    let b = Wire::lines(&[v3(3.0, 4.0, 0.0), v3(3.0, 0.0, 0.0)]).unwrap();
    let w = Wire::joined(&[a.clone(), b]).unwrap();
    assert_eq!(w.last_place(), v3(3.0, 4.0, 0.0));
    assert!(is_near(w.length(), 7.0, 1e-12) && !w.is_closed());
    assert_at(w.at(5.0 / 7.0).unwrap(), v3(3.0, 2.0, 0.0), 1e-9);
    let away = Wire::line(v3(9.0, 0.0, 0.0), v3(9.0, 9.0, 0.0)).unwrap();
    assert_eq!(kind(Wire::joined(&[a, away])), ShapeErrorKind::Apart);
    assert_eq!(kind(Wire::joined(&[])), ShapeErrorKind::Nothing);

    // the sides of a hexagon in a wrong order and with one turned round, from the start of the
    // first one
    let p = [
        v3(4.0, 0.0, 0.0),
        v3(6.0, 2.0, 1.0),
        v3(5.0, 5.0, 0.0),
        v3(2.0, 6.0, 0.0),
        v3(0.0, 3.0, 2.0),
        v3(1.0, 1.0, 0.0),
    ];
    let side = [(2, 3), (5, 0), (4, 3), (0, 1), (4, 5), (1, 2)]
        .map(|(i, j)| Wire::line(p[i], p[j]).unwrap());
    let ring = Wire::joined(&side).unwrap();
    assert!(ring.is_closed() && ring.curves().len() == 6);
    for (k, c) in ring.curves().iter().enumerate() {
        assert_eq!(c.from_point(), p[(k + 2) % 6]);
    }
    // an open wire whose first piece lies in its middle
    let open = Wire::joined(&[side[0].clone(), side[3].clone(), side[5].clone()]).unwrap();
    assert_eq!((open.first_place(), open.last_place()), (p[0], p[3]));
    assert_eq!(open.curves().len(), 3);
    // three pieces cannot leave one point
    let star = [
        side[0].clone(),
        Wire::line(p[3], p[0]).unwrap(),
        Wire::line(p[3], p[5]).unwrap(),
    ];
    assert_eq!(kind(Wire::joined(&star)), ShapeErrorKind::Apart);
}

#[test]
fn joined_wires_keep_every_curve_to_the_last_digit() {
    // a chain of arcs and lines, of which each piece comes either way around, from its middle on
    let leave = Direction::new(v3(0.3, 1.0, 0.2)).unwrap();
    let bend = |from: V3, to: V3| Wire::tangent_arc(from, leave, to).unwrap();
    let p = [0.0, 3.1, 7.3, 9.7, 14.9].map(|x| v3(x, 0.7 * x, 0.1 * x * x));
    let chain = [
        bend(p[0], p[1]),
        bend(p[1], p[2]),
        bend(p[2], p[3]),
        bend(p[3], p[4]),
    ];
    for turned in 0..16 {
        let given = |k: usize| {
            if turned >> k & 1 == 1 {
                chain[k].reversed()
            } else {
                chain[k].clone()
            }
        };
        let [a, b, c, d] = [0, 1, 2, 3].map(given);
        let made = Wire::joined(&[c.clone(), a.clone(), d.clone(), b.clone()]).unwrap();
        // what stands before the first wire is turned round to be found from its start, and back
        let is_onward = turned >> 2 & 1 == 0;
        let ends = if is_onward {
            [p[2], p[3]]
        } else {
            [p[3], p[2]]
        };
        let near = |w: &Wire, at: V3| {
            if w.first_place() == at {
                w.clone()
            } else {
                w.reversed()
            }
        };
        let expected = if is_onward {
            [
                near(&a, p[1]).reversed(),
                near(&b, ends[0]).reversed(),
                c.clone(),
                near(&d, ends[1]),
            ]
        } else {
            [
                near(&d, ends[0]).reversed(),
                c.clone(),
                near(&b, ends[1]),
                near(&a, p[1]),
            ]
        };
        let expected: Vec<_> = expected.iter().flat_map(|w| w.curves().to_vec()).collect();
        assert_eq!(made.curves(), expected, "{turned}");
    }
}

#[test]
fn smooth_wires_have_no_corner_at_their_points() {
    let points = [
        ORIGIN,
        v3(1.0, 2.0, 3.0),
        v3(4.0, 2.0, 0.0),
        v3(6.0, 0.0, 1.0),
    ];
    let loose = Wire::through(&points).unwrap();
    assert_eq!(loose.curves().len(), 3);
    assert_eq!(loose.curves()[1].from_point(), points[1]);
    let ring = Wire::ring_through(&points).unwrap();
    assert!(ring.is_closed() && ring.curves().len() == 4);
    for w in [loose.curves(), ring.curves()] {
        for c in w.windows(2) {
            let turn = c[0].tangent(1.0).vector() - c[1].tangent(0.0).vector();
            assert!(turn.len() < 1e-9);
        }
    }
    let seam = ring.curves()[3].tangent(1.0).vector() - ring.curves()[0].tangent(0.0).vector();
    assert!(seam.len() < 1e-9);
    let straight: Vec<V3> = (0..5).map(|x| v3(f64::from(x), 0.0, 0.0)).collect();
    let five = Wire::bezier(&straight).unwrap();
    assert!(is_near(five.length(), 4.0, 1e-9));
    assert_eq!(
        kind(Wire::through(&[ORIGIN, ORIGIN])),
        ShapeErrorKind::Degenerate
    );
    assert_eq!(
        kind(Wire::ring_through(&points[..2])),
        ShapeErrorKind::Degenerate
    );
}

#[test]
fn sketches_become_wires_on_a_plane() {
    let xz = Plane::named(PlaneName::Xz, 0.0).unwrap();
    let up = Loop::rectangle(2.0, 4.0, RectanglePosition::default())
        .unwrap()
        .on(xz);
    assert!(up.is_closed());
    let high = up.bounds(Tolerance::STANDARD).unwrap().high;
    assert!(is_near(high.z, 2.0, 1e-12));
    let moved = up.moved(Affine::shift(v3(0.0, 1.0, 0.0))).unwrap();
    assert!(is_near(moved.first_place().y, 1.0, 1e-12));
    let flat = up.moved(Affine::scale(1.0, 0.0, 1.0, ORIGIN));
    assert_eq!(kind(flat), ShapeErrorKind::Singular);
}

#[test]
fn a_wire_stays_within_the_reach_between_its_points_too() {
    let far = TurnOptions {
        at: v3(999_999.0, 0.0, 0.0),
        ..TurnOptions::default()
    };
    // it begins within the reach and leaves it by 499 mm
    assert_eq!(kind(Wire::circle(500.0, far)), ShapeErrorKind::OutOfReach);
    assert_eq!(
        kind(Wire::helix(10.0, 5.0, 500.0, Hand::Right, far)),
        ShapeErrorKind::OutOfReach
    );
    // both ends, the middle and all control points but one lie within it
    let edge = 1e6 - 1.0;
    let bow = [
        v3(edge, 0.0, 0.0),
        v3(edge + 0.9, 1.0, 0.0),
        v3(edge + 0.9, 2.0, 0.0),
        v3(edge, 3.0, 0.0),
    ];
    assert!(Wire::bezier(&bow).is_ok());
    let circle = Wire::circle(500.0, TurnOptions::default()).unwrap();
    for (x, y) in [(999_999.0, 0.0), (0.0, 999_999.0), (0.0, -999_501.0)] {
        let e = circle.moved(Affine::shift(v3(x, y, 0.0)));
        assert_eq!(kind(e), ShapeErrorKind::OutOfReach, "{x} {y}");
    }
    // right up to it
    let at_edge = circle
        .moved(Affine::shift(v3(0.0, 999_500.0, 0.0)))
        .unwrap();
    assert!(is_near(at_edge.at(0.25).unwrap().y, 1e6, 1e-6));
    let path = {
        let mut path = Path::start(v2(0.0, 0.0)).unwrap();
        path.line_to(v2(9e5, 0.0)).unwrap();
        path
    };
    let away = Plane::new(v3(9e5, 0.0, 0.0), Direction::X, Direction::Z).unwrap();
    assert_eq!(kind(path.on(away)), ShapeErrorKind::OutOfReach);
    // a function whose peak lies 1 um past the reach, between all places that are looked at
    let peak = |t: f64| {
        let past = t - 0.3137;
        v3(1e6 + 1e-3 - 1e4 * past * past, 100.0 * t, 0.0)
    };
    let over = Wire::along(0.0, 1.0, Tolerance::STANDARD, peak);
    assert_eq!(kind(over), ShapeErrorKind::OutOfReach);
}

#[test]
fn a_wire_is_never_shorter_than_a_speck() {
    let short = Wire::line(ORIGIN, v3(0.001, 0.0, 0.0)).unwrap();
    let shrunk = |by: f64| short.moved(Affine::scale(by, by, by, ORIGIN));
    assert_eq!(kind(shrunk(1e-3)), ShapeErrorKind::Degenerate);
    assert!(is_near(shrunk(0.05).unwrap().length(), 5e-5, 1e-12));
    // one curve of several gets lost
    let bent = Wire::through(&[ORIGIN, v3(0.01, 0.0, 0.0), v3(10.0, 5.0, 0.0)]).unwrap();
    let e = bent.moved(Affine::scale(1e-3, 1e-3, 1e-3, ORIGIN));
    assert_eq!(kind(e), ShapeErrorKind::Degenerate);
    let speck = [ORIGIN, v3(1e-6, 0.0, 0.0), v3(1e-6, 1e-6, 0.0)];
    assert_eq!(kind(Wire::bezier(&speck)), ShapeErrorKind::Degenerate);
}

#[test]
fn a_loop_past_the_reach_makes_neither_a_surface_nor_another_wire() {
    // the one way to a wire that cannot fail
    let far = |z: f64| {
        let plane = Plane::new(v3(999_990.0, 0.0, z), Direction::X, Direction::Z).unwrap();
        Loop::circle(20.0).unwrap().on(plane)
    };
    let ring = far(0.0);
    let patched = FreePatch::across(&ring, &PatchOptions::default())
        .and_then(|s| s.with_thickness(1.0, WallSide::Front, Tolerance::STANDARD));
    assert!(patched.is_err());
    let lofted = FreeSurface::loft(&[ring.clone(), far(9.0)], &GuidedLoftOptions::default());
    let walled = lofted.and_then(|s| s.with_thickness(1.0, WallSide::Front, Tolerance::STANDARD));
    assert!(walled.is_err());
    let still = ring.moved(Affine::shift(v3(1.0, 0.0, 0.0)));
    assert_eq!(kind(still), ShapeErrorKind::OutOfReach);
}

/// The farthest that a wire lies from a function, looked at in many places
fn farthest_from(w: &Wire, to: f64, place: impl Fn(f64) -> V3) -> f64 {
    let points = w.points(Tolerance::new(0.0002, 1.0).unwrap()).unwrap();
    let nearest = |p: V3| {
        points
            .windows(2)
            .map(|s| {
                let (a, d) = (s[0], s[1] - s[0]);
                let share = ((p - a).dot(d) / d.dot(d)).clamp(0.0, 1.0);
                p.distance_to(a + d * share)
            })
            .fold(f64::INFINITY, f64::min)
    };
    (0..997)
        .map(|i| nearest(place(to * f64::from(i) / 996.0)))
        .fold(0.0, f64::max)
}

/// Turns around a cone that narrows by 1.5 mm and climbs by 5 mm each
fn on_cone(t: f64) -> V3 {
    let (s, c) = sin_cos_degrees(360.0 * t);
    let r = 14.0 - 1.5 * t;
    v3(r * c, r * s, 5.0 * t)
}

#[test]
fn a_wire_follows_a_function_within_the_tolerance() {
    let screw = Wire::along(0.0, 3.0, Tolerance::STANDARD, |t| {
        let (s, c) = sin_cos_degrees(360.0 * t);
        v3(8.0 * c, 8.0 * s, 5.0 * t)
    });
    let screw = screw.unwrap();
    let helix = Wire::helix(5.0, 15.0, 8.0, Hand::Right, TurnOptions::default()).unwrap();
    assert!((screw.length() - helix.length()).abs() < 0.003);
    assert_eq!(screw.first_place(), v3(8.0, 0.0, 0.0));
    assert!(screw.last_place().distance_to(v3(8.0, 0.0, 15.0)) < 1e-9);
    assert!(screw.curves().len() < 80);
    // the length of an Archimedean spiral around a cone: the root of r^2 (2 pi)^2 + 1.5^2 + 5^2 over
    // the turns
    let cone = Wire::along(0.0, 4.0, Tolerance::STANDARD, on_cone).unwrap();
    let piece = |i: i32| {
        let r = 14.0 - 1.5 * (f64::from(i) + 0.5) / 1000.0;
        (r * r * TAU * TAU + 1.5 * 1.5 + 25.0).sqrt() / 1000.0
    };
    let sum: f64 = (0..4000).map(piece).sum();
    assert!((cone.length() - sum).abs() < 0.01);
    assert!(farthest_from(&cone, 4.0, on_cone) < 0.0013);
    // joints are smooth, and a coarse one has fewer of them
    for w in cone.curves().windows(2) {
        let turn = w[0].tangent(1.0).vector() - w[1].tangent(0.0).vector();
        assert!(turn.len() < 1e-9);
    }
    let coarse = Tolerance::new(1.0, 8.0).unwrap();
    let rough = Wire::along(0.0, 4.0, coarse, on_cone).unwrap();
    assert!(rough.curves().len() < cone.curves().len());
    assert!(farthest_from(&rough, 4.0, on_cone) < 0.101);
    // backward
    let back = Wire::along(4.0, 0.0, Tolerance::STANDARD, on_cone).unwrap();
    assert_eq!(back.first_place(), cone.last_place());
    assert!((back.length() - cone.length()).abs() < 1e-6);
}

#[test]
fn a_function_may_start_slowly_or_rest_on_its_way() {
    let along_x = |to, x: fn(f64) -> f64| {
        Wire::along(0.0, to, Tolerance::STANDARD, |t| v3(x(t), 0.0, 0.0)).unwrap()
    };
    // hardly moves at first, and then runs along a straight line
    let slow = along_x(1.0, |t| t * t * t * t * t * t);
    let late = along_x(1.0, |t| (t - 0.5).max(0.0));
    let early = along_x(1.0, |t| t.min(0.5));
    let resting = along_x(3.0, |t| t.min(1.0) + (t - 2.0).max(0.0));
    for (w, end) in [(slow, 1.0), (late, 0.5), (early, 0.5), (resting, 2.0)] {
        assert_eq!(w.first_place(), ORIGIN);
        assert_eq!(w.last_place(), v3(end, 0.0, 0.0));
        assert!((w.length() - end).abs() < 1e-4);
    }
}

#[test]
fn a_function_that_jumps_never_moves_or_leaves_is_refused() {
    let refused = |from, to, place: fn(f64) -> V3| {
        Wire::along(from, to, Tolerance::STANDARD, place)
            .unwrap_err()
            .kind
    };
    let jump = |t: f64| v3(10.0 * t, if t < 0.3 { 0.0 } else { 1.0 }, 0.0);
    assert_eq!(refused(0.0, 1.0, jump), ShapeErrorKind::TooFine);
    let still = |_: f64| v3(1.0, 2.0, 3.0);
    assert_eq!(refused(0.0, 1.0, still), ShapeErrorKind::Degenerate);
    let far = |t: f64| v3(1.0 / t, 0.0, 0.0);
    assert_eq!(refused(0.0, 1.0, far), ShapeErrorKind::OutOfReach);
    // no number just after the start, where only the direction is looked at
    let gap = |t: f64| {
        let y = if t > 0.0 && t < 1e-6 { f64::NAN } else { 0.0 };
        v3(10.0 * t, y, 0.0)
    };
    assert_eq!(refused(0.0, 1.0, gap), ShapeErrorKind::OutOfReach);
    let line = |t: f64| v3(t, 0.0, 0.0);
    assert_eq!(refused(2.0, 2.0, line), ShapeErrorKind::Degenerate);
    assert_eq!(refused(0.0, f64::NAN, line), ShapeErrorKind::Degenerate);
    // more waves than a wire has pieces for
    let waves = |t: f64| {
        let (s, c) = sin_cos_degrees(360.0 * t);
        v3(c, s, t)
    };
    assert_eq!(refused(0.0, 9000.0, waves), ShapeErrorKind::TooFine);
    // a corner is no jump. The wire bends there tightly, and goes through both ends
    let bend = |t: f64| v3(10.0 * t, 10.0 * t.abs(), 0.0);
    let bent = Wire::along(-1.0, 2.0, Tolerance::STANDARD, bend).unwrap();
    assert!((bent.length() - 30.0 * 2f64.sqrt()).abs() < 0.01);
}
