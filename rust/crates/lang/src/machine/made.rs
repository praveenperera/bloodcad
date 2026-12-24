//! Texts and lists of a running model
//!
//! They can grow without an end, so the only way to make one takes the machine and pays from its budget. A constant of the source is
//! as long as the source, and is the one exception

use std::fmt;
use std::ops::Deref;
use std::rc::Rc;

use super::{Flow, Machine};
use crate::source::Span;

/// Letters
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Text(Rc<str>);

impl Text {
    /// Letters that the run made, which it pays for
    pub fn new(machine: &mut Machine, letters: &str, span: Span) -> Flow<Self> {
        machine.letters(letters.len(), span)?;
        Ok(Self(letters.into()))
    }

    /// Letters that stand in the source
    pub fn of_source(letters: &str) -> Self {
        Self(letters.into())
    }
}

impl Deref for Text {
    type Target = str;

    fn deref(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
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
        Text(self.0.into())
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

impl<K> Deref for Elements<K> {
    type Target = [K];

    fn deref(&self) -> &[K] {
        &self.0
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
