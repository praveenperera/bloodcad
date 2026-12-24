//! STEP files with exact round faces, read again and held against the part

use bloodcad_stress::exact::{ExactVerdict, exact_judge};
use bloodcad_stress::machined::Machined;
use rayon::prelude::*;

#[test]
fn round_faces_of_random_parts_lie_on_their_surfaces_in_a_step_file() {
    let families = [
        (Machined::Drilled, 95),
        (Machined::Milled, 60),
        (Machined::Turned, 35),
        (Machined::Mixed, 55),
    ];
    for (family, least) in families {
        let all: Vec<ExactVerdict> = (1..13u64)
            .into_par_iter()
            .filter_map(|seed| {
                let v = exact_judge(family, seed).ok()?;
                assert!(
                    v.faults.is_empty(),
                    "{} {seed}: {:?}",
                    family.name(),
                    v.faults
                );
                Some(v)
            })
            .collect();
        let sum = |of: fn(&ExactVerdict) -> usize| all.iter().map(of).sum::<usize>();
        let (exact, facets) = (sum(|v| v.exact), sum(|v| v.facets));
        assert!(
            exact >= least && facets * 5 <= exact,
            "{}: {exact} {facets}",
            family.name()
        );
    }
}
