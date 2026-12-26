//! Random sweeps, ducts, springs and pipes, and what the judge says about them

use feruscad_kernel::{Loop, ORIGIN, Profile, Solid, Tolerance, V2, revolve, v2, v3};
use feruscad_stress::swept::judge::{SweptVerdict, swept_judge};
use feruscad_stress::swept::made::Made;
use feruscad_stress::swept::spread::{TubeSide, TubeWall};
use feruscad_stress::swept::{End, Swept};

/// Judges the sweeps of some seeds, of which at least `least` have to work and none may be wrong
#[track_caller]
fn check(family: Swept, seeds: impl IntoIterator<Item = u64>, least: usize) {
    let mut right = 0;
    for seed in seeds {
        match swept_judge(family, seed) {
            SweptVerdict::Right => right += 1,
            SweptVerdict::Refused(_) => {}
            SweptVerdict::Wrong(why) => panic!("{} {seed}: {why}", family.name()),
        }
    }
    assert!(right >= least, "only {right} were built");
}

#[test]
fn random_sweeps_are_right_or_refused_with_a_place() {
    for first in [1, 25, 49] {
        check(Swept::Sweeps, first..first + 24, 14);
    }
}

#[test]
fn random_ducts_have_an_even_wall_and_one_open_passage() {
    check(Swept::Ducts, 1..=16, 13);
}

#[test]
fn random_necks_keep_their_passage_or_are_refused() {
    check(Swept::Necks, 1..=60, 40);
}

#[test]
fn necks_that_lost_a_side_or_a_room_stay_right() {
    let seeds = [58, 141, 178, 202, 299, 556, 582, 694, 900, 975, 3177];
    check(Swept::Necks, seeds, 6);
}

#[test]
fn bends_that_are_too_tight_name_a_radius_that_works() {
    check(Swept::TightBends, 1..=24, 24);
}

#[test]
fn sweeps_that_were_wrong_or_refused_without_a_place_stay_right() {
    // points in one place, and a wall that was too thick beside a vanished round
    check(Swept::Sweeps, [187, 248, 855, 335], 0);
    // the path of the last one turns straight back
    check(Swept::Sweeps, [293, 423, 493, 1728], 0);
}

#[test]
fn a_wall_stays_even_beside_sharp_corners_of_the_path_and_of_the_outline() {
    // at a turn of 104 degrees with a flat oval, two bends of an outline that grows, and outlines
    // that twist a lot
    check(Swept::Sweeps, [20125, 3816, 1604, 881], 4);
    // with straight walls beside the corner these two came out, 0.1 mm and 0.28 mm off
    check(Swept::Sweeps, [3049, 1260], 0);
}

#[test]
fn outlines_that_change_or_follow_guides_are_right_or_refused_with_a_place() {
    check(Swept::Changing, 1..=48, 24);
    check(Swept::Guided, 1..=48, 30);
}

#[test]
fn outlines_that_change_beside_a_sharp_corner_of_the_path_are_right() {
    check(Swept::Changing, [8, 205, 228, 350, 848, 1002, 1246], 7);
    // a sharp corner of the outline that grows blunt within one ring
    check(Swept::Changing, [380], 1);
}

#[test]
fn random_lofts_close_or_say_how_far_they_bulge() {
    check(Swept::Lofts, 1..=48, 40);
}

#[test]
fn random_springs_are_closed_as_high_as_they_say_and_as_heavy_as_their_wire() {
    check(Swept::Springs, 1..=30, 27);
}

#[test]
fn more_random_springs_are_closed_as_high_as_they_say_and_as_heavy_as_their_wire() {
    check(Swept::Springs, 31..=60, 28);
}

#[test]
fn random_pipes_have_an_opening_for_every_arm_and_their_whole_wall() {
    check(Swept::Pipes, 1..=24, 24);
}

#[test]
fn random_pipes_with_round_crotches_have_an_opening_for_every_arm() {
    check(Swept::RoundedPipes, [3, 4], 2);
}

fn turned(corners: &[V2]) -> Solid {
    let outline = Profile::new(Loop::polygon(corners).unwrap()).unwrap();
    revolve(&outline, 360.0, Tolerance::new(0.002, 2.0).unwrap()).unwrap()
}

/// A sleeve around a rod of 10 mm, 2 mm thick at both ends and `middle` between them
fn sleeve(middle: f64) -> Solid {
    turned(&[
        v2(10.0, 0.0),
        v2(12.0, 0.0),
        v2(10.0 + middle, 5.0),
        v2(12.0, 10.0),
        v2(10.0, 10.0),
    ])
}

#[test]
fn the_judge_finds_a_wall_that_bulges_and_one_that_is_too_thin() {
    let rod = turned(&[v2(0.0, 0.0), v2(10.0, 0.0), v2(10.0, 10.0), v2(0.0, 10.0)]);
    let up = v3(0.0, 0.0, 1.0);
    let ends = [
        End {
            at: ORIGIN,
            way: up,
        },
        End {
            at: up * 10.0,
            way: up,
        },
    ];
    let judge = TubeWall::new(&rod, &ends, TubeSide::Around, 2.0);
    // the bulge is not taken for a wall beside a corner
    let thick = judge.spread(&sleeve(3.0));
    assert!(thick.thick.by.max(thick.corner.by) > 0.9, "{thick:?}");
    let thin = judge.spread(&sleeve(1.4));
    assert!(thin.thin.by > 0.5 && thin.thin.by < 0.61, "{thin:?}");
    assert!(judge.fault(&sleeve(3.0), 0.05).is_some());
    assert!(judge.fault(&sleeve(1.4), 0.05).is_some());
    assert_eq!(judge.fault(&sleeve(2.0), 0.05), None);
    // a solid rod in place of the sleeve has no wall
    assert!(judge.fault(&rod, 0.05).is_some());
}

/// Counts what comes out of the first seeds. The rest is refused in the reference for the same reasons
fn expect_built(all: &[(Made, usize)]) {
    for &(family, wanted) in all {
        let shapes = (1..=12).flat_map(|seed| family.shapes(seed).unwrap());
        let built = shapes.flatten().filter(|s| s.volume() > 0.0).count();
        assert_eq!(built, wanted, "{}", family.name());
    }
}

#[test]
fn as_many_threads_come_out_as_in_the_reference() {
    expect_built(&[(Made::Threads, 34)]);
}

#[test]
fn as_many_bars_come_out_as_in_the_reference() {
    expect_built(&[(Made::Paths, 30), (Made::Prisms, 19), (Made::Posts, 10)]);
}

#[test]
fn as_many_holes_sums_and_laps_come_out_as_in_the_reference() {
    expect_built(&[
        (Made::Punches, 12),
        (Made::Drafts, 12),
        (Made::Sums, 72),
        (Made::Laps, 24),
    ]);
}
