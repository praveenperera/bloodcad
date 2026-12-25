//! Whether an outline that changes on the way stands where the path says, however many rings follow
//! it

use bloodcad_kernel::{
    Direction, ORIGIN, Solid, SweepError, SweepFrame, SweepOptions, SweepSize, SweepTwist,
    Tolerance, V3, Wire, sweep, trig::sin_cos_degrees, v3,
};

use super::support::{STANDARD, assert_near, bar, farthest_off, sound, tolerance};

/// How far two solids are from each other at the points of either
fn apart(a: &Solid, b: &Solid) -> f64 {
    let points = |s: &Solid| s.points().iter().copied().collect::<Vec<V3>>();
    farthest_off(a, &points(b)).max(farthest_off(b, &points(a)))
}

fn with(options: &SweepOptions, tolerance: Tolerance) -> SweepOptions {
    SweepOptions {
        tolerance,
        ..options.clone()
    }
}

/// How far a bar at the standard tolerance is from a fine one
fn from_fine(size: [f64; 2], path: &Wire, options: &SweepOptions) -> f64 {
    let profile = bar(size[0], size[1]);
    let made = |t: Tolerance| sound(sweep(&profile, path, &with(options, t)));
    apart(&made(STANDARD), &made(tolerance(0.002, 4.0)))
}

#[test]
fn a_bar_that_grows_faces_into_the_bend_at_every_ring() {
    // both paths leave the plane of their first bend, so the way into the bend turns as well
    let paths = [
        (
            [
                v3(0.0, 0.0, 20.0),
                v3(20.0, 20.0, 30.0),
                v3(30.0, 20.0, 50.0),
            ],
            0.012,
        ),
        (
            [v3(0.0, 0.0, 20.0), v3(20.0, 2.0, 30.0), v3(30.0, 0.0, 50.0)],
            0.03,
        ),
    ];
    for ([a, b, c], most) in paths {
        let path = Wire::bezier(&[ORIGIN, a, b, c]).unwrap();
        let options = SweepOptions {
            frame: SweepFrame::Bending,
            size: SweepSize::EasedTo(1.6),
            ..SweepOptions::default()
        };
        let off = from_fine([6.0, 2.0], &path, &options);
        assert!(off <= most, "{off}");
    }
}

/// Two lines of the same length that meet in a corner of 60 degrees
fn around_a_corner(leg: f64) -> Wire {
    let (s, c) = sin_cos_degrees(60.0);
    let corner = v3(0.0, 0.0, leg);
    Wire::lines(&[ORIGIN, corner, corner + v3(s, 0.0, c) * leg]).unwrap()
}

#[test]
fn a_bar_twists_on_up_to_a_sharp_corner() {
    for (twist, size, most) in [
        (90.0, SweepSize::Same, 0.0095),
        (0.0, SweepSize::EasedTo(1.5), 0.008),
        (-60.0, SweepSize::EasedTo(0.6), 0.006),
    ] {
        for frame in [
            SweepFrame::Steady,
            SweepFrame::Upright(Direction::new(v3(0.3, 1.0, 0.2)).unwrap()),
        ] {
            let options = SweepOptions {
                twist: SweepTwist::Total(twist),
                size: size.clone(),
                frame,
                ..SweepOptions::default()
            };
            let off = from_fine([8.0, 4.0], &around_a_corner(30.0), &options);
            assert!(off <= most, "{off}");
        }
    }
}

#[test]
fn a_fast_twist_goes_around_a_corner_or_names_the_piece_that_is_too_short() {
    let options = SweepOptions {
        twist: SweepTwist::Total(720.0),
        ..SweepOptions::default()
    };
    let made = |leg: f64| sweep(&bar(20.0, 4.0), &around_a_corner(leg), &options);
    // outlines keep their middle on the path, so the volume is their area times its length
    assert_near(sound(made(30.0)).volume(), 80.0 * 60.0, 0.5);
    let refused = made(12.0).map(|s| s.volume());
    let Err(SweepError::ShortPiece {
        along,
        length,
        least,
    }) = refused
    else {
        panic!("{refused:?}");
    };
    assert_eq!(along, 6.0);
    assert_near(length, 12.0, 1e-9);
    assert!((12.0..32.0).contains(&least), "{least}");
}
