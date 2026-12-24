//! Random solids that get fewer triangles, against a judge that shares nothing with the kernel

use bloodcad_kernel::{
    BoxPosition, FewerOptions, ORIGIN, RingOptions, Tolerance, block, sphere, v3,
};
use bloodcad_stress::cases::Family;
use bloodcad_stress::thinned::{Thinned, ThinnedPart, ThinnedVerdict, fault_of, thinned_judge};

/// Every solid of the seeds has to come out right, and some triangles have to go
fn all_right(kind: Thinned, seeds: &[u64]) {
    let mut gone_in_all = 0;
    for &seed in seeds {
        let parts = kind.solids(seed, 6);
        assert!(!parts.is_empty(), "{} {seed} builds nothing", kind.name());
        for part in parts {
            match thinned_judge(&part) {
                ThinnedVerdict::Right { gone } => gone_in_all += gone,
                bad => panic!(
                    "{} {seed}, {} within {}: {bad:?}",
                    kind.name(),
                    part.label,
                    part.within
                ),
            }
        }
    }
    assert!(gone_in_all > 0, "{} lost no triangle", kind.name());
}

#[test]
fn random_solids_are_as_close_as_they_say() {
    all_right(Thinned::Pair(Family::Mixed), &[2]);
    all_right(Thinned::Pair(Family::TurnedGrid), &[2, 4]);
    all_right(Thinned::Pair(Family::NearlyFlush), &[1]);
    all_right(Thinned::Pair(Family::Thin), &[1]);
    all_right(Thinned::Pair(Family::Curved), &[4]);
    all_right(Thinned::Pair(Family::Scale), &[4]);
}

#[test]
fn a_place_that_stays_too_far_keeps_its_points_and_nothing_is_refused() {
    all_right(Thinned::Pair(Family::Thin), &[311]);
}

/// Of the first 3,000 seeds, those where the gap closes too far when only opposite faces count
#[test]
fn a_gap_between_two_close_bodies_stays_at_least_half_as_wide() {
    all_right(Thinned::Gaps, &[141, 1908, 2934]);
}

fn ball() -> ThinnedPart {
    let options = RingOptions {
        tolerance: Tolerance::new(0.02, 8.0).unwrap(),
        ..RingOptions::default()
    };
    ThinnedPart {
        label: "ball",
        solid: sphere(5.0, options).unwrap(),
        within: 0.4,
        options: FewerOptions::default(),
        gap: None,
    }
}

#[test]
fn the_judge_notices_a_surface_that_moved_farther_than_told() {
    let part = ball();
    let made = part.solid.with_fewer_triangles(part.within, &part.options);
    let made = made.unwrap();
    assert_eq!(fault_of(&part, &made.solid, made.farthest), None);
    let fault = fault_of(&part, &made.solid, 0.2).unwrap();
    assert!(fault.contains("mm away, not 0.2"), "{fault}");
}

#[test]
fn the_judge_notices_a_solid_that_lost_more_than_triangles() {
    let part = ball();
    let far = block(v3(1.0, 1.0, 1.0), BoxPosition::Center(v3(20.0, 0.0, 0.0))).unwrap();
    let two = ThinnedPart {
        solid: part.solid.union(&far).unwrap(),
        ..ball()
    };
    let fault = fault_of(&two, &part.solid, 0.4);
    assert_eq!(fault.as_deref(), Some("holes or bodies changed"));
    let small = block(v3(6.0, 6.0, 6.0), BoxPosition::Center(ORIGIN)).unwrap();
    let fault = fault_of(&part, &small, 0.1).unwrap();
    assert!(fault.starts_with("volume "), "{fault}");
    let fault = fault_of(&part, &part.solid, 0.5).unwrap();
    assert_eq!(fault, "0.5 mm is more than allowed");
}
