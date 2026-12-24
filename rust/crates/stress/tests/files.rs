//! Files in every format, whole and damaged

use bloodcad_stress::written::{Written, file_judge};
use rayon::prelude::*;

#[test]
fn whole_files_hold_what_was_written_and_damaged_ones_never_stop_a_reader() {
    let refused = Written::ALL.map(|format| {
        let all = (1..401u64).into_par_iter().map(|seed| {
            let v = file_judge(format, seed);
            assert_eq!(v.fault, None, "{} {seed}", format.name());
            // one in four is whole
            assert!(!(v.is_refused && seed % 4 == 0), "{} {seed}", format.name());
            usize::from(v.is_refused)
        });
        all.sum::<usize>()
    });
    // damage that a reader sees. The rest changes a number, or a place that nobody reads
    assert!(refused.iter().all(|&n| n > 150), "{refused:?}");
}
