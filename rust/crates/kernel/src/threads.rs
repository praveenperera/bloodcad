//! Work on several threads, with the same results as on one
//!
//! Every answer comes back in the place of its question, and no work sees what another one does. So
//! nothing depends on how many threads there are or which one is first. A program sets their number
//! with `RAYON_NUM_THREADS` or a pool of `rayon`

use rayon::prelude::*;

use crate::budget::Allowance;

/// Does the same work for each item, in any order and on any thread, and gives the results in the
/// order of the items
///
/// All of it counts for the [`Budget`](crate::Budget) of this thread. For work that takes much
/// longer than handing it to a thread, which is some millionths of a second
pub fn in_parallel<'a, T: Sync, R: Send>(
    items: &'a [T],
    work: impl Fn(&'a T) -> R + Sync,
) -> Vec<R> {
    if let [only] = items {
        return vec![work(only)];
    }
    let allowance = Allowance::of_this_thread();
    items
        .par_iter()
        // each item can be long, so any thread may take the next one
        .with_max_len(1)
        .map(|item| allowance.clone().run(|| work(item)))
        .collect()
}

/// Does two things that need nothing from each other, on two threads where `is_long`
pub(crate) fn both<A: Send, B: Send>(
    is_long: bool,
    first: impl FnOnce() -> A + Send,
    second: impl FnOnce() -> B + Send,
) -> (A, B) {
    if !is_long {
        return (first(), second());
    }
    let allowance = Allowance::of_this_thread();
    let other = allowance.clone();
    rayon::join(|| allowance.run(first), || other.run(second))
}
