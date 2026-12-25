//! Paths with a round at every corner

use std::f64::consts::{FRAC_PI_2, FRAC_PI_3, FRAC_PI_6, PI};

use feruscad_kernel::trig::{cos, sin, tan};
use feruscad_kernel::{ORIGIN, SweepError, SweepOptions, V3, Wire, sweep, v3};

use super::support::{assert_near, circle, filled, refused, sound};

fn bent(points: &[V3], radius: f64) -> Result<Wire, SweepError> {
    Wire::bent(points, radius)
}

#[test]
fn a_bent_path_has_an_arc_at_every_corner() {
    // legs of 40, 50 and 30 mm, with a square corner and one of 60 degrees
    let last = v3(50.0 + 30.0 * sin(FRAC_PI_6), 30.0 * cos(FRAC_PI_6), 40.0);
    let points = [ORIGIN, v3(0.0, 0.0, 40.0), v3(50.0, 0.0, 40.0), last];
    let path = bent(&points, 8.0).unwrap();
    // each arc takes r tan(a / 2) of both legs, and is r a long
    let around = 8.0 * (FRAC_PI_2 + FRAC_PI_3);
    let wanted = 120.0 - 2.0 * 8.0 * (1.0 + tan(FRAC_PI_6)) + around;
    assert_near(path.length(), wanted, 1e-9);
    assert_eq!(path.curves().len(), 5);
    assert!((path.last_place() - last).len() < 1e-9);
    // the middle of the first arc lies on the line from its center to the corner
    let q = 8.0 * (1.0 - 0.5f64.sqrt());
    let middle = path.at((32.0 + 2.0 * PI) / path.length()).unwrap();
    assert!((middle - v3(q, 0.0, 40.0 - q)).len() < 1e-6);
    // a tube along it needs no more room than the bend gives
    let tube = sweep(&filled(circle(5.0)), &path, &SweepOptions::default());
    let tube = sound(tube);
    let wanted = 25.0 * PI * path.length();
    assert_near(tube.volume(), wanted, 0.005 * wanted);
}

#[test]
fn a_closed_bent_path_is_round_everywhere() {
    let points = [
        ORIGIN,
        v3(60.0, 0.0, 0.0),
        v3(60.0, 40.0, 0.0),
        v3(0.0, 40.0, 0.0),
        ORIGIN,
    ];
    let ring = bent(&points, 10.0).unwrap();
    assert!(ring.is_closed());
    assert_near(ring.length(), 200.0 - 80.0 + 20.0 * PI, 1e-9);
    let tube = sweep(&filled(circle(3.0)), &ring, &SweepOptions::default());
    assert_eq!(tube.unwrap().euler(), 0);
}

#[test]
fn bends_without_room_name_the_leg_and_what_it_needs() {
    let top = v3(0.0, 0.0, 30.0);
    let points = [ORIGIN, top, v3(12.0, 0.0, 30.0), v3(12.0, 0.0, 0.0)];
    let short = SweepError::ShortPiece {
        along: 36.0,
        length: 12.0,
        least: 16.0,
    };
    assert_eq!(refused(bent(&points, 8.0)), short);
    assert_eq!(bent(&points, 6.0).unwrap().curves().len(), 4);
    assert_eq!(refused(bent(&points, 0.0)), SweepError::BadSize);
    let far = [ORIGIN, v3(1e9, 0.0, 0.0)];
    assert_eq!(refused(bent(&far, 2.0)), SweepError::BadSize);
    let back = [ORIGIN, top, v3(0.0, 0.0, 10.0)];
    let turns = |along| SweepError::TurnsBack { along };
    assert_eq!(refused(bent(&back, 2.0)), turns(30.0));
    // a ring that comes back to its start the way it left
    let ring = [
        ORIGIN,
        v3(20.0, 0.0, 0.0),
        v3(20.0, 20.0, 0.0),
        v3(10.0, 0.0, 0.0),
        ORIGIN,
    ];
    assert_eq!(refused(bent(&ring, 0.1)), turns(0.0));
    for points in [&[ORIGIN][..], &[ORIGIN, ORIGIN, top]] {
        assert_eq!(refused(bent(points, 2.0)), SweepError::BadPath);
    }
}
