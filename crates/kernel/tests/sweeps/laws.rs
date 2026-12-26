//! Twists and sizes that change along the path

use std::f64::consts::{PI, TAU};

use feruscad_kernel::trig::sin_cos_degrees;
use feruscad_kernel::{
    Affine, Direction, Hand, Loop, ORIGIN, Profile, SizeStop, SweepChange, SweepError, SweepFrame,
    SweepOptions, SweepSize, SweepStop, SweepTwist, SweepWall, TurnOptions, TwistStop, V3, Wire,
    sweep, sweep_between, v2, v3,
};

use super::support::{
    STANDARD, arc, assert_near, bar, circle, elbow, farthest_off, filled, in_hundredths, polygon,
    refused, rounded, sound, stop, tolerance, up,
};

fn sizes(all: &[(f64, f64, f64)]) -> Vec<SizeStop> {
    all.iter()
        .map(|&(at, x, y)| SizeStop { at, x, y })
        .collect()
}

fn twists(all: &[(f64, f64)]) -> Vec<TwistStop> {
    all.iter()
        .map(|&(at, degrees)| TwistStop { at, degrees })
        .collect()
}

/// Upward, with sketch x along x
fn upright() -> SweepOptions {
    SweepOptions {
        up: Direction::Y,
        ..SweepOptions::default()
    }
}

#[test]
fn a_twist_follows_its_own_law_along_the_path() {
    let bar = bar(20.0, 4.0);
    let fine = tolerance(0.005, 4.0);
    let twisted = |twist| {
        let options = SweepOptions {
            twist,
            tolerance: fine,
            ..SweepOptions::default()
        };
        sweep(&bar, &up(50.0), &options)
    };
    let stops = twists(&[(0.0, 0.0), (0.4, 90.0), (1.0, 90.0)]);
    // the angle in degrees at a quarter of the way for each law
    for (twist, degrees) in [
        (SweepTwist::Total(80.0), 20.0),
        (SweepTwist::Eased(80.0), 80.0 * 5.0 / 32.0),
        (SweepTwist::PerMm(-2.0), -25.0),
        (SweepTwist::Stops(stops), 72.59765625),
    ] {
        let made = sound(twisted(twist));
        assert_near(made.volume(), 80.0 * 50.0, 1.0);
        let there = Affine::turn_z(degrees).then(Affine::shift(v3(0.0, 0.0, 12.5)));
        let on_wall = [v3(9.0, 2.0, 0.0), v3(-10.0, 1.0, 0.0), v3(10.0, -2.0, 0.0)];
        let on_wall = on_wall.map(|p| there.point(p));
        assert!(farthest_off(&made, &on_wall) <= 0.006);
    }
    let lone = SweepTwist::Stops(twists(&[(0.0, 0.0)]));
    assert_eq!(refused(twisted(lone)), SweepError::Mismatch);
    let wild = SweepTwist::PerMm(1e6);
    assert_eq!(refused(twisted(wild)), SweepError::BadAngle);
}

#[test]
fn sizes_at_stops_give_the_volume_of_their_curve() {
    let oval = filled(Loop::ellipse(5.0, 7.0).unwrap());
    let path = up(60.0);
    let sized = |all: &[(f64, f64, f64)]| {
        let options = SweepOptions {
            size: SweepSize::Stops(sizes(all)),
            tolerance: tolerance(0.002, 4.0),
            ..SweepOptions::default()
        };
        sweep(&oval, &path, &options)
    };
    let grip = sound(sized(&[(0.0, 1.0, 1.0), (0.5, 1.5, 1.5), (1.0, 1.0, 1.0)]));
    // the size is 1 + 2 s - 2 s^2, whose square covers 1.8
    assert_near(grip.volume(), 1.8 * PI * 35.0 * 60.0, 12.0);
    assert_near(grip.bounds().high.x, 7.5, 1e-6);
    // only one of the two ways
    let flat = sized(&[(0.0, 1.0, 1.0), (1.0, 1.0, 2.0)]).unwrap();
    assert_near(flat.volume(), 1.5 * PI * 35.0 * 60.0, 10.0);
    assert_near(flat.bounds().high.x, 5.0, 0.003);
    let gone = sized(&[(0.0, 1.0, 1.0), (1.0, 0.0, 1.0)]);
    assert_eq!(refused(gone), SweepError::BadSize);
    let short = sized(&[(0.0, 1.0, 1.0), (0.9, 1.0, 1.0)]);
    assert_eq!(refused(short), SweepError::Mismatch);
    // a law comes on top of changing outlines
    let stops = [stop(&bar(4.0, 4.0), 0.0), stop(&bar(8.0, 4.0), 1.0)];
    let options = SweepOptions {
        size: SweepSize::To(2.0),
        tolerance: tolerance(0.002, 4.0),
        ..SweepOptions::default()
    };
    let both = sweep_between(&stops, &path, SweepChange::Straight, &options).unwrap();
    // 16 (1 + t)^3 over 60 mm
    assert_near(both.volume(), 16.0 * 60.0 * 15.0 / 4.0, 3.0);
}

#[test]
fn a_second_path_sets_the_width() {
    let bar = bar(4.0, 3.0);
    let path = up(40.0);
    let guide = Wire::line(v3(5.0, 0.0, 0.0), v3(10.0, 0.0, 40.0)).unwrap();
    let sized = |size, tolerance| {
        let options = SweepOptions {
            size,
            tolerance,
            ..upright()
        };
        sweep(&bar, &path, &options)
    };
    let wedge = sized(SweepSize::WidthTo(guide.clone()), STANDARD).unwrap();
    assert_near(wedge.volume(), 15.0 * 3.0 * 40.0, 1e-6);
    assert_near(wedge.bounds().high.x, 10.0, 1e-9);
    let pyramid = sized(SweepSize::ReachTo(guide.clone()), tolerance(0.0005, 3.0)).unwrap();
    let wanted = 12.0 * 40.0 * (2.5 * 2.5 + 2.5 * 5.0 + 25.0) / 3.0;
    assert_near(pyramid.volume(), wanted, 0.1);
    // sketch x looks inward on a path that turns left, and there the guide is 10 mm away
    let options = SweepOptions {
        size: SweepSize::WidthTo(arc(30.0, -5.0, 125.0)),
        tolerance: tolerance(0.001, 2.0),
        ..SweepOptions::default()
    };
    let bent = sound(sweep(&bar, &arc(40.0, 0.0, 120.0), &options));
    assert_near(bent.volume(), 20.0 * 3.0 * 40.0 * TAU / 3.0, 1.0);
    // the guide lies on the other side of sketch x, or ends too early
    let turned = SweepOptions {
        up: Direction::Y.reversed(),
        size: SweepSize::WidthTo(guide),
        ..SweepOptions::default()
    };
    assert_eq!(refused(sweep(&bar, &path, &turned)), SweepError::BadPath);
    let short = Wire::line(v3(5.0, 0.0, 0.0), v3(5.0, 0.0, 30.0)).unwrap();
    let e = refused(sized(SweepSize::WidthTo(short), STANDARD));
    assert_eq!(e, SweepError::BadPath);
}

#[test]
fn the_width_follows_every_corner_and_narrow_bump_of_a_second_path() {
    let bar = bar(4.0, 3.0);
    let path = up(100.0);
    let at = |x, z| v3(x, 0.0, z);
    let lines = |all: &[(f64, f64)]| {
        let points: Vec<V3> = all.iter().map(|&(x, z)| at(x, z)).collect();
        Wire::lines(&points).unwrap()
    };
    // a narrow peak between two of the even places, a roof with one ridge, and a small round bump
    let peak = lines(&[
        (5.0, 0.0),
        (5.0, 50.0),
        (10.0, 50.05),
        (5.0, 50.1),
        (5.0, 100.0),
    ]);
    let roof = lines(&[(5.0, 0.0), (25.0, 33.3), (5.0, 100.0)]);
    let bump = Wire::joined(&[
        lines(&[(5.0, 0.0), (5.0, 40.3)]),
        Wire::arc_through(at(5.0, 40.3), at(5.4, 40.8), at(5.0, 41.3)).unwrap(),
        lines(&[(5.0, 41.3), (5.0, 100.0)]),
    ])
    .unwrap();
    let sized = |guide: &Wire| {
        let options = SweepOptions {
            size: SweepSize::WidthTo(guide.clone()),
            ..upright()
        };
        sweep(&bar, &path, &options)
    };
    let places = |guide: &Wire, count: i32| -> Vec<V3> {
        let at = |i| guide.at(f64::from(i) / f64::from(count)).unwrap();
        (0..=count).map(at).collect()
    };
    for guide in [peak, roof, bump] {
        let made = sound(sized(&guide));
        assert!(farthest_off(&made, &places(&guide, 200)) < 0.011);
        assert!(farthest_off(&made, &guide.points(STANDARD).unwrap()) < 0.011);
    }
    // beside a bent path as well
    let inward = [v3(30.0, 0.0, 0.0), v3(16.0, 16.0, 0.0), v3(0.0, 30.0, 0.0)];
    let inward = Wire::lines(&inward).unwrap();
    let options = SweepOptions {
        size: SweepSize::WidthTo(inward.clone()),
        ..SweepOptions::default()
    };
    let bent = sweep(&bar, &arc(40.0, 0.0, 90.0), &options).unwrap();
    assert!(farthest_off(&bent, &places(&inward, 100)) < 0.011);
    // a step has two widths in one place
    let step = lines(&[(5.0, 0.0), (5.0, 50.0), (9.0, 50.0), (9.0, 100.0)]);
    assert_eq!(refused(sized(&step)), SweepError::BadPath);
}

#[test]
fn a_profile_that_is_made_larger_keeps_its_curves_within_the_tolerance() {
    let small = filled(circle(1.0));
    let path = up(100.0);
    let guide = Wire::line(v3(100.0, 0.0, 0.0), v3(100.0, 0.0, 100.0)).unwrap();
    let stops = [stop(&small, 0.0), stop(&small, 1.0)];
    let grown = SweepOptions {
        size: SweepSize::ReachTo(guide),
        ..upright()
    };
    let around = SweepOptions {
        wall: SweepWall::Outside(99.0),
        ..upright()
    };
    let places: Vec<V3> = (0..90)
        .map(|i| {
            let (s, c) = sin_cos_degrees(f64::from(i) * 0.37);
            v3(100.0 * c, 100.0 * s, 50.0)
        })
        .collect();
    for options in [grown, around] {
        let still = sweep(&small, &path, &options).unwrap();
        let between = sweep_between(&stops, &path, SweepChange::SMOOTH, &options).unwrap();
        for made in [still, between] {
            assert!(farthest_off(&made, &places) < 0.011);
        }
    }
}

#[test]
fn a_twisted_ring_closes_when_its_outline_meets_itself() {
    let round = Wire::circle(30.0, TurnOptions::default()).unwrap();
    let square = bar(8.0, 8.0);
    let ring = |profile: &Profile, twist| {
        let options = SweepOptions {
            twist: SweepTwist::Total(twist),
            tolerance: tolerance(0.002, 3.0),
            ..SweepOptions::default()
        };
        sweep(profile, &round, &options)
    };
    for turn in [90.0, -180.0, 360.0] {
        let ring = sound(ring(&square, turn));
        assert_near(ring.volume(), 64.0 * 30.0 * TAU, 6.0);
        assert_eq!((ring.shell_count(), ring.euler()), (1, 0));
    }
    let side = 48f64.sqrt();
    let third = filled(polygon(&[v2(8.0, 0.0), v2(-4.0, side), v2(-4.0, -side)]));
    let made = sound(ring(&third, 120.0));
    assert_near(made.volume(), 12.0 * side * 30.0 * TAU, 8.0);
    assert_eq!(made.euler(), 0);
    assert_eq!(refused(ring(&third, 90.0)), SweepError::BadAngle);
    let growing = SweepOptions {
        size: SweepSize::To(2.0),
        ..SweepOptions::default()
    };
    let e = refused(sweep(&square, &round, &growing));
    assert_eq!(e, SweepError::BadSize);
}

/// 60 or 50 mm up and as far along x, with a sharp corner between
fn corner(length: f64) -> Wire {
    let turn = v3(0.0, 0.0, length);
    Wire::lines(&[ORIGIN, turn, v3(length, 0.0, length)]).unwrap()
}

#[test]
fn a_twist_goes_on_around_a_sharp_corner() {
    let options = SweepOptions {
        twist: SweepTwist::Total(180.0),
        ..SweepOptions::default()
    };
    let made = sound(sweep(&bar(12.0, 6.0), &corner(60.0), &options));
    // both pieces keep the area all the way, but for the ends that slope to the corner
    assert_near(made.volume(), 72.0 * 120.0, 60.0);
    assert_eq!(made.euler(), 2);
}

#[test]
fn eased_stops_leave_straight_collars() {
    let (small, large) = (bar(10.0, 10.0), bar(20.0, 10.0));
    let stops = [
        stop(&small, 0.0),
        stop(&small, 0.2),
        stop(&large, 0.8),
        stop(&large, 1.0),
    ];
    let options = SweepOptions::default();
    let made = sweep_between(&stops, &up(100.0), SweepChange::Eased, &options).unwrap();
    // the width is halfway in the middle, and the curve is even around it
    let wanted = 100.0 * 20.0 + 150.0 * 60.0 + 200.0 * 20.0;
    assert_near(made.volume(), wanted, 0.5);
    let on_wall = [v3(5.0, 1.0, 15.0), v3(10.0, 1.0, 85.0), v3(7.5, 1.0, 50.0)];
    assert!(farthest_off(&made, &on_wall) < 0.01);
}

/// A bar of 20 mm that grows to 40 mm from a share of the way until the middle
fn collar(at: f64) -> [SweepStop; 4] {
    let (small, large) = (bar(20.0, 20.0), bar(40.0, 40.0));
    [
        stop(&small, 0.0),
        stop(&small, at),
        stop(&large, 0.5),
        stop(&large, 1.0),
    ]
}

#[test]
fn stops_beside_a_sharp_corner_are_kept_or_refused() {
    let path = corner(50.0);
    let made = |at| sweep_between(&collar(at), &path, SweepChange::Straight, &upright());
    // the miter reaches back by 20 mm, and the stop is 10 mm before it
    assert_eq!(
        in_hundredths(refused(made(0.4))),
        SweepError::ShortPiece {
            along: 45.0,
            length: 10.0,
            // and a thousandth more, so that something is left between the rings
            least: 20.02
        }
    );
    // 29 mm of the small bar, 21 mm that grow and 50 mm of the large one, but for facets that slope
    // to the corner
    let wanted = 400.0 * 29.0 + 21.0 * (400.0 + 800.0 + 1600.0) / 3.0 + 1600.0 * 50.0;
    assert_near(made(0.29).unwrap().volume(), wanted, 2.0);
    // so with a size and a twist that turn around there
    let size = sizes(&[(0.0, 1.0, 1.0), (0.45, 2.0, 2.0), (1.0, 1.0, 1.0)]);
    let twist = twists(&[(0.0, 0.0), (0.45, 30.0), (1.0, 0.0)]);
    for options in [
        SweepOptions {
            size: SweepSize::Stops(size),
            ..upright()
        },
        SweepOptions {
            twist: SweepTwist::Stops(twist),
            ..upright()
        },
    ] {
        let e = refused(sweep(&bar(20.0, 20.0), &path, &options));
        assert!(matches!(e, SweepError::ShortPiece { .. }), "{e:?}");
    }
}

/// The place, the radius and the least radius that a refusal names
#[track_caller]
fn tight(e: SweepError) -> (f64, f64, f64) {
    match e {
        SweepError::TightBend {
            along,
            radius,
            least,
        } => (along, radius, least),
        _ => panic!("{e:?}"),
    }
}

#[test]
fn refusals_of_bends_name_the_place_and_the_radius_that_works() {
    let plain = SweepOptions::default();
    let bent = |radius, bend, options: &SweepOptions| {
        sweep(&filled(circle(radius)), &elbow(bend), options)
    };
    let (along, radius, least) = tight(refused(bent(12.0, 10.0, &plain)));
    assert!(along > 20.0 && along < 20.0 + 5.0 * PI, "{along}");
    assert_near(radius, 10.0, 0.01);
    assert_near(least, 12.0, 0.021);
    assert_eq!(bent(12.0, least, &plain).unwrap().euler(), 2);
    // a wall around the outside needs its own room in the bend, also where the passage alone would fit
    let walled = SweepOptions {
        wall: SweepWall::Outside(2.0),
        ..SweepOptions::default()
    };
    for bend in [8.0, 12.5] {
        let (_, _, least) = tight(refused(bent(12.0, bend, &walled)));
        assert_near(least, 14.0, 0.031);
        assert_eq!(bent(12.0, least, &walled).unwrap().euler(), 0);
    }
    // a large outline needs more than its own size, as something has to be left on the inside
    let (_, _, least) = tight(refused(bent(50.0, 50.03, &plain)));
    assert!(least > 50.04);
    assert_eq!(bent(50.0, least, &plain).unwrap().euler(), 2);
    // a corner on each side of a piece of 6 mm, both with a miter of 5 mm on the inside
    let hook = [
        ORIGIN,
        v3(0.0, 0.0, 20.0),
        v3(6.0, 0.0, 20.0),
        v3(6.0, 0.0, 0.0),
    ];
    let hook = sweep(&bar(10.0, 10.0), &Wire::lines(&hook).unwrap(), &plain);
    assert_eq!(
        in_hundredths(refused(hook)),
        SweepError::ShortPiece {
            along: 23.0,
            length: 6.0,
            least: 10.01
        }
    );
    // a way that comes back through itself 10 mm after the start and 10 mm before the end
    let eight = [
        ORIGIN,
        v3(20.0, 0.0, 0.0),
        v3(20.0, 10.0, 0.0),
        v3(10.0, 10.0, 0.0),
        v3(10.0, -10.0, 0.0),
    ];
    let eight = sweep(&bar(2.0, 2.0), &Wire::lines(&eight).unwrap(), &plain);
    assert_eq!(
        refused(eight),
        SweepError::MeetsItself {
            along: 10.0,
            other: 50.0
        }
    );
}

#[test]
fn even_stops_change_at_one_rate_from_each_to_the_next() {
    let fine = tolerance(0.005, 4.0);
    let twisted = |all: &[(f64, f64)]| {
        let options = SweepOptions {
            twist: SweepTwist::EvenStops(twists(all)),
            tolerance: fine,
            ..SweepOptions::default()
        };
        sweep(&bar(20.0, 4.0), &up(50.0), &options)
    };
    let sized = |all: &[(f64, f64, f64)]| {
        let options = SweepOptions {
            size: SweepSize::EvenStops(sizes(all)),
            tolerance: fine,
            ..SweepOptions::default()
        };
        sweep(&bar(10.0, 6.0), &up(50.0), &options)
    };
    let made = sound(twisted(&[
        (0.0, 0.0),
        (0.4, 0.0),
        (0.8, -60.0),
        (1.0, -60.0),
    ]));
    assert_near(made.volume(), 4000.0, 1.0);
    for (z, degrees) in [
        (10.0, 0.0),
        (20.0, 0.0),
        (25.0, -15.0),
        (30.0, -30.0),
        (35.0, -45.0),
        (40.0, -60.0),
        (45.0, -60.0),
    ] {
        let there = Affine::turn_z(degrees).then(Affine::shift(v3(0.0, 0.0, z)));
        let on_wall = [v3(9.0, 2.0, 0.0), v3(-10.0, 1.0, 0.0)].map(|p| there.point(p));
        assert!(farthest_off(&made, &on_wall) <= 0.006, "at {z}");
    }
    // two frustums and a prism between them, each exact, as their sides are straight
    let flask = sound(sized(&[
        (0.0, 1.0, 1.0),
        (0.4, 2.0, 2.0),
        (0.6, 2.0, 2.0),
        (1.0, 1.0, 0.5),
    ]));
    // the last piece has x = 20 - 10 t and y = 12 - 9 t
    let wanted = 60.0 * 20.0 * 7.0 / 3.0 + 240.0 * 10.0 + 20.0 * (240.0 - 150.0 + 30.0);
    assert_near(flask.volume(), wanted, 1e-6);
    assert_near(flask.bounds().high.x, 10.0, 1e-9);
    // the wall of a tube stays even past a stop, where the turn starts at once
    let outline = rounded(40.0, 20.0, 4.0);
    let quarter = SweepOptions {
        twist: SweepTwist::EvenStops(twists(&[(0.0, 0.0), (0.3, 0.0), (0.7, 90.0), (1.0, 90.0)])),
        wall: SweepWall::Inside(2.0),
        ..SweepOptions::default()
    };
    let duct = sound(sweep(&filled(outline.clone()), &up(100.0), &quarter));
    // where it turns, the wall leans, and its level cut is a little wider
    let level = 100.0 * (outline.area() - rounded(36.0, 16.0, 2.0).area());
    let share = duct.volume() / level;
    assert!(share > 1.01 && share < 1.04, "{share}");
    let late = twisted(&[(0.1, 0.0), (1.0, 9.0)]);
    assert_eq!(refused(late), SweepError::Mismatch);
    let none = twisted(&[(0.0, 0.0), (1.0, f64::NAN)]);
    assert_eq!(refused(none), SweepError::BadAngle);
    let inside_out = sized(&[(0.0, 1.0, 1.0), (1.0, 1.0, -1.0)]);
    assert_eq!(refused(inside_out), SweepError::BadSize);
}

#[test]
fn wires_follow_functions_as_closely_as_a_sweep_along_them_needs() {
    // the same way as a screw line
    let screw = |t: f64| {
        let (s, c) = sin_cos_degrees(360.0 * t);
        v3(8.0 * c, 8.0 * s, 5.0 * t)
    };
    let own = Wire::along(0.0, 3.0, STANDARD, screw).unwrap();
    let helix = Wire::helix(5.0, 15.0, 8.0, Hand::Right, TurnOptions::default()).unwrap();
    assert_near(own.length(), helix.length(), 0.003);
    let options = SweepOptions {
        frame: SweepFrame::Upright(Direction::Z),
        ..SweepOptions::default()
    };
    let made = sound(sweep(&filled(circle(1.0)), &own, &options));
    assert_near(made.volume(), PI * own.length(), 0.01 * made.volume());
}
