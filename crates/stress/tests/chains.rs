//! Booleans one after the other, each made with all triangles as well

use feruscad_stress::cases::Family;
use feruscad_stress::chains::{chain_judge, line_judge};
use rayon::prelude::*;

#[test]
fn a_boolean_gives_the_same_result_when_nothing_is_left_out() {
    let runs: Vec<(Family, u64)> = Family::ALL
        .into_iter()
        .flat_map(|f| (1..7).map(move |seed| (f, seed)))
        .collect();
    let kept: usize = runs
        .par_iter()
        .map(|&(family, seed)| {
            let v = chain_judge(family, seed);
            assert_eq!(v.faults, [""; 0], "{family:?} {seed}");
            v.kept
        })
        .sum();
    // of 594 steps
    assert!(kept > 500, "{kept}");
}

#[test]
fn chains_that_once_told_the_ways_apart_no_longer_do() {
    let runs = [
        // two triangles with all corners on one line faced each other or not, by where the copy of
        // one started
        (Family::Curved, 50114),
        // folds that were still there after the last round of filling
        (Family::Scale, 1559),
        (Family::Curved, 2217),
        (Family::NearlyFlush, 1435),
        (Family::Echo, 1952),
        // two faces 0.000001 mm apart were a film or not, by which one the search came to first
        (Family::Corner, 500427),
        // a place too thin for a file that came with one of the solids made the Boolean try other
        // nudges or not
        (Family::Curved, 500270),
        (Family::Curved, 2000870),
        (Family::Echo, 500490),
        (Family::Echo, 2000597),
        (Family::Scale, 501259),
    ];
    runs.par_iter().for_each(|&(family, seed)| {
        let v = chain_judge(family, seed);
        assert_eq!(v.faults, [""; 0], "{family:?} {seed}");
        assert!(v.kept > 0);
    });
}

#[test]
fn a_triangle_whose_corners_all_lie_on_one_line_comes_out_as_when_nothing_is_left_out() {
    for (family, seed) in [
        (Family::Mixed, 3),
        (Family::Touching, 63),
        (Family::Thin, 3),
        (Family::Thin, 101),
        (Family::Echo, 49),
    ] {
        let v = line_judge(family, seed);
        assert_eq!(v.faults, [""; 0], "{family:?} {seed}");
        assert_eq!(v.steps, 9);
        assert!(v.kept > 6);
    }
}
