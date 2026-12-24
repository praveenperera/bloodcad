//! Sweeps whose sides lie on guides

use std::f64::consts::PI;

use bloodcad_kernel::trig::sin_cos_degrees;
use bloodcad_kernel::{
    Affine2, Direction, SweepChange, SweepError, SweepGuides, SweepOptions, SweepSize, SweepTwist,
    SweepWall, V3, Wire, sweep, sweep_between, v3,
};

use super::support::{
    STANDARD, arc, assert_near, bar, circle, farthest_off, filled, rectangle, refused, rounded,
    sound, stop, tolerance, up,
};

fn guided(guides: SweepGuides) -> SweepOptions {
    SweepOptions {
        up: Direction::Y,
        size: SweepSize::Guides(guides),
        ..SweepOptions::default()
    }
}

fn line(from: V3, to: V3) -> Option<Wire> {
    Some(Wire::line(from, to).unwrap())
}

#[test]
fn a_profile_fills_the_space_between_two_guides_that_lean_to_one_side() {
    // a round bar of 4 mm becomes an ellipse from x = -3 to 9 at the top, and stays 4 mm wide in y
    let options = SweepOptions {
        tolerance: tolerance(0.001, 2.0),
        ..guided(SweepGuides {
            right: line(v3(2.0, 0.0, 0.0), v3(9.0, 0.0, 40.0)),
            left: line(v3(-2.0, 0.0, 0.0), v3(-3.0, 0.0, 40.0)),
            ..SweepGuides::default()
        })
    };
    let made = sound(sweep(&filled(circle(2.0)), &up(40.0), &options));
    let b = made.bounds();
    assert_near(b.high.x, 9.0, 1e-6);
    assert_near(b.low.x, -3.0, 1e-6);
    assert_near(b.high.y, 2.0, 1e-3);
    // the half axis in x goes evenly from 2 to 6
    assert_near(made.volume(), PI * 2.0 * 4.0 * 40.0, 1.5);
    // halfway up it reaches from -2.5 to 5.5
    for (x, is_inside) in [(-2.45, true), (-2.55, false), (5.45, true), (5.55, false)] {
        assert_eq!(made.contains(v3(x, 0.0, 20.0)), is_inside, "{x}");
    }
}

#[test]
fn four_guides_shape_all_sides_of_a_bottle_at_once() {
    // curved on the right, straight on the left, a corner in front and a wave behind
    let right = [
        v3(10.0, 0.0, 0.0),
        v3(16.0, 0.0, 30.0),
        v3(12.0, 0.0, 60.0),
        v3(6.0, 0.0, 80.0),
    ];
    let top = [v3(0.0, 8.0, 0.0), v3(0.0, 14.0, 35.0), v3(0.0, 5.0, 80.0)];
    let bottom = [v3(0.0, -8.0, 0.0), v3(0.0, -7.0, 40.0), v3(0.0, -5.0, 80.0)];
    let guides = SweepGuides {
        right: Some(Wire::through(&right).unwrap()),
        left: line(v3(-10.0, 0.0, 0.0), v3(-6.0, 0.0, 80.0)),
        top: Some(Wire::lines(&top).unwrap()),
        bottom: Some(Wire::through(&bottom).unwrap()),
    };
    let square = filled(rounded(10.0, 8.0, 2.0));
    for (wall, euler) in [(SweepWall::Solid, 2), (SweepWall::Inside(1.2), 0)] {
        let options = SweepOptions {
            wall,
            ..guided(guides.clone())
        };
        let made = sound(sweep(&square, &up(80.0), &options));
        assert_eq!(made.euler(), euler);
        // curved guides ask for no more facets than the shape needs
        assert!(made.triangle_count() < 15_000);
        // the middle of each side is flat, and lies on its guide all the way
        for guide in [&guides.right, &guides.left, &guides.top, &guides.bottom] {
            let guide = guide.as_ref().unwrap();
            let on_guide = |i| guide.at(f64::from(i) / 60.0).unwrap();
            let places: Vec<V3> = (0..=60).map(on_guide).collect();
            assert!(farthest_off(&made, &places) < 0.02);
        }
    }
}

#[test]
fn guides_work_beside_a_bent_path_a_twist_and_outlines_that_change() {
    // rails of a quarter ring, 6 mm further in and 3 to 9 mm further out than its middle
    let outer = Wire::along(0.0, 90.0, STANDARD, |a| {
        let (s, c) = sin_cos_degrees(a);
        let r = 43.0 + a / 15.0;
        v3(r * c, r * s, 0.0)
    });
    // sketch x looks to the left of the way, which is inward here
    let options = SweepOptions {
        size: SweepSize::Guides(SweepGuides {
            right: Some(arc(34.0, 0.0, 90.0)),
            left: Some(outer.unwrap()),
            ..SweepGuides::default()
        }),
        tolerance: tolerance(0.002, 2.0),
        ..SweepOptions::default()
    };
    let bar = bar(4.0, 3.0);
    let made = sound(sweep(&bar, &arc(40.0, 0.0, 90.0), &options));
    // the area between both rails: half of the integral of the squares over the angle
    let piece = |i: i32| {
        let r = 43.0 + (f64::from(i) + 0.5) / 150.0;
        (r * r - 34.0 * 34.0) / 2.0 * PI / 1800.0
    };
    let area: f64 = (0..900).map(piece).sum();
    assert_near(made.volume(), 3.0 * area, 1.5);

    // the guides hold the sketch axes after the twist, so a quarter turn brings sketch x onto y
    let turning = Wire::along(0.0, 1.0, STANDARD, |t| {
        let (s, c) = sin_cos_degrees(90.0 * t);
        let r = 4.0 + 4.0 * t;
        v3(r * c, r * s, 30.0 * t)
    });
    let options = SweepOptions {
        twist: SweepTwist::Total(90.0),
        ..guided(SweepGuides {
            right: Some(turning.unwrap()),
            ..SweepGuides::default()
        })
    };
    let screw = sound(sweep(&bar, &up(30.0), &options));
    assert_near(screw.bounds().high.y, 8.0, 0.05);

    // from a circle to a square, both 4 mm wide, between rails that are 8 and 16 mm apart
    let stops = [
        stop(&filled(circle(2.0)), 0.0),
        stop(&super::support::bar(4.0, 4.0), 1.0),
    ];
    let options = guided(SweepGuides {
        right: line(v3(4.0, 0.0, 0.0), v3(12.0, 0.0, 30.0)),
        left: line(v3(-4.0, 0.0, 0.0), v3(-4.0, 0.0, 30.0)),
        ..SweepGuides::default()
    });
    let mixed = sweep_between(&stops, &up(30.0), SweepChange::SMOOTH, &options);
    let mixed = sound(mixed);
    assert_near(mixed.bounds().high.x, 12.0, 1e-6);
    assert_near(mixed.bounds().low.x, -4.0, 0.01);
}

#[test]
fn guides_that_miss_or_lie_on_the_wrong_side_are_refused() {
    let bar = bar(4.0, 3.0);
    let path = up(30.0);
    let right = line(v3(5.0, 0.0, 0.0), v3(5.0, 0.0, 30.0));
    let short = line(v3(-5.0, 0.0, 0.0), v3(-5.0, 0.0, 20.0));
    for (guides, wanted) in [
        (SweepGuides::default(), SweepError::Mismatch),
        (
            SweepGuides {
                left: right.clone(),
                ..SweepGuides::default()
            },
            SweepError::BadPath,
        ),
        (
            SweepGuides {
                right,
                left: short,
                ..SweepGuides::default()
            },
            SweepError::BadPath,
        ),
    ] {
        assert_eq!(refused(sweep(&bar, &path, &guided(guides))), wanted);
    }
    // nothing of the profile lies below the path, so one guide there has nothing to stretch
    let above = rectangle(4.0, 3.0).moved(Affine2::shift(0.0, 5.0)).unwrap();
    let options = guided(SweepGuides {
        bottom: line(v3(0.0, -5.0, 0.0), v3(0.0, -5.0, 30.0)),
        ..SweepGuides::default()
    });
    let e = refused(sweep(&filled(above), &path, &options));
    assert_eq!(e, SweepError::BadSize);
}
