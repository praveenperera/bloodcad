//! Things that belong together by their numbers, and lists by number

use std::cmp::Ordering;

use crate::curve::by_place;
use crate::ids::{Id, Table};

/// By the measure, and where that is equal by the number
pub(super) fn by_key<I: Ord>(a: &(f64, I), b: &(f64, I)) -> Ordering {
    by_place(&a.0, &b.0).then_with(|| a.1.cmp(&b.1))
}

/// Numbered things in sets, which have the lowest number in them as their name
pub(super) struct Sets<I> {
    parent: Table<I, I>,
}

impl<I: Id + Ord> Sets<I> {
    /// Each one in a set of its own
    pub(super) fn new(count: usize) -> Self {
        Self {
            parent: (0..count).map(I::new).collect(),
        }
    }

    /// The name of the set that `i` is in
    pub(super) fn root(&mut self, i: I) -> I {
        let mut k = i;
        while self.parent[k] != k {
            self.parent[k] = self.parent[self.parent[k]];
            k = self.parent[k];
        }
        k
    }

    /// Makes one set of two. Gives the names that they had, unless they were one already, the
    /// one that stays first
    pub(super) fn join(&mut self, a: I, b: I) -> Option<(I, I)> {
        let (a, b) = (self.root(a), self.root(b));
        if a == b {
            return None;
        }
        let (stays, goes) = (a.min(b), a.max(b));
        self.parent[goes] = stays;
        Some((stays, goes))
    }
}

/// A list of things for each number, one list after another
pub(super) struct Lists<I, T> {
    items: Vec<T>,
    first: Vec<usize>,
    of: std::marker::PhantomData<fn(I)>,
}

impl<I: Id, T: Copy> Lists<I, T> {
    /// Puts the second of each pair into the list with the number of the first
    pub(super) fn new(count: usize, pairs: &[(I, T)]) -> Self {
        let mut first = vec![0; count + 1];
        for (i, _) in pairs {
            first[i.row() + 1] += 1;
        }
        for i in 0..count {
            first[i + 1] += first[i];
        }
        // each goes to the next free place of its list, so equal numbers keep their order
        let mut items: Vec<T> = pairs.iter().map(|&(_, item)| item).collect();
        let mut next = first.clone();
        for &(i, item) in pairs {
            items[next[i.row()]] = item;
            next[i.row()] += 1;
        }
        Self {
            items,
            first,
            of: std::marker::PhantomData,
        }
    }

    pub(super) fn of(&self, i: I) -> &[T] {
        &self.items[self.first[i.row()]..self.first[i.row() + 1]]
    }
}
