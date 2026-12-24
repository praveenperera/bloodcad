//! Whether an outline that changes on the way stands where the path says, however many rings follow
//! it

use bloodcad_kernel::{
    ORIGIN, Solid, SweepFrame, SweepOptions, SweepSize, Tolerance, V3, Wire, sweep, v3,
};

use super::support::{STANDARD, bar, farthest_off, sound, tolerance};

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
