//! Rounds at the feet of thread ridges and of pipes that end in an oval, against the balls that roll
//! along both sides

use std::f64::consts::PI;

use feruscad_kernel::trig::atan2;
use feruscad_kernel::{
    EdgeError, FaceReach, ORIGIN, RoundOptions, Solid, Tolerance, V3, cylinder, v3,
};
use feruscad_stress::edges::CaseError;
use feruscad_stress::edges::ball::Crotch;
use feruscad_stress::edges::rolled::{
    FlangePipe, oval_on_flange, ridge_on_rod, stands, swept_stands,
};
use rayon::prelude::*;

const STANDARD: Tolerance = Tolerance::STANDARD;

/// Checks the round between both, which has to be one sound body with more material than before
fn check_round(foot: &Crotch, radius: f64) {
    let name = &foot.name;
    let made = foot.rounded(radius, STANDARD).unwrap();
    let (off, places) = foot.off_the_ball(&made, radius);
    assert!(
        off <= foot.slack(radius).unwrap(),
        "{name} radius {radius}: {off}"
    );
    assert!(places > 50, "{name} radius {radius}: {places} places");
    assert!(made.to_mesh().to_solid().is_ok() && made.shell_count() == 1);
    assert!(made.volume() > foot.case(radius).unwrap().solid.volume());
}

/// Checks the feet of a seed, and gives how many had room
fn checked_feet(seed: u64) -> usize {
    let mut feet = stands(seed).unwrap();
    feet.extend(swept_stands(seed).unwrap());
    assert_eq!(feet.len(), 12);
    let has_room = |(foot, radius): &(Crotch, f64)| match foot.rounded(*radius, STANDARD) {
        Ok(_) => {
            check_round(foot, *radius);
            true
        }
        Err(CaseError::Edge(EdgeError::NoRoom(_))) => {
            let faults = foot.room_faults(*radius).unwrap();
            assert_eq!(faults, [""; 0], "{} radius {radius}", foot.name);
            false
        }
        Err(e) => panic!("{} radius {radius}: {e}", foot.name),
    };
    feet.par_iter().filter(|f| has_room(f)).count()
}

#[test]
fn feet_of_posts_ridges_and_pipes_in_any_sizes_are_those_of_a_ball_1() {
    assert!(checked_feet(1) >= 9);
}

#[test]
fn feet_of_posts_ridges_and_pipes_in_any_sizes_are_those_of_a_ball_2() {
    assert!(checked_feet(2) >= 9);
}

#[test]
fn feet_of_posts_ridges_and_pipes_in_any_sizes_are_those_of_a_ball_3() {
    assert!(checked_feet(3) >= 9);
}

#[test]
fn feet_of_posts_ridges_and_pipes_in_any_sizes_are_those_of_a_ball_4() {
    assert!(checked_feet(4) >= 9);
}

/// Whether a ball of `radius` leaves material at a place that is so far over the ground and beside a
/// wall. `cosine` is that of the angle between the ways both look
fn is_filled([over, beside]: [f64; 2], cosine: f64, radius: f64) -> bool {
    let (u, v) = (over - radius, beside - radius);
    let square = (u * u + v * v - 2.0 * u * v * cosine) / (1.0 - cosine * cosine);
    square > radius * radius && v < cosine * u && u < cosine * v
}

#[test]
fn a_thread_ridge_gets_rounds_along_its_flanks_and_around_its_blunt_ends() {
    let (rod, pitch, depth) = (15.0, 4.0, 1.5);
    let foot = ridge_on_rod(rod, pitch, [depth, 1.0]).unwrap();
    [0.2, 0.4, 0.8]
        .into_par_iter()
        .for_each(|r| check_round(&foot, r));
    // the reference refuses the ends too
    let mut all = foot;
    all.places.extend([v3(rod, 0.0, 6.0), v3(rod, 0.0, 14.0)]);
    let r = 0.4;
    let bare = all.case(r).unwrap().solid;
    let made = all.rounded(r, STANDARD).unwrap();
    assert!(made.to_mesh().to_solid().is_ok() && made.shell_count() == 1);
    let surface = made.nearby();
    // a flank leans back by the width that the tooth loses up to its crest, and climbs with the turn
    let lean = 0.8 / depth;
    let climb = pitch / (2.0 * PI * rod);
    let long = (1.0 + lean * lean + climb * climb).sqrt();
    // an even number, so that no place lies on a face of the ridge itself
    let steps: i32 = 8;
    let row = |low: f64, high: f64| {
        (0..steps).map(move |i| low + (high - low) * (f64::from(i) + 0.5) / f64::from(steps))
    };
    let (mut filled, mut in_corner) = (0, 0);
    // the middle of both ends, the way out of the ridge there, and the flank below or above
    for (middle, out, flank) in [
        (6.0, -1.0, -1.0),
        (6.0, -1.0, 1.0),
        (14.0, 1.0, -1.0),
        (14.0, 1.0, 1.0),
    ] {
        for over in row(0.0, 0.5 * r) {
            for past in row(-0.5 * r, 0.5 * r) {
                for down in row(-0.5 * r, 0.5 * r) {
                    let around = rod + over;
                    let y = out * past;
                    let x = (around * around - y * y).sqrt();
                    let p = v3(x, y, middle + flank * (1.0 + down));
                    let half = 1.0 - lean * over;
                    let edge = middle + pitch * atan2(y, x) / (2.0 * PI) + flank * half;
                    let beside = (p.z - edge) * flank / long;
                    if past < 0.0 && beside < 0.0 {
                        continue;
                    }
                    // beyond both faces the lower round counts
                    let by_end = past < 0.0 || is_filled([over, past], 0.0, r);
                    let by_flank = beside < 0.0 || is_filled([over, beside], lean / long, r);
                    let is_wanted = by_end && by_flank;
                    filled += usize::from(is_wanted);
                    in_corner += usize::from(is_wanted && past > 0.0 && beside > 0.0);
                    let is_there = made.contains(p) && !bare.contains(p);
                    let off = surface.nearest(p).distance_to(p);
                    assert!(
                        is_there == is_wanted || off < 0.015,
                        "{off} mm wrong at {p:?}"
                    );
                }
            }
        }
    }
    assert_eq!([filled, in_corner], [508, 110]);
}

#[test]
fn the_foot_of_a_pipe_from_round_to_oval_is_that_of_a_ball() {
    let pipes = [
        (13.0, FlangePipe::Straight),
        (15.0, FlangePipe::Straight),
        (22.0, FlangePipe::Straight),
        (22.0, FlangePipe::Bent),
    ];
    pipes.into_par_iter().for_each(|(wide, kind)| {
        let foot = oval_on_flange(12.0, [7.0, wide], kind).unwrap();
        for r in [0.5, 1.0, 2.0] {
            check_round(&foot, r);
        }
    });
}

/// An upright rod that starts at a height
fn rod(radius: f64, height: f64, z: f64) -> Solid {
    let options = RoundOptions {
        at: v3(0.0, 0.0, z),
        ..RoundOptions::default()
    };
    cylinder(radius, height, options).unwrap()
}

#[test]
fn a_duct_that_leads_through_its_flange_gets_a_round_foot() {
    let pipe = oval_on_flange(12.0, [7.0, 22.0], FlangePipe::Bent)
        .unwrap()
        .stem;
    let ends: [V3; 2] = [ORIGIN, v3(48.0, 0.0, 48.0)];
    let open = pipe.faces_at(&ends, FaceReach::Smooth).unwrap();
    let foot = Crotch {
        name: "duct".into(),
        ground: rod(22.0, 3.0, -3.0).cut(&rod(12.0, 9.0, -6.0)).unwrap(),
        stem: pipe.shell_around(&open, 2.4, STANDARD).unwrap(),
        places: vec![v3(0.0, 14.4, 0.0)],
        way: None,
    };
    [1.0, 2.0]
        .into_par_iter()
        .for_each(|r| check_round(&foot, r));
}
