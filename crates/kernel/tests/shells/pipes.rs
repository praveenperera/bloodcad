//! Walls of pipes that go from a round end to an oval one

use feruscad_kernel::{
    Direction, Loop, ORIGIN, Profile, Solid, SweepChange, SweepOptions, SweepStop, Tolerance, V3,
    Wire, sweep_between, v3,
};

use super::support::{STANDARD, assert_near, faces_at, shaped};

/// Straight up from a circle to an oval
fn pipe(radius: f64, [x, y]: [f64; 2], height: f64, tolerance: Tolerance) -> Solid {
    let stop = |outline: Loop, at| SweepStop {
        profile: Profile::new(outline).unwrap(),
        at,
    };
    let stops = [
        stop(Loop::circle(radius).unwrap(), 0.0),
        stop(Loop::ellipse(x, y).unwrap(), 1.0),
    ];
    let options = SweepOptions {
        up: Direction::Y,
        tolerance,
        ..SweepOptions::default()
    };
    let path = Wire::line(ORIGIN, up_to(height)).unwrap();
    sweep_between(&stops, &path, SweepChange::Straight, &options).unwrap()
}

fn up_to(height: f64) -> V3 {
    v3(0.0, 0.0, height)
}

#[test]
fn a_pipe_of_coarse_facets_from_round_to_oval_gets_an_even_wall() {
    let coarse = Tolerance::new(0.1, 15.0).unwrap();
    let pipe = pipe(12.0, [7.0, 22.0], 40.0, coarse);
    let open = faces_at(&pipe, &[ORIGIN, up_to(40.0)]);
    let made = shaped(pipe.shell_around(&open, 2.4, coarse), 1, 0);
    // as counted in places 1 mm apart that are nearer than 2.4 to the pipe, between its ends
    assert_near(made.volume(), 9021.0, 200.0);
    let bounds = made.bounds();
    assert_near(bounds.low.z, 0.0, 1e-9);
    assert_near(bounds.high.z, 40.0, 1e-9);
    assert_near(bounds.high.y, 24.4, 0.15);
}

#[test]
fn a_pipe_that_ends_in_an_oval_sharper_than_its_wall_gets_that_wall() {
    // the tip of the oval turns around a radius of 2 mm
    let pipe = pipe(13.0, [6.2, 19.0], 28.0, STANDARD);
    let open = faces_at(&pipe, &[ORIGIN, up_to(28.0)]);
    let made = shaped(pipe.shell(&open, 2.4, STANDARD), 1, 0);
    let old = pipe.nearby();
    let mut inner = 0;
    // the open ends are closer there
    for &p in made.points().iter().filter(|p| p.z > 2.5 && p.z < 25.5) {
        let gap = old.nearest(p).distance_to(p);
        if gap < 1e-3 {
            continue;
        }
        // never too thin, and a little thicker where the two sides meet behind the tip
        assert!(gap > 2.38 && gap < 2.44, "{gap} at {p:?}");
        inner += 1;
    }
    assert!(inner > 200, "{inner}");
}

#[test]
fn a_wall_around_a_pipe_from_round_to_oval_has_no_bubbles_at_its_rim() {
    let pipe = pipe(12.0, [7.0, 13.0], 40.0, Tolerance::new(0.02, 10.0).unwrap());
    let open = faces_at(&pipe, &[ORIGIN, up_to(40.0)]);
    // a bubble would be a second shell
    let made = shaped(pipe.shell_around(&open, 2.4, STANDARD), 1, 0);
    let grown = made.bounds().size() - pipe.bounds().size();
    assert_near(grown.z, 0.0, 1e-9);
    assert!(grown.x > 4.0 && grown.y > 4.0, "{grown:?}");
}
