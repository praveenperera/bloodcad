//! Texts, lists and large values of a running model
//!
//! Values of the SDK are here too, as a [`Shared`] one of any size is the same for all who have it
//!
//! Texts and lists can grow without an end, so the only way to make one takes the machine and pays from its budget. A constant of the source is
//! as long as the source, and is the one exception
//!
//! Going through all of one is work as well, however often a loop does it, so that takes the machine too. How long it is, one element
//! and the start cost nothing

use std::ops::Deref;
use std::rc::Rc;

use super::{Flow, Machine};
use crate::source::Span;

/// Letters
#[derive(Clone, Debug)]
pub struct Text {
    letters: Rc<str>,
    /// How many characters it has, which are not its bytes
    count: usize,
}

impl Text {
    /// Letters that the run made, which it pays for
    pub fn new(machine: &mut Machine, letters: &str, span: Span) -> Flow<Self> {
        machine.letters(letters.len(), span)?;
        Ok(Self::of_source(letters))
    }

    /// Letters that stand in the source
    pub fn of_source(letters: &str) -> Self {
        Self {
            count: letters.chars().count(),
            letters: letters.into(),
        }
    }

    /// How many characters it has
    pub fn count(&self) -> usize {
        self.count
    }

    /// All letters, for a step that goes through them
    pub fn read(&self, machine: &mut Machine, span: Span) -> Flow<&str> {
        machine.walk(self.letters.len(), span)?;
        Ok(&self.letters)
    }

    /// Whether it has the same letters
    pub fn is_same(&self, other: &Self, machine: &mut Machine, span: Span) -> Flow<bool> {
        if self.letters.len() != other.letters.len() || Rc::ptr_eq(&self.letters, &other.letters) {
            return Ok(self.letters.len() == other.letters.len());
        }
        Ok(self.read(machine, span)? == other.read(machine, span)?)
    }

    /// All letters, after the run or for somebody who only takes the start
    pub fn letters(&self) -> &str {
        &self.letters
    }
}

/// A text that grows piece by piece, and pays for each before it is there
#[derive(Default)]
pub struct GrowingText(String);

impl GrowingText {
    /// Adds letters at the end
    pub fn push(&mut self, machine: &mut Machine, letters: &str, span: Span) -> Flow<()> {
        machine.letters(letters.len(), span)?;
        self.0.push_str(letters);
        Ok(())
    }

    /// The whole text
    pub fn done(self) -> Text {
        Text::of_source(&self.0)
    }
}

/// The elements of a list
pub struct Elements<K>(Rc<[K]>);

impl<K> Clone for Elements<K> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

impl<K> Elements<K> {
    /// The list without elements, which costs nothing
    pub fn none() -> Self {
        Self([].into())
    }

    /// Elements that are there already, each paid for before the list takes it
    pub fn new(
        machine: &mut Machine,
        elements: impl IntoIterator<Item = K>,
        span: Span,
    ) -> Flow<Self> {
        let mut all = GrowingList::default();
        for element in elements {
            all.push(machine, element, span)?;
        }
        Ok(all.done())
    }
}

impl<K> Elements<K> {
    /// How many there are
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether there is none
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The one at a place
    pub fn get(&self, at: usize) -> Option<&K> {
        self.0.get(at)
    }

    /// The first ones, so many at most
    pub fn start(&self, most: usize) -> &[K] {
        &self.0[..most.min(self.0.len())]
    }

    /// All of them, for a step that goes through them
    pub fn read(&self, machine: &mut Machine, span: Span) -> Flow<&[K]> {
        machine.walk(self.0.len(), span)?;
        Ok(&self.0)
    }
}

/// A list that grows element by element, and pays for each before it is there
pub struct GrowingList<K>(Vec<K>);

impl<K> Default for GrowingList<K> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<K> GrowingList<K> {
    /// Adds an element at the end
    pub fn push(&mut self, machine: &mut Machine, element: K, span: Span) -> Flow<()> {
        machine.elements(1, span)?;
        self.0.push(element);
        Ok(())
    }

    /// The whole list
    pub fn done(self) -> Elements<K> {
        Elements(self.0.into())
    }
}

/// A value of the SDK of any size. All copies that a model holds are the same one
pub struct Shared<T>(Rc<T>);

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

impl<T> Deref for Shared<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T: Clone> Shared<T> {
    /// A value that nobody else has yet
    pub fn new(value: T) -> Self {
        Self(Rc::new(value))
    }

    /// The value for a call that wants one of its own
    ///
    /// Only here does a run copy as much as the value holds, and one call can do it for each element of a list. So each copy looks at
    /// the memory of the run first
    pub fn taken(self, machine: &mut Machine, span: Span) -> Flow<T> {
        if Rc::strong_count(&self.0) > 1 {
            machine.look(span)?;
        }
        Ok(self.into_inner())
    }

    /// The value itself, after the run
    pub fn into_inner(self) -> T {
        Rc::unwrap_or_clone(self.0)
    }
}
