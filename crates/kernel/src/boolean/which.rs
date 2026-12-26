//! The two solids of a Boolean

use std::ops::{Index, IndexMut};

/// One of the two solids
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Which {
    First,
    Second,
}

impl Which {
    pub(crate) const BOTH: [Self; 2] = [Self::First, Self::Second];

    #[inline]
    pub(crate) fn other(self) -> Self {
        match self {
            Self::First => Self::Second,
            Self::Second => Self::First,
        }
    }
}

/// The same thing for each of the two solids
#[derive(Clone, Copy, Debug)]
pub(crate) struct Both<T> {
    pub(crate) first: T,
    pub(crate) second: T,
}

impl<T> Both<T> {
    /// Makes it for the first solid and then for the second
    pub(crate) fn from(mut make: impl FnMut(Which) -> T) -> Self {
        Self {
            first: make(Which::First),
            second: make(Which::Second),
        }
    }

    /// The same for something that can fail
    pub(crate) fn try_from<E>(mut make: impl FnMut(Which) -> Result<T, E>) -> Result<Self, E> {
        Ok(Self {
            first: make(Which::First)?,
            second: make(Which::Second)?,
        })
    }
}

impl<T> Index<Which> for Both<T> {
    type Output = T;
    #[inline]
    fn index(&self, which: Which) -> &T {
        match which {
            Which::First => &self.first,
            Which::Second => &self.second,
        }
    }
}

impl<T> IndexMut<Which> for Both<T> {
    #[inline]
    fn index_mut(&mut self, which: Which) -> &mut T {
        match which {
            Which::First => &mut self.first,
            Which::Second => &mut self.second,
        }
    }
}
