//! Random frames, compared with their bars place by place

use feruscad_stress::frames::{Framed, frame_judge};
use rayon::prelude::*;

/// Judges the first 40 seeds and returns how many solids came out, and how many were refused
fn sound(family: Framed) -> (usize, usize) {
    (1..41u64)
        .into_par_iter()
        .map(|seed| {
            let v = frame_judge(family, seed);
            let name = family.name();
            assert!(v.faults.is_empty(), "{name} {seed} {:?}", v.faults);
            assert!(v.samples > 30 || v.is_refused, "{name} {seed}");
            (usize::from(v.is_solid), usize::from(v.is_refused))
        })
        .reduce(|| (0, 0), |a, b| (a.0 + b.0, a.1 + b.1))
}

#[test]
fn frames_are_where_their_bars_and_balls_are() {
    assert_eq!(sound(Framed::Loose), (37, 3));
    assert_eq!(sound(Framed::Grid), (26, 14));
}
