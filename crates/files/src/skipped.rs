//! What a reader left out of a file

use std::collections::HashMap;

/// Kinds of things that were left out with their number, in the order in which they come up
#[derive(Debug, Default)]
pub(crate) struct Skipped {
    places: HashMap<String, usize>,
    counts: Vec<(String, usize)>,
}

impl Skipped {
    pub(crate) fn add(&mut self, kind: &str, count: usize) {
        if count == 0 {
            return;
        }
        if let Some(&place) = self.places.get(kind) {
            self.counts[place].1 += count;
            return;
        }
        self.places.insert(kind.into(), self.counts.len());
        self.counts.push((kind.into(), count));
    }

    pub(crate) fn into_counts(self) -> Vec<(String, usize)> {
        self.counts
    }
}
