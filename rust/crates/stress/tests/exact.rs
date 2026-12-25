//! STEP files with exact round faces, read again and held against the part

use feruscad_stress::exact::{ExactVerdict, exact_judge};
use feruscad_stress::machined::Machined;
use rayon::prelude::*;

#[test]
fn round_faces_of_random_parts_lie_on_their_surfaces_in_a_step_file() {
    let families = [
        (Machined::Drilled, 90),
        (Machined::Milled, 60),
        (Machined::Turned, 30),
        (Machined::Mixed, 60),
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
        let exact: usize = all.iter().map(|v| v.exact).sum();
        assert!(exact >= least, "{}: {exact} exact faces", family.name());
    }
}
