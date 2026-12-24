//! Random parts that get longer or shorter, compared place by place with the parts before

use bloodcad_stress::stretched::{Stretched, stretch_judge};
use rayon::prelude::*;

/// Judges the first 60 seeds and returns how many solids came out, and how many were refused
fn sound(family: Stretched) -> (usize, usize) {
    (1..61u64)
        .into_par_iter()
        .map(|seed| {
            let v = stretch_judge(family, seed);
            assert!(
                v.faults.is_empty(),
                "{} {seed} {:?}",
                family.name(),
                v.faults
            );
            assert!(v.samples > 20 || v.solids == 0 || v.refused == 1, "{seed}");
            (v.solids, v.refused)
        })
        .reduce(|| (0, 0), |a, b| (a.0 + b.0, a.1 + b.1))
}

#[test]
fn stretched_parts_are_the_part_before_with_a_gap_or_without_a_slab() {
    assert_eq!(sound(Stretched::Grid), (77, 43));
    assert_eq!(sound(Stretched::Loose), (80, 40));
}
