//! Several runs side by side, within the memory and the cores that one command may use

use std::sync::Mutex;
use std::thread;

/// Does something with each of some things, `count` at once, and gives the answers in the order of the things
pub fn side_by_side<T: Sync, R: Send>(
    count: usize,
    all: &[T],
    work: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    let next = Mutex::new(0..all.len());
    let done = Mutex::new(Vec::with_capacity(all.len()));
    let take = || next.lock().ok()?.next();
    thread::scope(|scope| {
        for _ in 0..count.clamp(1, all.len().max(1)) {
            scope.spawn(|| {
                while let Some(i) = take() {
                    let answer = work(&all[i]);
                    if let Ok(mut done) = done.lock() {
                        done.push((i, answer));
                    }
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap_or_default();
    done.sort_by_key(|one| one.0);
    done.into_iter().map(|one| one.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_keep_the_order_of_what_was_asked() {
        let all: Vec<u64> = (0..40).collect();
        let slow = |x: &u64| {
            thread::sleep(std::time::Duration::from_micros(400 - 10 * x));
            x * x
        };
        assert_eq!(
            side_by_side(4, &all, slow),
            all.iter().map(|x| x * x).collect::<Vec<_>>()
        );
    }
}
