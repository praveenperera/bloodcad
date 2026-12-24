//! Assemblies and mechanisms against places and shapes that are known from how they were made

use bloodcad_stress::mechanisms::Mechanism;
use rayon::prelude::*;

/// Judges the seeds of a family, and gives how many were refused and how many things were compared
fn judged(family: Mechanism, seeds: std::ops::Range<u64>) -> (usize, usize) {
    let verdicts: Vec<_> = seeds
        .into_par_iter()
        .map(|seed| {
            let v = family.judge(seed);
            assert_eq!(v.faults, [""; 0], "{family:?} {seed}");
            (usize::from(v.refused.is_some()), v.compared)
        })
        .collect();
    let sum = |of: fn(&(usize, usize)) -> usize| verdicts.iter().map(of).sum();
    (sum(|v| v.0), sum(|v| v.1))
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
