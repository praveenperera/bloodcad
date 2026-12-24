//! Round bars between points, and the frames that they make

use std::f64::consts::PI;

use bloodcad_kernel::{
    BarRadius, BoxPosition, FrameBodies, FrameError, FrameErrorKind, FrameOptions, LayerHeight,
    ORIGIN, OverhangAngle, REACH, ShapeErrorKind, Solid, Tolerance, V3, block, frame, rod,
    rod_lean, trig, v3,
};

#[track_caller]
fn assert_near(found: f64, wanted: f64, off: f64) {
    assert!((found - wanted).abs() <= off, "{found} and not {wanted}");
}

#[track_caller]
fn assert_one_body(s: &Solid) {
    assert_eq!(s.self_crossing(), Ok(None));
    assert_eq!(s.shell_count(), 1);
}

fn even(points: &[V3], bars: &[(usize, usize)], radius: f64) -> Result<Solid, FrameError> {
    frame(
        points,
        bars,
        BarRadius::Even(radius),
        &FrameOptions::default(),
    )
}

fn centered(size: V3, at: V3) -> Solid {
    block(size, BoxPosition::Center(at)).unwrap()
}

const ALL_PAIRS: [(usize, usize); 6] = [(0, 1), (0, 2), (0, 3), (1, 2), (1, 3), (2, 3)];

/// Four points of equal distance from each other
fn tetra(size: f64) -> [V3; 4] {
    [
        v3(size, size, size),
        v3(-size, -size, size),
        v3(-size, size, -size),
        v3(size, -size, -size),
    ]
}

/// Three points in a row, 10 mm apart
const ROW: [V3; 3] = [ORIGIN, v3(10.0, 0.0, 0.0), v3(20.0, 0.0, 0.0)];

#[test]
fn a_rod_runs_between_its_points() {
    let (from, to) = (v3(1.0, 2.0, 3.0), v3(4.0, 6.0, 15.0));
    let r = rod(from, to, 0.5, Tolerance::STANDARD).unwrap();
    assert_near(r.volume(), PI * 0.25 * 13.0, 0.04);
    assert!(r.contains(v3(1.3, 2.4, 4.2)) && r.contains(v3(3.7, 5.6, 13.8)));
    assert!(!r.contains(v3(0.7, 1.6, 1.8)));
    for (to, radius) in [(ORIGIN, 1.0), (v3(0.0, 0.0, 1.0), 0.0)] {
        let refused = rod(ORIGIN, to, radius, Tolerance::STANDARD).unwrap_err();
        assert_eq!(refused.kind, ShapeErrorKind::Degenerate);
    }
}

#[test]
fn the_lean_of_a_rod_counts_from_upright() {
    let lean = |from: V3, to: V3| rod_lean(from, to).unwrap();
    assert_near(lean(ORIGIN, v3(0.0, 0.0, -4.0)), 0.0, 1e-9);
    assert_near(lean(v3(1.0, 1.0, 1.0), v3(4.0, 5.0, 6.0)), 45.0, 1e-9);
    assert_near(lean(ORIGIN, v3(-3.0, 0.0, 0.0)), 90.0, 1e-9);
    let nowhere = rod_lean(ORIGIN, ORIGIN).unwrap_err();
    assert_eq!(nowhere.kind, ShapeErrorKind::Degenerate);
}

#[test]
fn bars_between_four_points_have_a_ball_at_each() {
    let points = tetra(10.0);
    let s = even(&points, &ALL_PAIRS, 1.0).unwrap();
    assert_one_body(&s);
    // as many ways through as bars, less points, plus one
    assert_eq!(s.euler(), 2 - 2 * (6 - 4 + 1));
    for p in points {
        assert!(s.contains(p * 1.06) && !s.contains(p * 1.075));
    }
    for (a, b) in ALL_PAIRS {
        assert!(s.contains((points[a] + points[b]) * 0.5));
    }
    // each bar goes on for 0.57 mm in its balls of 1.15, which have caps of 1.01 mm3 in the bars.
    // Near the balls the bars also share up to 2 mm3 for each two that meet
    let most = 6.0 * PI * (800.0f64.sqrt() - 2.0 * 0.57) + 4.0 * 6.37 - 12.0 * 1.01;
    assert!(
        s.volume() < most && s.volume() > most - 12.0,
        "{}",
        s.volume()
    );
}

#[test]
fn each_bar_can_have_its_own_radius_and_the_balls_follow() {
    let made = |ball| {
        let options = FrameOptions {
            ball,
            ..FrameOptions::default()
        };
        frame(
            &ROW,
            &[(0, 1), (2, 1)],
            BarRadius::Each(&[1.0, 2.0]),
            &options,
        )
        .unwrap()
    };
    let s = made(None);
    assert_one_body(&s);
    let b = s.bounds();
    assert_near(b.low.x, -1.15, 0.02);
    assert_near(b.high.x, 22.3, 0.03);
    assert_near(b.size().z, 4.6, 0.04);
    for (x, y, is_inside) in [
        (5.0, 1.02, false),
        (5.0, 0.98, true),
        (15.0, 1.98, true),
        (15.0, 2.02, false),
    ] {
        assert_eq!(s.contains(v3(x, y, 0.0)), is_inside, "{x} {y}");
    }
    let large = made(Some(3.0)).bounds();
    assert_near(large.low.x, -3.0, 0.02);
    assert_near(large.high.x, 23.0, 0.02);
}

#[test]
fn bars_that_cross_without_a_point_join_there() {
    let points = [
        v3(-5.0, 0.0, 0.0),
        v3(5.0, 0.0, 0.0),
        v3(0.0, -5.0, 0.0),
        v3(0.0, 5.0, 0.0),
    ];
    let s = even(&points, &[(0, 1), (2, 3)], 1.0).unwrap();
    assert_one_body(&s);
    assert!(s.contains(ORIGIN));
}

#[test]
fn a_frame_ends_at_the_solid_that_trims_it() {
    let points = tetra(10.0);
    let whole = even(&points, &ALL_PAIRS, 1.0).unwrap();
    let room = centered(v3(20.0, 20.0, 20.0), ORIGIN);
    let options = FrameOptions {
        trim: Some(&room),
        ..FrameOptions::default()
    };
    let s = frame(&points, &ALL_PAIRS, BarRadius::Even(1.0), &options).unwrap();
    assert_one_body(&s);
    assert_near(s.bounds().high.x, 10.0, 1e-9);
    assert_near(s.bounds().low.z, -10.0, 1e-9);
    // each bar lies in a side of the cube around the points, so half of it stays, and an eighth of
    // each ball
    let half = 0.5 * whole.volume() - 4.0 * 0.375 * 6.37;
    assert_near(s.volume(), half, 3.0);
}

/// The feet and the tops of two posts
const POSTS: [V3; 4] = [
    ORIGIN,
    v3(0.0, 0.0, 9.0),
    v3(8.0, 0.0, 0.0),
    v3(8.0, 0.0, 9.0),
];

fn posts(bars: &[(usize, usize)], options: FrameOptions) -> Result<Solid, FrameError> {
    frame(&POSTS, bars, BarRadius::Even(1.0), &options)
}

#[test]
fn a_frame_in_several_bodies_needs_leave() {
    let apart = even(&POSTS, &[(0, 1), (2, 3)], 1.0).unwrap_err();
    assert_eq!(apart.kind, FrameErrorKind::Apart { point: 2 });
    assert_eq!(apart.place, Some(POSTS[2]));
    let several = FrameOptions {
        bodies: FrameBodies::Several,
        ..FrameOptions::default()
    };
    let two = posts(&[(0, 1), (2, 3)], several).unwrap();
    assert_eq!(two.shell_count(), 2);

    let arch = [(0, 1), (2, 3), (1, 3)];
    let low = centered(v3(20.0, 20.0, 8.0), v3(4.0, 0.0, 2.0));
    let trim = Some(&low);
    let cut = FrameOptions {
        trim,
        ..FrameOptions::default()
    };
    let cut_off = posts(&arch, cut).unwrap_err();
    assert_eq!(cut_off.kind, FrameErrorKind::CutOff);
    let at = cut_off.place.unwrap();
    assert!(at.z > 1.0 && at.z < 4.0, "{at:?}");
    assert!(at.x.abs() < 0.01 || (at.x - 8.0).abs() < 0.01, "{at:?}");
    let two = posts(&arch, FrameOptions { trim, ..several }).unwrap();
    assert_eq!(two.shell_count(), 2);

    let beside = centered(v3(1.0, 1.0, 1.0), v3(4.0, 0.0, 4.0));
    let trim = Some(&beside);
    let nothing = posts(&arch, FrameOptions { trim, ..several }).unwrap_err();
    assert_eq!(nothing.kind, FrameErrorKind::Nothing);
}

#[test]
fn a_trim_may_leave_one_body_of_several() {
    let trimmed = |room: &Solid| {
        let options = FrameOptions {
            trim: Some(room),
            ..FrameOptions::default()
        };
        posts(&[(0, 1), (2, 3)], options)
    };
    let one = trimmed(&centered(v3(6.0, 6.0, 20.0), ORIGIN)).unwrap();
    assert_one_body(&one);
    assert!(one.bounds().high.x < 1.2);
    // both were apart from the start, so nothing was cut off
    let both = trimmed(&centered(v3(30.0, 6.0, 4.0), ORIGIN)).unwrap_err();
    assert_eq!(both.kind, FrameErrorKind::Apart { point: 2 });
}

#[test]
fn a_bar_that_hangs_starts_in_the_air_however_steep_it_is() {
    // two posts with a V between their tops
    let points = [
        v3(0.0, 0.0, 1.2),
        v3(20.0, 0.0, 1.2),
        v3(0.0, 0.0, 25.0),
        v3(20.0, 0.0, 25.0),
        v3(10.0, 0.0, 8.0),
    ];
    let corner = v3(-10.0, -5.0, 0.0);
    let room = block(v3(40.0, 10.0, 40.0), BoxPosition::Corner(corner)).unwrap();
    let options = FrameOptions {
        trim: Some(&room),
        ..FrameOptions::default()
    };
    let bars = [(0, 2), (1, 3), (4, 2), (4, 3)];
    let s = frame(&points, &bars, BarRadius::Even(2.0), &options).unwrap();
    assert!(rod_lean(points[4], points[2]).unwrap() < 31.0);
    let starts = s.air_starts(
        OverhangAngle::new(40.0).unwrap(),
        LayerHeight::new(0.2).unwrap(),
    );
    assert_eq!(starts.len(), 1);
    assert_near(starts[0].bounds.low.z, 5.7, 0.1);
}

#[test]
fn errors_name_the_bar_or_the_point_and_its_place() {
    use FrameErrorKind as Kind;
    let refused = |points: &[V3], bars: &[(usize, usize)], kind: Kind, place: Option<V3>| {
        let e = even(points, bars, 1.0).unwrap_err();
        assert_eq!((e.kind, e.place), (kind, place));
    };
    let at = |x: f64| Some(v3(x, 0.0, 0.0));
    refused(&ROW, &[], Kind::Empty, None);
    let missing = Kind::NoPoint { bar: 1, point: 3 };
    refused(&ROW, &[(0, 1), (1, 3)], missing, None);
    refused(&ROW, &[(0, 1), (2, 2)], Kind::NoLength { bar: 1 }, at(20.0));
    let same = Kind::SameBar {
        first: 0,
        second: 2,
    };
    refused(&ROW, &[(0, 1), (1, 2), (1, 0)], same, at(5.0));
    refused(&ROW, &[(0, 1)], Kind::UnusedPoint { point: 2 }, at(20.0));
    let passes = Kind::PassesPoint { bar: 0, point: 1 };
    refused(&ROW, &[(0, 2), (0, 1)], passes, at(10.0));
    let close = [ORIGIN, v3(5.0, 0.0, 0.0), v3(5.0, 0.001, 0.0)];
    let same = Kind::SamePlace {
        first: 1,
        second: 2,
    };
    refused(&close, &[(0, 1), (0, 2)], same, at(5.0));
    let nowhere = [ORIGIN, v3(f64::NAN, 0.0, 0.0)];
    refused(&nowhere, &[(0, 1)], Kind::OutOfReach { point: 1 }, None);

    let two = [(0, 1), (1, 2)];
    let with = |radius: BarRadius, ball: Option<f64>| {
        let options = FrameOptions {
            ball,
            ..FrameOptions::default()
        };
        frame(&ROW, &two, radius, &options).unwrap_err()
    };
    for bad in [0.0, 0.01, f64::NAN, 2.0 * REACH] {
        let radii = [1.0, bad];
        let e = with(BarRadius::Each(&radii), None);
        assert_eq!((e.kind, e.place), (Kind::BadRadius { bar: 1 }, at(15.0)));
    }
    let count = Kind::BadCount { bars: 2, radii: 1 };
    assert_eq!(with(BarRadius::Each(&[1.0]), None).kind, count);
    for ball in [
        2.0 * REACH,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        -1.5,
        0.0,
    ] {
        let e = with(BarRadius::Even(1.0), Some(ball));
        assert_eq!(e.kind, Kind::BadBall);
    }
    let e = with(BarRadius::Each(&[1.0, 2.0]), Some(1.5));
    let Kind::SmallBall { point: 1, least } = e.kind else {
        panic!("{e}");
    };
    assert!(least > 2.0 && least < 2.2 && e.place == at(10.0), "{e}");
    let options = FrameOptions {
        ball: Some(least),
        ..FrameOptions::default()
    };
    assert_one_body(&frame(&ROW, &two, BarRadius::Each(&[1.0, 2.0]), &options).unwrap());
}

#[test]
fn points_closer_than_a_bar_is_thick_share_their_balls() {
    let points = [ORIGIN, v3(0.7, 0.0, 0.0), v3(10.0, 0.0, 0.0)];
    let s = even(&points, &[(0, 1), (1, 2)], 1.0).unwrap();
    assert_one_body(&s);
    assert_near(s.bounds().low.x, -1.15, 0.01);
}

#[test]
fn a_short_bar_keeps_its_width_between_small_balls() {
    // from bars that the balls cover to ones that show between them
    for ball in [1.06, 1.08, 1.15] {
        for step in 1..24 {
            let long = 0.06 * f64::from(step);
            let options = FrameOptions {
                ball: Some(ball),
                ..FrameOptions::default()
            };
            let points = [ORIGIN, v3(long, 0.0, 0.0)];
            let s = frame(&points, &[(0, 1)], BarRadius::Even(1.0), &options).unwrap();
            assert_one_body(&s);
            for i in 0..=8 {
                for turn in 0..12 {
                    let (sin, cos) = trig::sin_cos(0.5 * f64::from(turn));
                    let p = v3(long * f64::from(i) / 8.0, 0.985 * cos, 0.985 * sin);
                    assert!(s.contains(p), "{ball} {long} {p:?}");
                }
            }
        }
    }
}

#[test]
fn a_lattice_of_some_hundred_bars_is_one_body() {
    let mut points = Vec::new();
    let mut bars = Vec::new();
    for [x, y, z] in (0..64).map(|i| [i / 16, i / 4 % 4, i % 4]) {
        let i = points.len();
        points.push(v3(x as f64, y as f64, z as f64) * 10.0);
        let onward = [(x, 16), (y, 4), (z, 1)];
        bars.extend(
            onward
                .iter()
                .filter(|(at, _)| *at < 3)
                .map(|(_, by)| (i, i + by)),
        );
    }
    let options = FrameOptions {
        tolerance: Tolerance::new(0.05, 15.0).unwrap(),
        ..FrameOptions::default()
    };
    let s = frame(&points, &bars, BarRadius::Even(1.2), &options).unwrap();
    assert_eq!(bars.len(), 144);
    assert_one_body(&s);
    assert_eq!(s.euler(), 2 * (64 - 144));
}
