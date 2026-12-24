//! A few things at once, told in the order in which they end

use std::sync::Mutex;
use std::sync::mpsc;
use std::thread;

use color_eyre::eyre::Result;

/// Does the work for each item with so many threads, and gives each result to `tell`
pub(crate) fn each<T: Send, R: Send>(
    items: Vec<T>,
    jobs: usize,
    work: impl Fn(T) -> Result<R> + Sync,
    mut tell: impl FnMut(R),
) -> Result<()> {
    let left = Mutex::new(items.into_iter());
    let (done, all) = mpsc::channel();
    thread::scope(|scope| {
        for _ in 0..jobs.max(1) {
            let (done, left, work) = (done.clone(), &left, &work);
            scope.spawn(move || {
                loop {
                    let Some(item) = left.lock().ok().and_then(|mut left| left.next()) else {
                        return;
                    };
                    if done.send(work(item)).is_err() {
                        return;
                    }
                }
            });
        }
        drop(done);
        // the first failure ends it, since nobody listens to the threads after it
        all.into_iter().try_for_each(|one| one.map(&mut tell))
    })
}
