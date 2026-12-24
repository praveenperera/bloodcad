//! Parts made of many blocks whose faces lie on faces of earlier steps

use bloodcad_stress::arrays::{Array, array_judge};
use rayon::prelude::*;

#[test]
fn faces_that_lie_on_faces_of_earlier_steps_leave_no_skin_behind() {
    let mut parts: Vec<(Array, u64)> = Array::ALL
        .into_iter()
        .flat_map(|f| (1..41).map(move |seed| (f, seed)))
        .collect();
    // the first four had a corner that moved with the hair, or was merged into the wrong neighbor.
    // The other two have a block that touches the part along an edge, and were refused
    parts.extend([
        (Array::Bosses, 480),
        (Array::Bosses, 1788),
        (Array::Blocks, 1924),
        (Array::Bosses, 962),
        (Array::Blocks, 25480),
        (Array::Blocks, 25668),
    ]);
    assert_eq!(parts.len(), 166);
    parts.par_iter().for_each(|&(family, seed)| {
        let v = array_judge(family, seed);
        assert_eq!(v.faults, [""; 0], "{family:?} {seed}");
        assert!(!v.refused && v.moved < 1e-7, "{family:?} {seed}: {v:?}");
    });
}
