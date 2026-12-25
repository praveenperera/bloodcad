//! What a model declares, by its names

use std::collections::BTreeMap;
use std::ops::Index;
use std::rc::Rc;

/// Declarations of one sort. Whoever goes through them meets them in the order of the text, so one text gives the same problems and
/// hints in every run. The maps of Rust have another order in each
pub(super) struct Declared<T> {
    all: Vec<(Rc<str>, T)>,
    places: BTreeMap<Rc<str>, usize>,
}

impl<T> Default for Declared<T> {
    fn default() -> Self {
        Self {
            all: Vec::new(),
            places: BTreeMap::new(),
        }
    }
}

impl<T> Declared<T> {
    /// Takes one more, unless the name is taken. Then nothing changes
    pub(super) fn insert(&mut self, name: Rc<str>, own: T) {
        if self.places.contains_key(&name) {
            return;
        }
        self.places.insert(Rc::clone(&name), self.all.len());
        self.all.push((name, own));
    }

    /// The one with a name
    pub(super) fn get(&self, name: &str) -> Option<&T> {
        self.places.get(name).map(|place| &self.all[*place].1)
    }

    /// The same to change it
    pub(super) fn get_mut(&mut self, name: &str) -> Option<&mut T> {
        self.places.get(name).map(|place| &mut self.all[*place].1)
    }

    /// Whether there is one with a name
    pub(super) fn contains(&self, name: &str) -> bool {
        self.places.contains_key(name)
    }

    /// All names in the order of the text
    pub(super) fn names(&self) -> impl Iterator<Item = &Rc<str>> {
        self.all.iter().map(|(name, _)| name)
    }

    /// All declarations in the order of the text
    pub(super) fn values(&self) -> impl Iterator<Item = &T> {
        self.all.iter().map(|(_, own)| own)
    }
}

impl<T> Index<&Rc<str>> for Declared<T> {
    type Output = T;

    fn index(&self, name: &Rc<str>) -> &T {
        &self.all[self.places[name]].1
    }
}
