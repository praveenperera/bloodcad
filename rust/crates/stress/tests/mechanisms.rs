//! Assemblies and mechanisms against places and shapes that are known from how they were made

use bloodcad_stress::mechanisms::{JointKind, Mechanism};
use rayon::prelude::*;

/// Judges the seeds of a family, and gives how many were refused and how many things were compared
fn judged(family: Mechanism, seeds: std::ops::Range<u64>) -> (usize, usize) {
    let verdicts: Vec<_> = seeds
        .into_par_iter()
        .map(|seed| (seed, family.judge(seed)))
        .collect();
    // the harness loses what a thread of the pool says as it panics
    let faults: Vec<_> = verdicts
        .iter()
        .filter(|(_, v)| !v.faults.is_empty())
        .map(|(seed, v)| (seed, &v.faults))
        .collect();
    assert!(faults.is_empty(), "{family:?}: {faults:#?}");
    let refused = verdicts.iter().filter(|(_, v)| v.refused.is_some());
    let compared = verdicts.iter().map(|(_, v)| v.compared);
    (refused.count(), compared.sum())
}

#[test]
fn mated_parts_are_where_their_mates_want_them() {
    // some mates can hold, and the solver does not find how
    let (refused, compared) = judged(Mechanism::Chains, 0..150);
    assert!(refused <= 4 && compared > 900, "{refused} {compared}");
    let (refused, compared) = judged(Mechanism::Loops, 0..150);
    assert!(refused <= 40 && compared > 600, "{refused} {compared}");
    let (refused, _) = judged(Mechanism::Linkages, 0..150);
    assert_eq!(refused, 0);
}

#[test]
fn mates_that_contradict_each_other_are_refused_or_hold_after_all() {
    let (refused, _) = judged(Mechanism::Torn, 0..150);
    assert!((60..100).contains(&refused), "{refused}");
    // no mate held here at all, and the count of the freedoms went below zero
    assert_eq!(judged(Mechanism::Torn, 334..335).0, 1);
}

#[test]
fn boxes_in_a_tree_are_where_their_places_put_them_and_apart_where_a_plane_fits_between() {
    assert_eq!(judged(Mechanism::Trees, 0..100).0, 0);
    assert_eq!(judged(Mechanism::Axes, 0..100), (0, 400));
}

#[test]
fn flanks_of_gears_and_rings_are_involutes() {
    let (refused, compared) = judged(Mechanism::Gears, 0..60);
    assert!(refused <= 10 && compared > 100_000, "{refused} {compared}");
}

#[test]
fn pairs_of_gears_stay_apart_by_the_gap_that_is_told() {
    let (refused, compared) = judged(Mechanism::Meshes, 0..150);
    assert!(refused <= 30 && compared > 750, "{refused} {compared}");
}

#[test]
fn racks_bevels_and_worms_run_over_a_whole_tooth_without_an_overlap() {
    for family in [Mechanism::Racks, Mechanism::Bevels, Mechanism::Worms] {
        let (refused, compared) = judged(family, 0..12);
        assert!(
            refused <= 4 && compared > 50,
            "{family:?}: {refused} {compared}"
        );
    }
}

#[test]
fn planetary_trains_and_sets_run_over_a_whole_tooth_and_keep_their_gap() {
    for family in [Mechanism::Trains, Mechanism::Sets] {
        let (refused, compared) = judged(family, 0..10);
        assert!(
            refused <= 4 && compared > 10_000,
            "{family:?}: {refused} {compared}"
        );
    }
}

#[test]
fn step_drives_move_their_wheel_as_the_pin_does_and_hold_it() {
    let (refused, compared) = judged(Mechanism::Steps, 0..16);
    assert!(refused <= 4 && compared > 900, "{refused} {compared}");
}

#[test]
fn boxes_that_slide_or_turn_stop_at_the_first_wall_in_their_way_however_thin() {
    let (refused, compared) = judged(Mechanism::Rails, 0..300);
    assert!(refused == 0 && compared > 330, "{refused} {compared}");
    // some arms are in a wall from the start, which has no truth here
    let (refused, compared) = judged(Mechanism::Arms, 0..300);
    assert!(refused <= 16 && compared > 320, "{refused} {compared}");
}

#[test]
fn pendulums_meet_when_their_corners_do() {
    let (refused, compared) = judged(Mechanism::Swings, 0..100);
    assert!(refused == 0 && compared > 39_000, "{refused} {compared}");
}

#[test]
fn sleds_rest_on_the_highest_rib_under_them_and_run_into_no_other() {
    // a rib that stands in the way of a sled is a collision and no place to rest
    let (refused, compared) = judged(Mechanism::Sleds, 0..300);
    assert!(refused <= 114 && compared > 740, "{refused} {compared}");
}

/// Before the whole way was proven, 103 of 300 stills, 6 of 300 gaps, 19 of 300 stacks and 3 of 1,000
/// hubs were told wrong
#[test]
fn an_answer_of_a_motion_promises_no_more_than_it_proved() {
    let (refused, compared) = judged(Mechanism::Stills, 0..300);
    assert!(refused == 0 && compared > 1_050, "{refused} {compared}");
    let (refused, compared) = judged(Mechanism::Gaps, 0..300);
    assert!(refused == 0 && compared > 440, "{refused} {compared}");
    let (refused, compared) = judged(Mechanism::Stacks, 0..150);
    assert!(refused <= 5 && compared > 1_300, "{refused} {compared}");
    let (refused, compared) = judged(Mechanism::Hubs, 0..30);
    assert!(refused <= 1 && compared > 80, "{refused} {compared}");
}

/// Before every way around a corner counted, 122 of 1,000 pins went through the ground under a dent
#[test]
fn a_pin_stops_at_the_tip_of_a_dent_however_little_its_facets_turn() {
    let (refused, compared) = judged(Mechanism::Dents, 0..300);
    assert!(refused == 0 && compared == 600, "{refused} {compared}");
}

/// Before the whole range was proven, 50 of 1,000 counted as joined while one part turned
#[test]
fn joined_parts_move_alike_over_the_whole_range() {
    assert_eq!(judged(Mechanism::Joins, 0..300), (0, 300));
}

#[test]
fn a_round_knob_goes_as_far_in_its_hole_as_the_judge_of_files_says() {
    let (refused, compared) = judged(Mechanism::Knobs, 2001..2013);
    assert!(refused == 0 && compared > 12, "{refused} {compared}");
}

/// Every kind of joint, and how many of 60 seeds have sizes that cannot be
const JOINTS: [(JointKind, usize); 10] = [
    (JointKind::Hinges, 28),
    (JointKind::Flaps, 39),
    (JointKind::Lids, 20),
    (JointKind::Hooks, 28),
    (JointKind::Slides, 13),
    (JointKind::Balls, 19),
    (JointKind::Lugs, 22),
    (JointKind::Jars, 20),
    (JointKind::Pockets, 12),
    (JointKind::Latches, 22),
];

#[test]
fn joints_of_random_sizes_print_without_support_and_keep_their_clearance() {
    for (kind, none) in JOINTS {
        let (refused, compared) = judged(Mechanism::Joints(kind), 0..60);
        assert!(
            refused == none && compared > 120,
            "{kind:?}: {refused} {compared}"
        );
    }
}

#[test]
fn a_ball_joint_swings_clear_of_its_posts_or_says_where_it_does_not() {
    let (refused, compared) = judged(Mechanism::Leans, 0..12);
    assert!(refused <= 4 && compared > 12, "{refused} {compared}");
}

#[test]
fn proofs_of_joints_agree_with_the_judge_of_files() {
    for (kind, _) in JOINTS {
        // round parts in round sockets take the judge long
        let is_round = matches!(kind, JointKind::Balls | JointKind::Lugs | JointKind::Jars);
        let seeds = if is_round { 1..3 } else { 1..6 };
        let (_, compared) = judged(Mechanism::Checked(kind), seeds);
        assert!(compared > 10, "{kind:?}: {compared}");
    }
}
