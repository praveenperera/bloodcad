//! Work on several threads at once, within the budget of the thread that asks for it
//!
//! Every piece of work gives its result a place of its own, so the outcome is the same for any
//! number of threads

use rayon::iter::{IndexedParallelIterator, IntoParallelRefIterator, ParallelIterator};
use rayon::slice::ParallelSliceMut;

use crate::budget::SharedBudget;
use crate::error::ShapeError;

/// Does the same work for each item, in any order and on any thread, and gives the results in the
/// order of the items
///
/// All of it counts for the [`Budget`](crate::Budget) of this thread. For work that takes much
/// longer than handing it to a thread, which is some millionths of a second. A program sets the
/// number of threads with `RAYON_NUM_THREADS` or a pool of `rayon`
pub fn in_parallel<'a, T: Sync, R: Send>(
    items: &'a [T],
    work: impl Fn(&'a T) -> R + Sync,
) -> Vec<R> {
    if let [only] = items {
        return vec![work(only)];
    }
    SharedBudget::hand_out(|budget| {
        items
            .par_iter()
            // each item can be long, so any thread may take the next one
            .with_max_len(1)
            .map(|item| budget.lent_to(|| work(item)))
            .collect()
    })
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
    SharedBudget::hand_out(|budget| {
        rayon::join(|| budget.lent_to(first), || budget.lent_to(second))
    })
}

/// The result of the work for each item, in the order of the items. Fails once the budget is used
/// up, and then leaves out what no thread has begun
pub(crate) fn map_all<T: Sync, R: Send>(
    items: &[T],
    work: impl Fn(&T) -> R + Sync,
) -> Result<Vec<R>, ShapeError> {
    SharedBudget::hand_out(|budget| {
        let pieces = items.par_iter();
        pieces.map(|item| budget.within(|| work(item))).collect()
    })
}

/// Lets the work fill in each row of a table, by the number of the row
pub(crate) fn fill_rows<T: Send>(
    table: &mut [T],
    row: usize,
    work: impl Fn(usize, &mut [T]) + Sync,
) -> Result<(), ShapeError> {
    SharedBudget::hand_out(|budget| {
        let rows = table.par_chunks_mut(row).enumerate();
        rows.try_for_each(|(i, out)| budget.within(|| work(i, out)))
    })
}

#[cfg(test)]
mod steps;

#[cfg(test)]
mod tests {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, Barrier};
    use std::thread;
    use std::time::Duration;

    use super::{both, fill_rows, in_parallel, map_all};
    use crate::budget::{Budget, Limit, check_budget, check_triangles, outside_budget};

    #[test]
    fn results_stay_in_order() {
        let items: Vec<usize> = (0..1000).collect();
        let squares = map_all(&items, |i| i * i).unwrap();
        assert_eq!(squares[999], 998_001);
        assert!(squares.is_sorted());
        let mut table = vec![0; 35];
        fill_rows(&mut table, 7, |i, row| row.fill(i)).unwrap();
        assert_eq!(table[6..8], [0, 1]);
        assert_eq!(table[34], 4);
    }

    #[test]
    fn a_budget_holds_in_every_thread() {
        let items: Vec<usize> = (0..64).collect();
        let budget = Budget {
            triangles: Some(10),
            ..Budget::default()
        };
        let refused = budget.run(|| {
            let found = map_all(&items, |_| check_triangles(11).is_err()).unwrap_or_default();
            assert!(found.iter().all(|&is| is));
        });
        assert_eq!(refused, Err(Limit::Triangles));
        // the budget ends with its run, also in threads that worked for it
        assert!(map_all(&items, |_| check_triangles(11)).unwrap()[0].is_ok());
    }

    #[test]
    fn work_stops_once_the_budget_is_used_up() {
        let stop = Arc::new(AtomicBool::new(false));
        let budget = Budget {
            stop: Some(stop.clone()),
            ..Budget::default()
        };
        let done = AtomicUsize::new(0);
        let items: Vec<usize> = (0..100_000).collect();
        let ended = budget.run(|| {
            map_all(&items, |_| {
                done.fetch_add(1, Ordering::Relaxed);
                stop.store(true, Ordering::Relaxed);
            })
            .is_err()
        });
        assert_eq!(ended, Err(Limit::Stopped));
        // each thread may have been in the middle of one piece
        assert!(done.load(Ordering::Relaxed) <= rayon::current_num_threads());
        let late = Budget {
            time: Some(Duration::ZERO),
            ..Budget::default()
        };
        assert_eq!(
            late.run(|| map_all(&items, |_| check_budget())).err(),
            Some(Limit::Time)
        );
    }

    /// Whether a run without limits passes that begins on a thread of a run with a limit, while that
    /// one waits for `work` on two pieces
    fn is_let_alone_beside(work: impl Fn(&(dyn Fn() + Sync)) + Sync) -> bool {
        let small = Budget {
            triangles: Some(10),
            ..Budget::default()
        };
        let pool = rayon::ThreadPoolBuilder::new().num_threads(2).build();
        let pool = pool.unwrap();
        let (has_begun, is_second_over) = (Barrier::new(3), Barrier::new(2));
        let first = || {
            let own = rayon::current_thread_index();
            let piece = || {
                // each thread of the pool has one of the pieces
                has_begun.wait();
                if rayon::current_thread_index() != own {
                    is_second_over.wait();
                }
            };
            small.run(|| work(&piece))
        };
        let made = thread::scope(|scope| {
            scope.spawn(|| pool.install(first));
            has_begun.wait();
            // the thread of the first run waits for its other piece, and takes this one on meanwhile
            let made = pool.install(|| Budget::default().run(|| check_triangles(11).is_ok()));
            is_second_over.wait();
            made
        });
        made == Ok(true)
    }

    #[test]
    fn a_run_never_gets_the_limit_of_another_one_that_waits_on_the_same_thread() {
        assert!(is_let_alone_beside(|piece| {
            in_parallel(&[0, 1], |_| piece());
        }));
        // and the same where a crate that knows nothing of budgets does the waiting
        let foreign = |piece: &(dyn Fn() + Sync)| {
            rayon::join(piece, piece);
        };
        assert!(is_let_alone_beside(|piece| {
            outside_budget(|| foreign(piece)).unwrap();
        }));
        assert!(!is_let_alone_beside(foreign));
    }

    #[test]
    fn work_outside_of_a_budget_begins_and_ends_with_its_limits() {
        let stop = Arc::new(AtomicBool::new(false));
        let budget = Budget {
            triangles: Some(10),
            stop: Some(stop.clone()),
            ..Budget::default()
        };
        let mut told = Vec::new();
        let ended = budget.run(|| {
            // its limits do not hold inside, and hold again after it
            told.push(outside_budget(|| check_triangles(11).is_ok()));
            told.push(outside_budget(|| {
                stop.store(true, Ordering::Relaxed);
                check_budget().is_ok()
            }));
            told.push(outside_budget(|| unreachable!("a limit is reached")));
        });
        assert_eq!(told, [Ok(true), Err(Limit::Stopped), Err(Limit::Stopped)]);
        assert_eq!(ended, Err(Limit::Stopped));
    }

    #[test]
    fn a_thread_has_its_budget_again_after_it_waited() {
        let small = Budget {
            triangles: Some(10),
            ..Budget::default()
        };
        let ended = small.run(|| {
            let halves = both(true, || check_triangles(10), || check_triangles(10));
            assert!(halves.0.is_ok() && halves.1.is_ok());
            let panics = || in_parallel(&[1, 2], |&i| assert_eq!(i, 1, "one piece panics"));
            assert!(catch_unwind(AssertUnwindSafe(panics)).is_err());
            assert!(check_triangles(11).is_err());
        });
        assert_eq!(ended, Err(Limit::Triangles));
    }
}
