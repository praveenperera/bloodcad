//! A few things at once, told in the order in which they end

use std::sync::Mutex;
use std::sync::mpsc;
use std::thread;

/// Does the work for each item with so many threads, and gives each result to `tell`
pub(crate) fn each<T: Send, R: Send>(
    items: Vec<T>,
    jobs: usize,
    work: impl Fn(T) -> R + Sync,
    tell: impl FnMut(R),
) {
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
        all.into_iter().for_each(tell);
    });
}
