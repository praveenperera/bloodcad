//! Solids from random bodies of exact surfaces, judged by the exact shapes they were made from

use bloodcad_stress::trimmed::{Trimmed, trimmed_judge};
use rayon::prelude::*;

/// Judges seeds and returns how many were refused
fn sound(family: Trimmed, seeds: impl IntoIterator<Item = u64>) -> usize {
    let seeds: Vec<u64> = seeds.into_iter().collect();
    seeds
        .into_par_iter()
        .map(|seed| {
            let v = trimmed_judge(family, seed);
            let name = family.name();
            assert!(v.faults.is_empty(), "{name} {seed} {:?}", v.faults);
            assert!(!v.is_unbuilt, "{name} {seed}");
            assert!(v.is_solid != v.is_refused, "{name} {seed}");
            usize::from(v.is_refused)
        })
        .sum()
}

#[test]
fn walls_and_turned_faces_lie_on_their_exact_shape() {
    assert_eq!(sound(Trimmed::Prism, 1..13), 0);
    // the search for the place of an edge comes from the far side of 98 and 232
    assert_eq!(sound(Trimmed::Lathe, (1..9).chain([98, 232])), 0);
    // two halves of a ball, whose shared rim does not say which side is meant
    assert_eq!(sound(Trimmed::Lathe, [38]), 1);
}

#[test]
fn free_faces_follow_their_splines_also_between_their_bends() {
    // 69 rises in the middle of a facet along a straight rim
    assert_eq!(sound(Trimmed::Bumpy, (1..9).chain([69])), 0);
    assert_eq!(sound(Trimmed::Alone, 1..9), 0);
}

#[test]
fn faces_from_different_places_are_sewn_together() {
    // corners of 20, 72 and 134 are a little beside the tip of their cone
    assert_eq!(sound(Trimmed::Sewn, (1..5).chain([20, 72, 134])), 0);
}
