//! Limits on time and triangles for everything that runs inside of them

use std::cell::{Cell, RefCell};
use std::convert::Infallible;
use std::fmt;
use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::error::ShapeError;

/// What a run may use. Work that needs more fails with
/// [`ShapeErrorKind::OverBudget`](crate::ShapeErrorKind::OverBudget)
///
/// The threads that this library works with share it. Work that the caller itself moves to other
/// threads inside of [`run`](Self::run), as in `run(|| pool.install(..))`, has no budget there, so
/// its limits do not hold for it. `pool.install(|| budget.run(..))` keeps them
///
/// Work with parallel steps of its own, from `rayon` or a crate that uses it, belongs in
/// [`outside_budget`] when it is done inside of a run
#[derive(Clone, Debug, Default)]
pub struct Budget {
    /// How long everything together may take
    pub time: Option<Duration>,
    /// The most triangles that one solid may have
    pub triangles: Option<usize>,
    /// Another thread sets it to stop the work
    pub stop: Option<Arc<AtomicBool>>,
}

/// After so many small steps, a long search asks whether it may go on. The question costs more than
/// one of the steps
pub(crate) const STEPS: u64 = 1024;

thread_local! {
    /// The small steps of this thread since it last asked
    static STEPPED: Cell<u64> = const { Cell::new(0) };
}

/// Counts small steps of a loop that can be long, and fails once the budget of this thread is used
/// up. A step takes some billionths of a second, and work on two curves counts as [`CURVES`]
///
/// Every loop calls it whose length depends on the shape, unless it goes over the shape only once
#[inline]
pub(crate) fn step(count: usize) -> Result<(), Limit> {
    let steps = STEPPED.get().saturating_add(count as u64);
    if steps < STEPS {
        STEPPED.set(steps);
        return Ok(());
    }
    STEPPED.set(0);
    limit_now().map_or(Ok(()), Err)
}

/// How work asks for its budget, where the same work also has callers that cannot fail
pub(crate) trait Pace {
    /// What ends the work early
    type End;

    /// Counts small steps, as the function [`step`] does
    fn step(count: usize) -> Result<(), Self::End>;
}

/// Ends with the budget of the thread
pub(crate) struct Watched;

impl Pace for Watched {
    type End = Limit;

    #[inline]
    fn step(count: usize) -> Result<(), Limit> {
        step(count)
    }
}

/// Goes on to its end whatever the budget says, so its results are always whole
pub(crate) struct ToTheEnd;

impl Pace for ToTheEnd {
    type End = Infallible;

    #[inline]
    fn step(_: usize) -> Result<(), Infallible> {
        Ok(())
    }
}

/// The steps of a question about two curves, such as where they meet
pub(crate) const CURVES: usize = 32;

/// The limit that a run has come to
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    /// The time is over
    Time,
    /// A solid has too many triangles
    Triangles,
    /// Another thread asked to stop
    Stopped,
}

impl fmt::Display for Limit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Time => "the time of the budget is over",
            Self::Triangles => "a solid has more triangles than the budget allows",
            Self::Stopped => "the run was asked to stop",
        })
    }
}

impl std::error::Error for Limit {}

/// A budget in use
#[derive(Debug)]
struct Watch {
    ends: Option<Instant>,
    triangles: Option<usize>,
    stop: Option<Arc<AtomicBool>>,
    /// The first limit that the run came to. It stays, so nobody can go on by hiding the error
    reached: OnceLock<Limit>,
    /// The budget that this one runs in, which counts too
    outer: Option<Arc<Watch>>,
}

thread_local! {
    static WATCH: RefCell<Option<Arc<Watch>>> = const { RefCell::new(None) };
}

impl Watch {
    /// The limit of this budget, or else of one around it
    ///
    /// Every one around is asked, also when this one is over. Each has to keep a limit of its own, as the
    /// work between two of them can hide this answer
    fn look(&self) -> Option<Limit> {
        let outer = self.outer.as_ref().and_then(|w| w.look());
        if let Some(&limit) = self.reached.get() {
            return Some(limit);
        }
        let is_stopped = self
            .stop
            .as_ref()
            .is_some_and(|s| s.load(Ordering::Relaxed));
        let own = if is_stopped {
            Some(Limit::Stopped)
        } else {
            self.ends
                .is_some_and(|end| Instant::now() >= end)
                .then_some(Limit::Time)
        };
        own.map(|limit| self.reach(limit)).or(outer)
    }

    /// The same for a solid with so many triangles
    fn look_at(&self, triangles: usize) -> Option<Limit> {
        let outer = self.outer.as_ref().and_then(|w| w.look_at(triangles));
        let own = self
            .triangles
            .is_some_and(|most| triangles > most)
            .then_some(Limit::Triangles);
        own.map(|limit| self.reach(limit)).or(outer)
    }

    fn reach(&self, limit: Limit) -> Limit {
        *self.reached.get_or_init(|| limit)
    }
}

/// Puts the budget from before back, also when the work panics
struct Restore(Option<Arc<Watch>>);

impl Drop for Restore {
    fn drop(&mut self) {
        WATCH.with(|w| *w.borrow_mut() = self.0.take());
    }
}

impl Budget {
    /// Wrap work for another thread so it inherits this thread's active budgets,
    /// including their original deadlines and shared stop flags.
    pub fn inherit<T>(work: impl FnOnce() -> T) -> impl FnOnce() -> T {
        let budget = SharedBudget(WATCH.with(|watch| watch.borrow().clone()));
        move || budget.lent_to(work)
    }

    /// Does the work within the limits. Once one of them is reached, the answer is that limit,
    /// whatever the work returns
    pub fn run<R>(&self, work: impl FnOnce() -> R) -> Result<R, Limit> {
        let outer = WATCH.with(|w| w.borrow().clone());
        let watch = Arc::new(Watch {
            ends: self.time.and_then(|t| Instant::now().checked_add(t)),
            triangles: self.triangles,
            stop: self.stop.clone(),
            reached: OnceLock::new(),
            outer: outer.clone(),
        });
        let restore = Restore(outer);
        WATCH.with(|w| *w.borrow_mut() = Some(watch.clone()));
        let made = work();
        drop(restore);
        match watch.look() {
            Some(limit) => Err(limit),
            None => Ok(made),
        }
    }
}

/// Does work that waits for threads of its own, such as that of another crate with `rayon`, with the
/// budget of this thread put aside. Fails when a limit is reached before or after it
///
/// A thread of a pool that waits for others takes on whatever comes, also a whole run of somebody
/// else. That one would count for the budget of this thread otherwise, and be refused for its limits.
/// So the limits do not hold for the work itself either, and a time that is over ends it only once
/// it is done
pub fn outside_budget<R>(work: impl FnOnce() -> R) -> Result<R, Limit> {
    limit_now().map_or(Ok(()), Err)?;
    let made = SharedBudget::hand_out(|_| work());
    limit_now().map_or(Ok(made), Err)
}

/// The limit that the budget of this thread has come to. It stays, so an error that comes with one may
/// only say that the work did not finish, and nothing about the shape
pub fn limit_now() -> Option<Limit> {
    WATCH.with(|w| w.borrow().as_ref().and_then(|w| w.look()))
}

/// Fails once the budget that this thread works in is used up. Long loops ask this now and then
pub fn check_budget() -> Result<(), ShapeError> {
    limit_now().map_or(Ok(()), |limit| Err(limit.into()))
}

/// Fails when a solid with so many triangles goes over the budget
pub(crate) fn check_triangles(count: usize) -> Result<(), Limit> {
    let limit = WATCH.with(|w| w.borrow().as_ref().and_then(|w| w.look_at(count)));
    limit.map_or(Ok(()), Err)
}

/// The budget of one thread, for the threads that work for it. The limits of a budget hold for all
/// of them together
#[derive(Debug)]
pub(crate) struct SharedBudget(Option<Arc<Watch>>);

impl SharedBudget {
    /// Lets the work hand the budget of this thread to pieces, and wait for them.
    ///
    /// The thread itself has none until then. While it waits it can take on a piece of some other
    /// run, or a whole one, which would count as inside of this budget otherwise
    pub(crate) fn hand_out<R>(work: impl FnOnce(&Self) -> R) -> R {
        let budget = Self(WATCH.take());
        let _restore = Restore(budget.0.clone());
        work(&budget)
    }

    /// Does a part of the work in this budget, unless a limit is reached already
    pub(crate) fn within<R>(&self, work: impl FnOnce() -> R) -> Result<R, ShapeError> {
        self.lent_to(|| {
            check_budget()?;
            Ok(work())
        })
    }

    /// Does a part of the work in this budget, also when a limit is reached. The work finds out by
    /// itself then
    pub(crate) fn lent_to<R>(&self, work: impl FnOnce() -> R) -> R {
        let _restore = Restore(WATCH.with(|w| w.replace(self.0.clone())));
        work()
    }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;
