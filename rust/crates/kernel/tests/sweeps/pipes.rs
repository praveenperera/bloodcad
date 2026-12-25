//! Pipes with several arms

use std::f64::consts::PI;

use feruscad_kernel::trig::sin_cos_degrees;
use feruscad_kernel::{
    Direction, ORIGIN, PipeArm, PipeOptions, Solid, SweepError, Taper, Tolerance, TurnOptions, V3,
    Wire, branched_pipe, rounded_branched_pipe, v3,
};

use super::support::{STANDARD, assert_near, refused, sound, tolerance};

const WALL: PipeOptions = PipeOptions {
    wall: 2.0,
    tolerance: STANDARD,
};

fn with(tolerance: Tolerance) -> PipeOptions {
    PipeOptions { tolerance, ..WALL }
}

fn arm(from: V3, to: V3, bore: f64) -> PipeArm {
    PipeArm {
        path: Wire::line(from, to).unwrap(),
        bore,
    }
}

/// A straight pipe of 20 mm along x, and one that goes up from its middle
fn tee(bore: f64) -> [PipeArm; 2] {
    [
        arm(v3(-40.0, 0.0, 0.0), v3(40.0, 0.0, 0.0), 20.0),
        arm(ORIGIN, v3(0.0, 0.0, 40.0), bore),
    ]
}

/// The volume that a round bar shares with one of a larger or equal radius, from whose middle line it
/// starts at a right angle
fn shared_by_tee(run: f64, branch: f64) -> f64 {
    let steps = 20_000;
    let h = 2.0 * branch / f64::from(steps);
    let strip = |i| {
        let y = -branch + (f64::from(i) + 0.5) * h;
        let height = (run * run - y * y).max(0.0).sqrt();
        height * 2.0 * (branch * branch - y * y).max(0.0).sqrt() * h
    };
    (0..steps).map(strip).sum()
}

/// One open passage, from end to end of all arms, with one wall around it and so many openings
#[track_caller]
fn assert_open(pipe: &Solid, arms: &[PipeArm], openings: i64) {
    assert_eq!((pipe.shell_count(), pipe.euler()), (1, 4 - 2 * openings));
    for a in arms {
        for i in 0..=12 {
            assert!(!pipe.contains(a.path.at(f64::from(i) / 12.0).unwrap()));
        }
    }
}

#[test]
fn a_tee_has_the_volume_of_its_bars_and_one_open_passage() {
    for bore in [12.0, 20.0] {
        let arms = tee(bore);
        let pipe = sound(branched_pipe(&arms, with(tolerance(0.002, 4.0))));
        let r = bore / 2.0;
        let bars =
            |run: f64, r: f64| PI * (run * run * 80.0 + r * r * 40.0) - shared_by_tee(run, r);
        let wanted = bars(12.0, r + 2.0) - bars(10.0, r);
        assert_near(pipe.volume(), wanted, 0.002 * wanted);
        assert_open(&pipe, &arms, 3);
    }
}

#[test]
fn arms_that_end_together_meet_in_a_ball() {
    let arms = [
        arm(v3(0.0, 0.0, -30.0), ORIGIN, 24.0),
        arm(ORIGIN, v3(25.0, 0.0, 35.0), 16.0),
        arm(ORIGIN, v3(-25.0, 0.0, 35.0), 10.0),
    ];
    let pipe = sound(branched_pipe(&arms, WALL));
    assert_open(&pipe, &arms, 3);
    // the ball closes the wide arm above its end
    let b = v3(0.0, 9.0, 9.0);
    assert!(pipe.contains(b) && !pipe.contains(b * 0.9));
    assert_near(pipe.distance_to(ORIGIN), 12.0, 0.05);
}

#[test]
fn soft_branches_share_their_inlet() {
    let stem = Wire::line(v3(0.0, 0.0, -30.0), ORIGIN).unwrap();
    let soft = |x| Wire::tangent_arc(ORIGIN, Direction::Z, v3(x, 0.0, 40.0)).unwrap();
    let (right, left) = (soft(30.0), soft(-30.0));
    let of = |path: Wire| PipeArm { path, bore: 20.0 };
    let along = |branch: &Wire| of(Wire::joined(&[stem.clone(), branch.clone()]).unwrap());
    let shared = [along(&right), along(&left)];
    let apart = [stem, right, left].map(of);
    let a = branched_pipe(&apart, WALL).unwrap();
    let b = branched_pipe(&shared, WALL).unwrap();
    assert_open(&a, &apart, 3);
    assert_open(&b, &shared, 3);
    // the same pipe, except for the ball
    assert_near(a.volume(), b.volume(), 5.0);
    assert_near(b.section_area(-20.0).unwrap(), PI * 44.0, 0.5);
}

#[test]
fn a_manifold_has_an_opening_for_every_arm() {
    let branch = |x| arm(v3(x, 0.0, 0.0), v3(x, 0.0, 30.0), 12.0);
    let run = arm(v3(-50.0, 0.0, 0.0), v3(50.0, 0.0, 0.0), 20.0);
    let arms = [run, branch(-30.0), branch(0.0), branch(30.0)];
    assert_open(&branched_pipe(&arms, WALL).unwrap(), &arms, 5);
}

#[test]
fn arms_that_do_not_make_one_pipe_are_refused() {
    let refusal = |arms: &[PipeArm]| refused(branched_pipe(arms, WALL));
    // a branch that ends inside the ball or the wall of another arm would have no opening
    let inlet = arm(v3(0.0, 0.0, -30.0), ORIGIN, 20.0);
    let inside = arm(ORIGIN, v3(3.0, 0.0, 3.0), 10.0);
    assert_eq!(refusal(&[inlet, inside]), SweepError::Buried);
    let through = arm(v3(-30.0, 0.0, 0.0), v3(30.0, 0.0, 0.0), 20.0);
    let upward = |z| arm(ORIGIN, v3(0.0, 0.0, z), 10.0);
    let in_wall = [through.clone(), upward(10.5)];
    assert_eq!(refusal(&in_wall), SweepError::Buried);
    let short = branched_pipe(&[through, upward(12.5)], WALL).unwrap();
    assert_eq!(short.euler(), -2);
    let run = arm(v3(-40.0, 0.0, 0.0), v3(40.0, 0.0, 0.0), 12.0);
    let wide = arm(ORIGIN, v3(0.0, 0.0, 40.0), 20.0);
    assert_eq!(refusal(&[run.clone(), wide]), SweepError::TooLarge);
    let apart = arm(v3(0.0, 30.0, 0.0), v3(0.0, 30.0, 40.0), 10.0);
    assert_eq!(refusal(&[run.clone(), apart]), SweepError::Missed);
    let ring = PipeArm {
        path: Wire::circle(30.0, TurnOptions::default()).unwrap(),
        bore: 10.0,
    };
    assert_eq!(refusal(&[ring]), SweepError::BadPath);
    assert_eq!(refusal(&[]), SweepError::Mismatch);
    let none = PipeOptions { wall: 0.0, ..WALL };
    let e = refused(branched_pipe(std::slice::from_ref(&run), none));
    assert_eq!(e, SweepError::BadSize);
    let backward = PipeArm { bore: -1.0, ..run };
    assert_eq!(refusal(&[backward]), SweepError::BadSize);
}

/// How far the surface is at most from the round that a ball leaves between two walls in the plane of
/// the arms, seen from where the middle of the ball was
fn off_round(pipe: &Solid, middle: V3, radii: [f64; 2]) -> f64 {
    let mut most: f64 = 0.0;
    for degrees in [15.0, 30.0, 45.0, 60.0, 75.0] {
        let (s, c) = sin_cos_degrees(degrees);
        for r in radii {
            most = most.max(pipe.distance_to(middle - v3(r * c, 0.0, r * s)));
        }
    }
    most
}

#[test]
fn the_crotch_of_a_tee_is_rounded_and_keeps_its_wall() {
    let arms = tee(12.0);
    let plain = branched_pipe(&arms, WALL).unwrap();
    let pipe = sound(rounded_branched_pipe(&arms, 5.0, WALL));
    // outside a ball of 5 mm between radii of 12 and 8, and in the passage one of 7 mm between 10
    // and 6
    for side in [-1.0, 1.0] {
        let reach = |radius: f64| radius * (2f64.sqrt() - 1.0) / 2f64.sqrt();
        let spot = |run: f64, branch: f64, radius| {
            v3(side * (branch + reach(radius)), 0.0, run + reach(radius))
        };
        assert!(pipe.distance_to(spot(12.0, 8.0, 5.0)) < 0.03);
        assert!(pipe.distance_to(spot(10.0, 6.0, 7.0)) < 0.03);
        assert!(plain.distance_to(spot(12.0, 8.0, 5.0)) > 0.03);
    }
    assert_open(&pipe, &arms, 3);
    let wall = pipe.thinnest_wall(Taper::STANDARD).unwrap().unwrap().size;
    assert!(wall > 1.95 && wall < 2.01, "{wall}");
}

/// Two arms that start together, and move apart by `x` over a height of 30 mm
fn fork(x: f64) -> [PipeArm; 2] {
    [0.0, x].map(|x| arm(ORIGIN, v3(x, 0.0, 30.0), 10.0))
}

#[test]
fn a_rounded_pipe_with_arms_that_end_together_is_open_and_even() {
    let arms = fork(30.0);
    let pipe = sound(rounded_branched_pipe(&arms, 4.0, WALL));
    assert_open(&pipe, &arms, 2);
    let wall = pipe.thinnest_wall(Taper::STANDARD).unwrap().unwrap().size;
    assert!(wall > 1.9 && wall < 2.02, "{wall}");
    // the upright arm keeps its size at its end
    for x in [-7.0, -5.0] {
        assert_near(pipe.distance_to(v3(x, 0.0, 29.0)), 0.0, 0.01);
    }
}

#[test]
fn a_round_without_a_size_or_without_room_is_refused() {
    for radius in [0.0, -3.0, f64::NAN] {
        let e = refused(rounded_branched_pipe(&fork(30.0), radius, WALL));
        assert_eq!(e, SweepError::BadSize);
    }
    // the passages are only 5 mm apart where they end, so there is no room for two walls and a round
    let e = refused(rounded_branched_pipe(&fork(15.0), 12.0, WALL));
    assert_eq!(e, SweepError::TooLarge);
}

#[test]
fn a_crotch_is_rounded_with_a_fillet_and_with_a_blend_where_that_does_not_fit() {
    // the second branch is as wide as the main pipe, so its crotch comes to a point
    for (bore, off) in [(16.0, 0.0101), (20.0, 0.02)] {
        let arms = tee(bore);
        let pipe = sound(rounded_branched_pipe(&arms, 4.0, WALL));
        assert_open(&pipe, &arms, 3);
        // in the plane of both middle lines the round is a quarter of a circle, outside and in the
        // passage
        let middle = v3(bore / 2.0 + 6.0, 0.0, 16.0);
        assert!(off_round(&pipe, middle, [4.0, 6.0]) < off);
        // a grid leaves its error on the faces that it made
        assert_eq!(pipe.most_grid_error() > 0.0, bore == 20.0);
    }
}
