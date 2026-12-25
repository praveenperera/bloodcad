//! How numbers come in order

use std::cmp::Ordering;

/// Smaller numbers first
pub(crate) fn by_size(a: &f64, b: &f64) -> Ordering {
    a.partial_cmp(b).unwrap_or(Ordering::Equal)
}

/// By a number first, and by an id where that is equal
pub(crate) fn by_key<I: Ord>(a: &(f64, I), b: &(f64, I)) -> Ordering {
    by_size(&a.0, &b.0).then_with(|| a.1.cmp(&b.1))
}
