use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_2, LN_10, PI};

use feruscad_kernel::{
    Affine2, CornerJoin, Curve, CurveKind, Drawing, Loop, Path, ShapeErrorKind, Shared, V2,
    trig::{log10, pow},
    v2,
};

use crate::support::{Rolls, arc, assert_close, assert_near, assert_refused, circle};

fn line(from: V2, to: V2) -> Curve {
    Curve::Line { from, to }
}

fn bezier([from, a, b, to]: [V2; 4]) -> Curve {
    Curve::Bezier { from, a, b, to }
}

/// y = x² from -1 to 1
fn bowl() -> Curve {
    let third = 1.0 / 3.0;
    bezier([
        v2(-1.0, 1.0),
        v2(-third, -third),
        v2(third, -third),
        v2(1.0, 1.0),
    ])
}

fn moved(c: Curve, m: Affine2) -> Curve {
    match c {
        Curve::Line { from, to } => line(m.point(from), m.point(to)),
        Curve::Bezier { from, a, b, to } => bezier([from, a, b, to].map(|p| m.point(p))),
        Curve::Arc { .. } => panic!("no test moves an arc"),
    }
}

#[test]
fn a_curve_knows_its_points_length_box_and_nearest_place() {
    let half = arc([v2(-2.0, 0.0), v2(0.0, 2.0), v2(2.0, 0.0)]);
    assert_eq!(half.kind(), CurveKind::Circle);
    assert_near(half.length(), 2.0 * PI, 1e-12);
    assert_close(half.at(0.5), 0.0, 2.0, 1e-12);
    assert_close(half.heading(0.5), 1.0, 0.0, 1e-12);
    let b = half.bounds();
    assert_close(b.low(), -2.0, 0.0, 1e-12);
    assert_close(b.high(), 2.0, 2.0, 1e-12);
    let on = half.nearest(v2(3.0, 3.0));
    assert_near(on.distance, 18f64.sqrt() - 2.0, 1e-12);
    assert_close(on.at, 2f64.sqrt(), 2f64.sqrt(), 1e-12);
    assert!(half.holds(v2(1.2, 1.6)));
    assert!(!half.holds(v2(1.2, 1.6001)) && !half.holds(v2(0.0, -2.0)));
    // below the arc the ends are nearest
    let below = half.nearest(v2(1.0, -5.0));
    assert_near(below.distance, 26f64.sqrt(), 1e-12);
    let bowl = bowl();
    assert_close(bowl.at(0.75), 0.5, 0.25, 1e-12);
    assert_near(bowl.bounds().low().y, 0.0, 1e-12);
    let five = 5f64.sqrt();
    assert_near(bowl.length(), five + log10(2.0 + five) * LN_10 / 2.0, 1e-10);
    // the parabola comes closest to (0, 1) at x² = 1/2
    assert_near(bowl.nearest(v2(0.0, 1.0)).distance, 0.75f64.sqrt(), 1e-12);
}

#[test]
fn the_nearest_place_is_found_however_close_others_are() {
    // four places at a right angle to the way lie within the first hundredth of this curve
    let hook = bezier([
        v2(0.225, -0.004875),
        v2(-9.775, 0.2534583333333333),
        v2(313.55833333333334, -14.488208333333333),
        v2(970.225, 955.770125),
    ]);
    assert!(hook.nearest(hook.at(0.005)).distance < 1e-9);
    assert!(hook.holds(hook.at(0.005)));
    // both sides of a flat ellipse are 0.1 mm apart here
    let flat = Curve::ellipse_arc(v2(0.0, 0.0), 1000.0, 1.0, -6.0, 200.0, 0.0).unwrap();
    for t in [0.001, 0.04, 0.05, 0.3] {
        assert!(flat.nearest(flat.at(t)).distance < 1e-9);
        assert!(flat.reversed().nearest(flat.at(t)).distance < 1e-9);
    }
    // the center of an ellipse is nearest to the ends of its short axis
    let wide = Curve::ellipse_arc(v2(1.0, 2.0), 3.0, 2.0, 10.0, 350.0, 0.0).unwrap();
    assert_near(wide.nearest(v2(1.0, 2.0)).distance, 2.0, 1e-12);
}

#[test]
fn no_sampled_point_is_nearer_than_the_nearest_place() {
    for seed in 1..=3 {
        let mut r = Rolls(seed * 6421 + 17);
        for i in 0..40 {
            let size = pow(10.0, r.between(-1.0, 2.5));
            let c = if i % 2 == 0 {
                let from = v2(r.between(-1.0, 1.0), 0.0);
                let a = v2(r.between(-size, size), r.between(-1.0, 1.0));
                let b = v2(r.between(-size, size), r.between(-size, size));
                bezier([from, a, b, v2(r.between(-size, size), 1.0)])
            } else {
                let start = r.between(-180.0, 180.0);
                let end = start + r.between(10.0, 359.0);
                let turn = r.between(0.0, 90.0);
                Curve::ellipse_arc(v2(0.0, 0.0), size, 1.0, start, end, turn).unwrap()
            };
            let on = c.at(r.between(0.0, 1.0));
            assert!(c.nearest(on).distance < 1e-9);
            let p = on + v2(r.between(-1.0, 1.0), r.between(-1.0, 1.0));
            let found = c.nearest(p).distance;
            for k in 0..=2000 {
                let there = c.at(f64::from(k) / 2000.0);
                assert!(there.distance_to(p) > found - 1e-9);
            }
        }
    }
}

#[test]
fn cut_pieces_add_up_to_the_curve() {
    let c = bezier([v2(0.0, 0.0), v2(1.0, 3.0), v2(4.0, -2.0), v2(5.0, 1.0)]);
    let parts = c.split(&[0.7, 0.2, 0.0, 1.0]);
    assert_eq!(parts.len(), 3);
    let sum: f64 = parts.iter().map(|p| p.length()).sum();
    assert_near(sum, c.length(), 1e-10);
    let p = c.at(0.45);
    assert_close(parts[1].at(0.5), p.x, p.y, 1e-12);
    let middle = c.trimmed(0.2, 0.7).unwrap();
    assert_near(middle.length(), parts[1].length(), 1e-12);
    assert_refused(c.trimmed(0.7, 0.2), ShapeErrorKind::Degenerate);
    assert_refused(c.trimmed(0.0, 1.5), ShapeErrorKind::Degenerate);
}

/// Checks the points that two curves share, in any order
#[track_caller]
fn assert_shares(c: Curve, d: Curve, points: &[V2]) {
    let found = c.meets(d);
    assert_eq!(found.len(), points.len(), "{found:?}");
    for p in points {
        let is_there = |f: &Shared| matches!(f, Shared::Point(q) if q.distance_to(*p) <= 1e-9);
        assert!(found.iter().any(is_there), "no {p:?} in {found:?}");
    }
}

#[test]
fn curves_meet_where_algebra_says() {
    let across = |y: f64| line(v2(-5.0, y), v2(5.0, y));
    let round = arc([v2(-1.0, 0.0), v2(0.0, 1.0), v2(1.0, 0.0)]);
    assert_shares(across(0.6), round, &[v2(-0.8, 0.6), v2(0.8, 0.6)]);
    // x² = y and x² + y² = 1
    let y = (5f64.sqrt() - 1.0) / 2.0;
    assert_shares(bowl(), round, &[v2(-y.sqrt(), y), v2(y.sqrt(), y)]);
    // the lines touch without crossing
    let touching = line(v2(-3.0, 1.0), v2(4.0, 1.0));
    assert_shares(touching, round, &[v2(0.0, 1.0)]);
    let above = line(v2(-3.0, 1.1), v2(4.0, 1.1));
    assert_shares(above, round, &[]);
    assert_near(above.gap(round), 0.1, 1e-12);
    // two parts of one line and of one circle
    let first = line(v2(0.0, 0.0), v2(4.0, 0.0));
    let Shared::Stretch { from, to } = first.meets(line(v2(6.0, 0.0), v2(1.0, 0.0)))[0] else {
        panic!("the lines run along each other");
    };
    assert_near(from, 0.25, 1e-12);
    assert_near(to, 1.0, 1e-12);
    let quarter = arc([v2(0.0, 1.0), v2(FRAC_1_SQRT_2, FRAC_1_SQRT_2), v2(1.0, 0.0)]);
    let Shared::Stretch { from, to } = round.meets(quarter)[0] else {
        panic!("the arcs run along each other");
    };
    assert_near(from, 0.5, 1e-9);
    assert_near(to, 1.0, 1e-9);
}

#[test]
fn the_search_for_a_meeting_ends_when_stored_ends_lie_beside_their_curve() {
    // joining close points may move an end by up to 0.00002 mm. Halving such an arc never brought
    // its first point any closer to its second
    let x = 5.0 + 1.9e-5;
    let arc = Curve::Arc {
        from: v2(x, 0.0),
        to: v2(0.0, 5.0),
        center: v2(0.0, 0.0),
        u: v2(5.0, 0.0),
        v: v2(0.0, 5.0),
        start: 0.0,
        sweep: FRAC_PI_2,
    };
    for lean in [0.0, 1e-6, 1e-4, 1e-2] {
        assert!(arc.meets(line(v2(x, -3.0), v2(x + lean, 0.0))).len() <= 1);
        let Shared::Point(p) = arc.meets(line(v2(5.0, -1.0), v2(4.0, 4.0)))[0] else {
            panic!("the line crosses the arc");
        };
        assert_near(p.len(), 5.0, 1e-9);
        assert_near(5.0 * (5.0 - p.x), p.y + 1.0, 1e-9);
    }
}

#[test]
fn no_sampled_points_of_two_curves_are_closer_than_their_distance() {
    for seed in 1..=3 {
        let mut r = Rolls(seed * 5237 + 29);
        for i in 0..30 {
            let mut curve = |k: u32| {
                let away = v2(12.0 * f64::from(k), 0.0);
                if (i + k).is_multiple_of(3) {
                    let (rx, end, turn) = (
                        r.between(1.0, 9.0),
                        r.between(20.0, 359.0),
                        r.between(0.0, 180.0),
                    );
                    Curve::ellipse_arc(away, rx, 1.0, 0.0, end, turn).unwrap()
                } else {
                    bezier(
                        [9.0, 20.0, 20.0, 9.0]
                            .map(|s| away + v2(r.between(-s, s), r.between(-s, s))),
                    )
                }
            };
            let (a, b) = (curve(0), curve(1));
            let gap = a.gap(b);
            for k in 0..=1000 {
                let there = a.nearest(b.at(f64::from(k) / 1000.0));
                assert!(there.distance > gap - 1e-9);
            }
            assert_near(b.gap(a), gap, 1e-6);
        }
    }
}

/// The smallest distance from places on `c` to `d`, on a grid that gets finer around the best place
fn sampled_gap(c: Curve, d: Curve) -> f64 {
    let (mut best, mut at, mut step) = (f64::INFINITY, 0.5, 0.0005);
    for _ in 0..3 {
        let around: f64 = at;
        for k in 0..=2000 {
            let t = (around + step * (f64::from(k) - 1000.0)).clamp(0.0, 1.0);
            let far = d.nearest(c.at(t)).distance;
            if far < best {
                (best, at) = (far, t);
            }
        }
        step /= 500.0;
    }
    best
}

#[test]
fn the_distance_of_two_curves_is_not_mistaken_for_a_place_where_they_are_only_close() {
    // stepping from curve to curve from 17 starts ended up to 0.003 mm too far away for each pair
    let pairs = [
        [
            (1.7277, 3.6047),
            (-18.6743, 12.231),
            (3.9707, 27.7424),
            (-7.0184, -5.9728),
            (-2.7838, 5.5864),
            (36.4925, -15.2838),
            (3.4251, 28.8089),
            (-0.5754, -8.0459),
        ],
        [
            (6.0272, 4.8343),
            (46.0159, 31.6349),
            (46.8003, -21.2744),
            (3.7086, -8.4958),
            (-0.218, -0.6297),
            (45.6792, 35.3774),
            (-10.8978, -32.0766),
            (4.4504, 7.1146),
        ],
        [
            (-8.836, 6.4874),
            (56.0874, -46.4867),
            (39.7813, 40.821),
            (-7.6093, 0.5261),
            (5.3264, -7.6002),
            (53.0113, -35.7214),
            (-19.4137, 16.9835),
            (1.4326, -8.4619),
        ],
    ];
    for pair in pairs {
        let [c0, c1, c2, c3, d0, d1, d2, d3] = pair.map(|(x, y)| v2(x, y));
        let (c, d) = (bezier([c0, c1, c2, c3]), bezier([d0, d1, d2, d3]));
        let gap = c.gap(d);
        assert!(gap > 0.1);
        assert_near(gap, sampled_gap(c, d), 1e-5);
        assert_near(d.gap(c), gap, 1e-5);
    }
    // curves side by side are equally far apart everywhere
    let first = |l: Loop| l.curves()[0];
    let (a, b) = (first(circle(20.0)), first(circle(19.5)));
    assert_near(a.gap(b), 0.5, 1e-9);
    assert_near(b.gap(a), 0.5, 1e-9);
}

#[test]
fn the_loop_of_a_curve_that_crosses_itself_counts_for_the_distance() {
    let c = bezier([v2(0.0, 0.0), v2(20.0, 10.0), v2(-18.0, 10.0), v2(3.0, 0.0)]);
    let up = line(v2(-9.0, 9.0), v2(9.0, 9.0));
    for turn in [0.0, 37.0, 111.0, 290.0] {
        let m = Affine2::turn(turn);
        let (a, b) = (moved(c, m), moved(up, m));
        // the highest place is halfway up between the middle points
        assert_near(a.gap(b), 9.0 - 7.5, 1e-6);
        assert_near(b.gap(a), sampled_gap(b, a), 1e-6);
    }
}

#[test]
fn curves_that_all_but_touch_still_have_a_distance() {
    let floor = line(v2(0.0, 0.0), v2(1.0, 0.0));
    for h in [1e-5, 1.9e-5, 3e-7] {
        assert_near(floor.gap(line(v2(0.0, h), v2(1.0, h))), h, 1e-12);
        // from the side, a circle comes as close as its lowest point
        let round = arc([v2(-0.5, 2.0 + h), v2(0.5, h), v2(1.5, 2.0 + h)]);
        let low = round.bounds().low().y;
        assert_near(floor.gap(round), low.max(0.0), 1e-7);
    }
    assert_eq!(floor.gap(line(v2(0.5, -1.0), v2(0.7, 1.0))), 0.0);
    assert_eq!(floor.gap(floor), 0.0);
}

#[test]
fn parts_of_curves_have_distances_of_their_own() {
    // from a search over all pairs of places in another language
    let c = bezier([v2(0.0, 0.0), v2(1.0, 3.0), v2(4.0, -2.0), v2(5.0, 1.0)]);
    let far = arc([v2(0.0, 9.0), v2(2.0, 5.0), v2(4.0, 9.0)]);
    let late = c.trimmed(0.6, 1.0).unwrap();
    let early = far.trimmed(0.0, 0.3).unwrap();
    assert_near(late.gap(far), 4.658910531638176, 1e-9);
    assert_near(c.gap(early), 5.000931000607402, 1e-9);
    assert_near(late.gap(early), 6.458117952763815, 1e-9);
}

/// The radius of the circle through the corners of a flat triangle: the ends of a chord, and a point
/// `rise` above its middle
fn radius_of(chord: f64, rise: f64) -> f64 {
    chord * chord / (8.0 * rise)
}

#[test]
fn every_curve_that_is_made_can_be_taken_again() {
    for (chord, rise) in [
        (100_000.0, 1e-4),
        (100_000.0, 1e3),
        (200.0, 0.01),
        (200.0, 4e-3),
        (1.0, 1.3e-7),
        (0.01, 1e-10),
    ] {
        let is_far = radius_of(chord, rise) > 1e6;
        let end = v2(chord, 0.0);
        let mut bent = Path::start(v2(0.0, 0.0)).unwrap();
        let through = bent.arc_through(v2(chord / 2.0, rise), end).map(drop);
        // the arc along the x axis that ends above it has the same radius
        let mut ahead = Path::start(v2(-chord, 0.0)).unwrap();
        ahead.line_to(v2(0.0, 0.0)).unwrap();
        let tangent = ahead.tangent_arc_to(v2(chord, 4.0 * rise)).map(drop);
        for (made, p) in [(through, bent), (tangent, ahead)] {
            if is_far {
                assert_refused(made, ShapeErrorKind::StraightArc);
            } else {
                made.unwrap();
                let mut p = p;
                p.line_to(v2(chord, -chord)).unwrap();
                let l = p.close().unwrap();
                assert_eq!(Loop::from_curves(l.curves()).unwrap().curves(), l.curves());
            }
        }
        if !is_far {
            let arc = Curve::arc_through(v2(0.0, 0.0), v2(chord / 2.0, rise), end).unwrap();
            assert_close(arc.at(0.5), chord / 2.0, rise, 1e-8);
        }
    }
}

#[test]
fn no_way_to_a_curve_leaves_a_number_out_of_reach() {
    let nearly = 9.99e5;
    let ring = Loop::circle(nearly).unwrap();
    // the center of a quarter goes out of reach before its ends do
    let quarter = Loop::sector(10.0, 0.0, 90.0, 0.0).unwrap();
    let aside = quarter.moved(Affine2::shift(-1_000_005.0, 0.0));
    assert_refused(aside, ShapeErrorKind::OutOfReach);
    assert_refused(ring.inset(-2e3), ShapeErrorKind::OutOfReach);
    // a slice whose round side has almost the largest radius
    let mut p = Path::start(v2(0.0, 0.0)).unwrap();
    p.line_to(v2(1000.0, 0.0)).unwrap();
    p.arc_through(v2(500.0, 1e6 / 8.0 / nearly), v2(0.0, 0.0))
        .unwrap();
    let slice = Drawing::filled(&[p.close().unwrap()]).unwrap();
    let grown = |by| slice.offset(by, CornerJoin::Round);
    assert!(grown(1.0).is_ok());
    assert_refused(grown(2e3), ShapeErrorKind::OutOfReach);
    // the ends of an ellipse lie farther away than its center
    let beyond = Curve::circle(v2(nearly, 0.0), 2e3);
    assert_refused(beyond, ShapeErrorKind::OutOfReach);
    let mut p = Path::start(v2(0.0, nearly)).unwrap();
    p.line_to(v2(nearly, 0.0)).unwrap();
    p.line_to(v2(nearly, nearly)).unwrap();
    p.line_to(v2(-nearly, nearly / 3.0)).unwrap();
    assert_refused(p.close_mirrored(), ShapeErrorKind::OutOfReach);
}
