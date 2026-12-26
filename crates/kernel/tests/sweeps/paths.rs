//! Sweeps along bends, corners, rings and screw lines, judged against their exact walls

use std::f64::consts::PI;

use feruscad_kernel::trig::{hypot, sin_cos, sin_cos_degrees};
use feruscad_kernel::{
    Affine, Direction, ExtrudeOptions, Hand, LoftOptions, Loop, ORIGIN, Path, Plane, PlaneName,
    Profile, RoundOptions, Section, ShapeErrorKind, Solid, Surface, SweepChange, SweepError,
    SweepFrame, SweepOptions, SweepSize, SweepTwist, Tolerance, TurnOptions, V3, Wire, cylinder,
    extrude_beveled, extrude_shaped, loft_shaped, sweep, sweep_between, v2, v3,
};

use super::support::{
    assert_near, assert_shape, at_height, bar, circle, disc, farthest_off, filled, holed, refused,
    sound, stop, tolerance, up,
};

fn plain() -> SweepOptions {
    SweepOptions::default()
}

fn within(tolerance: Tolerance) -> SweepOptions {
    SweepOptions {
        tolerance,
        ..plain()
    }
}

fn helix(hand: Hand) -> Wire {
    Wire::helix(5.0, 12.0, 8.0, hand, TurnOptions::default()).unwrap()
}

/// Lines through places on the x-y plane
fn flat(points: &[(f64, f64)]) -> Wire {
    let points: Vec<V3> = points.iter().map(|&(x, y)| v3(x, y, 0.0)).collect();
    Wire::lines(&points).unwrap()
}

#[test]
fn a_bevel_runs_around_both_ends_of_a_plate() {
    let beveled =
        |height, bevel| extrude_beveled(&bar(10.0, 8.0), height, bevel, Tolerance::STANDARD);
    // two frusta around a straight middle
    let end = 0.5 / 3.0 * (80.0 + 63.0 + (80.0 * 63.0f64).sqrt());
    assert_near(sound(beveled(3.0, 0.5)).volume(), 160.0 + 2.0 * end, 0.01);
    assert_eq!(refused(beveled(1.0, 0.5)), SweepError::TooLarge);
    // a bevel that rounding makes of 0 is none, and one that is negative or too small to see is a
    // mistake
    for bevel in [0.0, 1e-17, -1e-17] {
        assert_near(beveled(2.0, bevel).unwrap().volume(), 160.0, 1e-9);
    }
    for bevel in [-1.0, -1e-6, 1e-6, f64::NAN] {
        assert_eq!(refused(beveled(2.0, bevel)), SweepError::TooLarge);
    }
}

#[test]
fn pipes_along_bends_have_the_volume_that_pappus_gives() {
    let q = 6.0 * 0.5f64.sqrt();
    let (from, to) = (v3(10.0, 0.0, 0.0), v3(16.0, 6.0, 0.0));
    let path = Wire::joined(&[
        Wire::line(ORIGIN, from).unwrap(),
        Wire::arc_through(from, v3(10.0 + q, 6.0 - q, 0.0), to).unwrap(),
        Wire::line(to, v3(16.0, 10.0, 0.0)).unwrap(),
    ])
    .unwrap();
    let tube = holed(circle(2.0), circle(1.5));
    let pipe = sound(sweep(&tube, &path, &within(tolerance(0.0005, 3.0))));
    let length = 14.0 + 3.0 * PI;
    assert_near(path.length(), length, 1e-3);
    assert_near(pipe.volume(), PI * 1.75 * length, 0.15);
    assert_eq!(pipe.euler(), 0);
    assert_near(pipe.bounds().high.x, 18.0, 1e-3);
    assert_near(pipe.bounds().high.z, 2.0, 1e-9);
}

#[test]
fn sharp_corners_are_mitered_and_closed_paths_have_no_ends() {
    let bar = bar(2.0, 1.0);
    let ell = flat(&[(0.0, 0.0), (10.0, 0.0), (10.0, 8.0)]);
    let ell = sweep(&bar, &ell, &plain()).unwrap();
    // the miter keeps area times the length of the middle line
    assert_near(ell.volume(), 36.0, 1e-9);
    assert_near(ell.bounds().high.x, 11.0, 1e-9);
    assert_eq!(ell.triangle_count(), 20);
    let around = [(0.0, 0.0), (10.0, 0.0), (10.0, 8.0), (0.0, 8.0), (0.0, 0.0)];
    let frame = sound(sweep(&bar, &flat(&around), &plain()));
    assert_near(frame.volume(), 72.0, 1e-9);
    assert_eq!(frame.euler(), 0);
    let b = frame.bounds();
    assert_near(b.low.x, -1.0, 1e-9);
    assert_near(b.high.z - b.low.z, 1.0, 1e-9);
    // a closed path out of plane, where the profile has to turn a little to meet its start
    let crown = [
        v3(10.0, 0.0, 0.0),
        v3(0.0, 10.0, 3.0),
        v3(-10.0, 0.0, 0.0),
        v3(0.0, -10.0, 3.0),
    ];
    let crown = Wire::ring_through(&crown).unwrap();
    let ring = sound(sweep(&bar, &crown, &plain()));
    assert_eq!(ring.euler(), 0);
    assert_near(ring.volume(), 2.0 * crown.length(), 0.2);
}

#[test]
fn frames_along_a_screw_line_point_up_at_a_guide_or_into_the_bend() {
    let coil = helix(Hand::Right);
    let framed = |frame| SweepOptions { frame, ..plain() };
    let options = framed(SweepFrame::Upright(Direction::Z));
    let spring = sound(sweep(&filled(circle(1.0)), &coil, &options));
    let way = 2.4 * hypot(16.0 * PI, 5.0);
    assert_near(coil.length(), way, 0.1);
    assert_near(spring.volume(), PI * way, 3.0);
    assert_near(spring.bounds().high.x, 9.0, 0.01);
    // sketch x points at the axis, so a flat strip faces it all the way around
    let strip = bar(0.5, 2.0);
    let options = framed(SweepFrame::Toward(up(12.0)));
    let band = sound(sweep(&strip, &coil, &options));
    assert_near(band.bounds().high.x, 8.25, 0.01);
    let options = SweepOptions {
        frame: SweepFrame::Bending,
        ..within(tolerance(0.0005, 2.0))
    };
    let left = sound(sweep(&strip, &helix(Hand::Left), &options));
    assert_near(left.volume(), way, 0.1);
}

#[test]
fn tight_bends_paths_that_turn_back_and_open_seams_are_refused() {
    let wide = filled(circle(3.0));
    let tight = Wire::arc_through(ORIGIN, v3(1.0, 1.0, 0.0), v3(0.0, 2.0, 0.0)).unwrap();
    let e = refused(sweep(&wide, &tight, &plain()));
    assert!(matches!(e, SweepError::TightBend { .. }), "{e:?}");
    let back = flat(&[(0.0, 0.0), (9.0, 0.0), (1.0, 0.0)]);
    let e = refused(sweep(&wide, &back, &plain()));
    assert_eq!(e, SweepError::TurnsBack { along: 9.0 });
    let bar = bar(2.0, 1.0);
    let ring = flat(&[(0.0, 0.0), (20.0, 0.0), (0.0, 20.0), (0.0, 0.0)]);
    let twisted = SweepOptions {
        twist: SweepTwist::Total(90.0),
        ..plain()
    };
    let e = refused(sweep(&bar, &ring, &twisted));
    assert_eq!(e, SweepError::BadAngle);
    // a pipe that crosses its own way
    let eight = [
        (0.0, 0.0),
        (20.0, 0.0),
        (20.0, 10.0),
        (10.0, 10.0),
        (10.0, -10.0),
    ];
    let e = refused(sweep(&bar, &flat(&eight), &plain()));
    assert!(matches!(e, SweepError::MeetsItself { .. }), "{e:?}");
}

#[test]
fn sweeps_change_their_profile_and_twist_on_the_way() {
    let path = up(12.0);
    let (square, small) = (bar(6.0, 6.0), bar(4.0, 4.0));
    let halved = SweepOptions {
        size: SweepSize::To(0.5),
        ..plain()
    };
    let cone = sweep(&square, &path, &halved).unwrap();
    assert_near(cone.volume(), 4.0 * (36.0 + 9.0 + 18.0), 1e-9);
    let twisted = SweepOptions {
        twist: SweepTwist::Total(45.0),
        ..within(tolerance(0.001, 2.0))
    };
    let turned = sound(sweep(&square, &path, &twisted));
    assert_near(turned.volume(), 432.0, 0.3);
    let stops = [stop(&square, 0.0), stop(&small, 0.5), stop(&square, 1.0)];
    let fine = within(tolerance(0.0005, 8.0));
    let waist = sound(sweep_between(&stops, &path, SweepChange::SMOOTH, &fine));
    // half widths follow 2 + u^2 for u from -1 to 1
    let wanted = 4.0 * 12.0 * (4.0 + 4.0 / 3.0 + 0.2);
    assert_near(waist.volume(), wanted, 0.12);
    let straight = |stops: &[_]| sweep_between(stops, &path, SweepChange::Straight, &plain());
    let ruled = straight(&stops).unwrap();
    assert_near(ruled.volume(), 2.0 * 2.0 * (36.0 + 16.0 + 24.0), 1e-9);
    let e = refused(straight(&[stop(&square, 0.5)]));
    assert_eq!(e, SweepError::Mismatch);
    // stops may lie close together
    let near_by = [
        stop(&square, 0.0),
        stop(&square, 0.00001),
        stop(&square, 1.0),
    ];
    assert_near(straight(&near_by).unwrap().volume(), 432.0, 1e-9);
}

#[test]
fn a_smooth_sweep_that_swings_past_its_outlines_is_refused_at_that_place() {
    let path = up(12.0);
    let (wide, small) = (bar(6.0, 6.0), bar(3.0, 3.0));
    let stops = [stop(&wide, 0.0), stop(&wide, 0.5), stop(&small, 1.0)];
    let swept = |change| sweep_between(&stops, &path, change, &plain());
    // half the width follows 3 + 1.5 t - 3 t^2, and the corners move by the root of 2 more
    match refused(swept(SweepChange::SMOOTH)) {
        SweepError::Bulges { at, by, .. } => {
            assert_near(by, 0.1875 * 2f64.sqrt(), 1e-4);
            assert_near(at.z, 3.0, 0.1);
            assert_near(at.x, 0.0, 0.0);
        }
        e => panic!("{e:?}"),
    }
    let allowed = sound(swept(SweepChange::Smooth { bulge: 0.27 }));
    assert_near(allowed.bounds().high.x, 3.1875, 0.01);
    let eased = swept(SweepChange::Eased).unwrap();
    assert_near(eased.bounds().high.x, 3.0, 1e-9);
    let e = refused(swept(SweepChange::Smooth { bulge: -0.1 }));
    assert_eq!(e, SweepError::BadSize);
}

#[test]
fn smooth_sweeps_go_through_equal_outlines() {
    // the points of these circles turn to the best fit, so equal ones differ in their last digits
    for radius in [8.3, 11.7, 13.0, 16.9, 19.1] {
        let (wide, small) = (filled(circle(radius)), filled(circle(0.5 * radius)));
        let stops = [
            stop(&wide, 0.0),
            stop(&wide, 0.3),
            stop(&small, 0.7),
            stop(&small, 1.0),
        ];
        let change = SweepChange::Smooth { bulge: radius };
        let made = sound(sweep_between(&stops, &up(60.0), change, &plain()));
        // the walls swing as far past one circle as past the other
        let bounds = made.bounds();
        let past = bounds.high.x - radius;
        assert!(past > 0.01 * radius && past < 0.1 * radius, "{past}");
        assert_eq!((bounds.low.z, bounds.high.z), (0.0, 60.0));
        assert!(made.triangle_count() < 20_000, "{}", made.triangle_count());
    }
}

/// The middles of `count` equal parts of the way from 0 to 1
fn middles(count: i32) -> impl Iterator<Item = f64> {
    (0..count).map(move |i| (f64::from(i) + 0.5) / f64::from(count))
}

#[test]
fn a_wall_of_wide_outlines_that_turn_stays_within_the_tolerance() {
    let fine = tolerance(0.01, 5.0);
    let wide = bar(100.0, 60.0);
    let screwed: Vec<V3> = middles(23)
        .flat_map(|t| {
            let turn = Affine::turn_z(90.0 * t);
            [-37.0, 0.0, 20.0].map(|x| turn.point(v3(x, 30.0, 20.0 * t)))
        })
        .collect();
    let options = SweepOptions {
        twist: SweepTwist::Total(90.0),
        ..within(fine)
    };
    let stops = [stop(&wide, 0.0), stop(&wide, 1.0)];
    let between = sweep_between(&stops, &up(20.0), SweepChange::Straight, &options);
    assert!(farthest_off(&sound(between), &screwed) <= 0.011);
    // straight lines from each side of a square to the same side of one turned by 45 degrees
    let square = bar(10.0, 10.0);
    let above = Affine::turn_z(45.0).then(Affine::shift(v3(0.0, 0.0, 10.0)));
    let mut ruled = Vec::new();
    for i in 0..=10 {
        for x in [-3.3, 0.0, 4.0] {
            let low = v3(x, 5.0, 0.0);
            ruled.push(low + (above.point(low) - low) * (f64::from(i) / 10.0));
        }
    }
    let sections = [
        at_height(&square, 0.0),
        Section {
            profile: square.clone(),
            place: above,
        },
    ];
    let options = LoftOptions {
        tolerance: fine,
        ..LoftOptions::default()
    };
    let turned = sound(loft_shaped(&sections, &options));
    assert!(farthest_off(&turned, &ruled) <= 0.011);
    // at share s of the height the area is 100 ((1 - s)^2 + s^2 + 2 s (1 - s) cos 45)
    assert_near(turned.volume(), 1000.0 * (2.0 + 0.5f64.sqrt()) / 3.0, 1.0);
}

#[test]
fn a_tube_along_a_long_ellipse_stays_within_the_tolerance() {
    // its tight ends take up few of its angles
    let mut far = Vec::new();
    for t in middles(30) {
        let (s, c) = sin_cos(t * PI / 2.0);
        let out = v3(10.0 * c, 100.0 * s, 0.0).unit();
        for way in [out, out * -1.0] {
            far.push(v3(100.0 * c, 10.0 * s, 0.0) + way * 0.1);
        }
    }
    let path = Wire::ellipse(100.0, 10.0, TurnOptions::default()).unwrap();
    let oval = sound(sweep(&filled(circle(0.1)), &path, &plain()));
    assert!(farthest_off(&oval, &far) <= 0.011);
}

/// The sharpest angle in degrees between two triangles that share an edge of the walls, and how many
/// such edges there are. Leaves out the level ends
fn sharpest(s: &Solid) -> (f64, usize) {
    let (mut most, mut seen) = (0.0f64, 0);
    for (h, &g) in s.pair().numbered() {
        let [own, other] = [h, g].map(|x| s.normal(x.triangle()).unit());
        if own.z.abs() > 0.99 || other.z.abs() > 0.99 {
            continue;
        }
        let sine = own.cross(other).len();
        most = most.max(feruscad_kernel::trig::atan2(sine, own.dot(other)));
        seen += 1;
    }
    (most.to_degrees(), seen)
}

#[test]
fn a_wall_between_unlike_outlines_turns_by_no_more_than_a_facet_may() {
    let options = SweepOptions {
        up: Direction::Y,
        ..plain()
    };
    // the way along an oval differs by up to 32 degrees from the one along a circle at the same share.
    // Seen from above the two walls of the first pair cross, and those of the second do not
    for (r, a, b, height) in [(12.0, 7.0, 22.0, 60.0), (10.9, 10.8, 23.2, 35.4)] {
        let round = filled(circle(r));
        let oval = filled(Loop::ellipse(a, b).unwrap());
        let stops = [stop(&round, 0.0), stop(&oval, 1.0)];
        let swept = |change| sweep_between(&stops, &up(height), change, &options);
        let sections = [at_height(&round, 0.0), at_height(&oval, height)];
        let lofted = loft_shaped(&sections, &LoftOptions::default());
        // the mean of the squared shares of the way from one outline to the other
        for (s, square) in [
            (swept(SweepChange::Straight), 1.0 / 3.0),
            (lofted, 1.0 / 3.0),
            (swept(SweepChange::Eased), 13.0 / 35.0),
        ] {
            let s = sound(s);
            let (most, seen) = sharpest(&s);
            // two turns meet at a corner, the one around the outline and the one along the wall
            assert!(seen > 1000 && most < 16.0, "{most} of {seen}");
            let mixed = square * (r * r + a * b) + (0.5 - square) * r * (a + b);
            let wanted = PI * height * mixed;
            assert_near(s.volume(), wanted, 0.003 * wanted);
        }
    }
}

#[test]
fn a_part_placed_on_a_path_stands_along_it() {
    let at = [v3(10.0, 0.0, 0.0), v3(0.0, 10.0, 0.0), v3(-10.0, 0.0, 0.0)];
    let path = Wire::arc_through(at[0], at[1], at[2]).unwrap();
    let pin = cylinder(1.0, 4.0, RoundOptions::default()).unwrap();
    // at the top of the half circle the path runs along -x
    let b = pin.placed_along(&path, 0.5, Direction::Z).unwrap().bounds();
    assert_near(b.low.x, -4.0, 1e-3);
    assert_near(b.high.x, 0.0, 1e-3);
    assert_near(b.high.y, 11.0, 1e-3);
    let e = refused(pin.placed_along(&path, 1.5, Direction::Z));
    assert_eq!(e, SweepError::Mismatch);
}

#[test]
fn a_curved_change_of_size_stays_within_the_tolerance() {
    let square = bar(100.0, 100.0);
    let grown = |size| {
        let options = SweepOptions { size, ..plain() };
        sweep(&square, &up(100.0), &options).unwrap()
    };
    let bell = grown(SweepSize::EasedTo(3.0));
    let wall: Vec<V3> = (0..=100)
        .map(|i| f64::from(i) / 100.0)
        .map(|t| {
            let eased = t * t * (3.0 - 2.0 * t);
            v3(50.0 * (1.0 + 2.0 * eased), 0.0, 100.0 * t)
        })
        .collect();
    assert!(farthest_off(&bell, &wall) < 0.0101);
    // even walls need no rings between
    assert_eq!(grown(SweepSize::To(3.0)).triangle_count(), 12);
}

#[test]
fn a_twist_beyond_reason_is_refused() {
    let bar = bar(10.0, 4.0);
    let options = SweepOptions {
        twist: SweepTwist::Total(90_000.0),
        ..plain()
    };
    let stops = [stop(&bar, 0.0), stop(&bar, 1.0)];
    for made in [
        sweep_between(&stops, &up(20.0), SweepChange::SMOOTH, &options),
        sweep(&bar, &up(20.0), &options),
    ] {
        assert_shape(refused(made), ShapeErrorKind::TooFine);
    }
}

#[test]
fn a_twist_while_the_size_changes_stays_within_the_tolerance() {
    // a twist of 10 degrees while the size grows to three times
    let large = bar(100.0, 100.0);
    let wall: Vec<V3> = middles(60)
        .flat_map(|t| {
            let (turn, size) = (Affine::turn_z(10.0 * t), 1.0 + 2.0 * t);
            [50.0, 11.0, -30.0].map(|x| turn.point(v3(x * size, 50.0 * size, 100.0 * t)))
        })
        .collect();
    let options = SweepOptions {
        size: SweepSize::To(3.0),
        twist: SweepTwist::Total(10.0),
        ..plain()
    };
    let swept = sweep(&large, &up(100.0), &options).unwrap();
    assert!(farthest_off(&swept, &wall) <= 0.0105);
    let options = ExtrudeOptions {
        end_scale: 3.0,
        twist: 10.0,
        ..ExtrudeOptions::default()
    };
    let prism = extrude_shaped(&large, 100.0, &options).unwrap();
    assert!(farthest_off(&prism, &wall) <= 0.0105);
}

/// Sweeps a square along a slight bend in the x-z plane, with a radius of 200 around x = 200
fn check_bend(scale: f64, twist: f64) {
    let on_bend = |a: f64| {
        let (s, c) = sin_cos(a);
        v3(200.0 - 200.0 * c, 0.0, 200.0 * s)
    };
    let path = Wire::arc_through(on_bend(0.0), on_bend(0.1), on_bend(0.2)).unwrap();
    let corners = [
        v3(10.0, 10.0, 0.0),
        v3(-10.0, 10.0, 0.0),
        v3(10.0, 1.5, 0.0),
        v3(-3.0, -10.0, 0.0),
    ];
    let points: Vec<V3> = middles(60)
        .flat_map(|t| {
            let (s, c) = sin_cos(0.2 * t);
            let (turn, size) = (Affine::turn_z(twist * t), 1.0 + (scale - 1.0) * t);
            corners.map(|p| {
                let p = turn.point(p * size);
                on_bend(0.2 * t) + v3(p.x * c, p.y, -p.x * s)
            })
        })
        .collect();
    let options = SweepOptions {
        twist: SweepTwist::Total(twist),
        up: Direction::Y,
        ..plain()
    };
    let grown = SweepOptions {
        size: SweepSize::To(scale),
        ..options.clone()
    };
    let stops = [
        stop(&bar(20.0, 20.0), 0.0),
        stop(&bar(20.0 * scale, 20.0 * scale), 1.0),
    ];
    for made in [
        sweep(&bar(20.0, 20.0), &path, &grown),
        sweep_between(&stops, &path, SweepChange::SMOOTH, &options),
    ] {
        let off = farthest_off(&made.unwrap(), &points);
        assert!(off <= 0.0105, "{off}");
    }
}

#[test]
fn a_growing_sweep_along_a_bend_stays_within_the_tolerance() {
    check_bend(3.0, 0.0);
}

#[test]
fn a_twisted_sweep_along_a_bend_stays_within_the_tolerance() {
    check_bend(1.0, 60.0);
}

#[test]
fn a_growing_and_twisted_sweep_along_a_bend_stays_within_the_tolerance() {
    check_bend(3.0, 60.0);
}

#[test]
fn a_drawing_with_a_hole_goes_along_a_path_that_was_drawn_on_a_plane() {
    // 10 mm straight, a quarter of a turn of 8 mm and 5 mm straight, drawn on the plane y = 3
    let mut way = Path::start(v2(0.0, 0.0)).unwrap();
    way.line_to(v2(10.0, 0.0)).unwrap();
    way.tangent_arc_to(v2(18.0, 8.0)).unwrap();
    way.line_to(v2(18.0, 13.0)).unwrap();
    let wire = way.on(Plane::named(PlaneName::Xz, 3.0).unwrap()).unwrap();
    let ring = disc(2.0).cut(&disc(1.0)).unwrap();
    let options = within(tolerance(0.001, 3.0));
    let tube = sound(sweep(&ring.profiles()[0], &wire, &options));
    // the middle of the ring runs on the wire
    assert_near(tube.volume(), 3.0 * PI * (15.0 + 4.0 * PI), 0.5);
    assert_eq!(tube.euler(), 0);
}

#[test]
fn a_pipe_from_round_to_oval_bends_no_sharper_than_its_facets() {
    let oval = |a, b| -> Profile { filled(Loop::ellipse(a, b).unwrap()) };
    let options = SweepOptions {
        up: Direction::Y,
        ..plain()
    };
    for wide in [13.0, 15.0, 22.0] {
        let stops = [stop(&oval(12.0, 12.0), 0.0), stop(&oval(7.0, wide), 1.0)];
        let pipe = sweep_between(&stops, &up(40.0), SweepChange::SMOOTH, &options).unwrap();
        // the default tolerance allows 10 degrees in each outline, and the change between two rings
        // adds a little
        let (most, _) = sharpest(&pipe);
        assert!(most < 14.0, "{most}");
    }
}

#[test]
fn a_ring_follows_a_function_that_closes() {
    let crown = Wire::along(0.0, 360.0, Tolerance::STANDARD, |a| {
        let (s, c) = sin_cos_degrees(a);
        let (wave, _) = sin_cos_degrees(5.0 * a);
        v3(20.0 * c, 20.0 * s, 2.0 * wave)
    });
    let crown = crown.unwrap();
    assert!(crown.is_closed());
    let ring = sound(sweep(&filled(circle(1.0)), &crown, &plain()));
    assert_eq!(ring.euler(), 0);
    // one round of the bar
    assert_near(ring.volume(), PI * crown.length(), 0.01 * ring.volume());
}

#[test]
fn a_bar_follows_a_function_that_starts_slowly() {
    let slow = Wire::along(0.0, 1.0, Tolerance::STANDARD, |t| {
        v3(t * t * t * t * t * t, 0.0, 0.0)
    });
    let slow = slow.unwrap();
    let rod = sweep(&filled(circle(1.0)), &slow, &plain()).unwrap();
    assert_near(rod.volume(), PI, 0.02);
}

#[test]
fn a_coil_is_one_free_face_between_its_ends() {
    for hand in [Hand::Right, Hand::Left] {
        let made = sound(sweep(&filled(circle(1.5)), &helix(hand), &plain()));
        let t = made.topology().unwrap();
        assert_eq!(t.faces().len(), 3);
        let [wall] = t
            .faces()
            .iter()
            .filter(|f| f.surface() == Surface::Free)
            .collect::<Vec<_>>()[..]
        else {
            panic!("the wall is not one free face");
        };
        // it is on record, so nobody looks for cylinders in thousands of facets
        assert!(wall.is_exact());
    }
}

#[test]
fn a_bar_on_a_table_stays_flat_above_and_below() {
    let way = Wire::through(&[
        ORIGIN,
        v3(20.0, 6.0, 0.0),
        v3(40.0, 0.0, 0.0),
        v3(60.0, 9.0, 0.0),
    ])
    .unwrap();
    let made = sound(sweep(&bar(4.0, 2.0), &way, &plain()));
    let walls = made.topology().unwrap();
    let mut levels: Vec<f64> = Vec::new();
    let mut free = 0;
    for f in walls.faces() {
        match f.surface() {
            Surface::Flat { through, outward } if outward.vector().z.abs() > 0.5 => {
                levels.push(through.z * outward.vector().z);
            }
            Surface::Free => free += 1,
            _ => {}
        }
    }
    assert_eq!(levels, [1.0, 1.0]);
    assert_eq!((walls.faces().len(), free), (6, 2));
}

#[test]
fn a_straight_piece_beside_a_curve_keeps_its_cylinder() {
    let leg = Wire::line(v3(-30.0, 0.0, 0.0), ORIGIN).unwrap();
    let bend = Wire::bezier(&[
        ORIGIN,
        v3(15.0, 0.0, 0.0),
        v3(30.0, 5.0, 8.0),
        v3(40.0, 20.0, 10.0),
    ])
    .unwrap();
    let way = Wire::joined(&[leg, bend]).unwrap();
    let made = sound(sweep(&filled(circle(3.0)), &way, &plain()));
    let t = made.topology().unwrap();
    assert_eq!(t.faces().len(), 4);
    let radii: Vec<f64> = t
        .faces()
        .iter()
        .filter_map(|f| match f.surface() {
            Surface::Cylinder { radius, .. } => Some(radius),
            _ => None,
        })
        .collect();
    let [radius] = radii[..] else {
        panic!("{radii:?}");
    };
    assert_near(radius, 3.0, 1e-6);
}

#[test]
fn a_ring_along_a_free_curve_is_one_face() {
    let places = [
        v3(20.0, 0.0, 0.0),
        v3(0.0, 15.0, 3.0),
        v3(-20.0, 0.0, 0.0),
        v3(0.0, -15.0, 3.0),
    ];
    let made = sound(sweep(
        &filled(circle(2.0)),
        &Wire::ring_through(&places).unwrap(),
        &plain(),
    ));
    let t = made.topology().unwrap();
    let surfaces: Vec<Surface> = t.faces().iter().map(|f| f.surface()).collect();
    assert_eq!(surfaces, [Surface::Free]);
}
