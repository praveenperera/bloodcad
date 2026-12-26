//! Random parts laid on the bed in every way, compared with their triangles

use feruscad_stress::digest::digest_laid;
use feruscad_stress::laid::{LaidPart, laid_judge};
use rayon::prelude::*;

/// Judges the first 40 seeds and returns how many parts there were, and how many of them are told to
/// turn
fn sound(family: LaidPart) -> (usize, usize) {
    (1..41u64)
        .into_par_iter()
        .map(|seed| {
            let v = laid_judge(family, seed);
            let name = family.name();
            assert!(v.faults.is_empty(), "{name} {seed} {:?}", v.faults);
            assert!(v.ways >= 6 || v.is_refused, "{name} {seed}");
            (usize::from(!v.is_refused), usize::from(v.gain.is_some()))
        })
        .reduce(|| (0, 0), |a, b| (a.0 + b.0, a.1 + b.1))
}

#[test]
fn every_way_to_lay_a_part_is_what_its_triangles_say() {
    assert_eq!(LaidPart::ALL.map(sound), [(40, 24), (40, 33), (40, 36)]);
}

#[test]
fn the_same_seed_gives_the_same_bits() {
    let first = |family| digest_laid(family, 1);
    assert_eq!(LaidPart::ALL.map(first), LaidPart::ALL.map(first));
}
