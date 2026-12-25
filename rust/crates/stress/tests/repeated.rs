//! Random parts in rows, grids and circles, compared place by place with the part itself

use bloodcad_stress::repeated::{Repeated, repeat_judge};
use rayon::prelude::*;

/// Judges the first 40 seeds and returns how many places were compared
fn compared(family: Repeated) -> usize {
    (1..41u64)
        .into_par_iter()
        .map(|seed| {
            let v = repeat_judge(family, seed);
            let name = family.name();
            assert!(v.faults.is_empty(), "{name} {seed} {:?}", v.faults);
            v.samples
        })
        .sum()
}

#[test]
fn copies_lie_where_the_part_does_after_each_step() {
    for family in Repeated::ALL {
        let places = compared(family);
        assert!(places > 1000, "{places} for {}", family.name());
    }
}
