//! The two ways across a surface that lies flat

use std::ops::{Index, IndexMut};

use crate::vector::{V2, v2};

/// One of the two ways across a surface that is rolled out flat
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Way {
    /// Around the axis of a round surface, or along u of a free one
    X,
    /// Along its side or around its tube, or along v of a free one
    Y,
}

impl Way {
    /// The other of the two
    pub(super) fn other(self) -> Self {
        match self {
            Self::X => Self::Y,
            Self::Y => Self::X,
        }
    }

    /// How far a place is this way
    pub(super) fn of(self, p: V2) -> f64 {
        match self {
            Self::X => p.x,
            Self::Y => p.y,
        }
    }

    /// The place that is `own` this way and `other` the other way
    pub(super) fn place(self, own: f64, other: f64) -> V2 {
        match self {
            Self::X => v2(own, other),
            Self::Y => v2(other, own),
        }
    }
}

/// One value for each of the two ways
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Both<T> {
    pub(super) x: T,
    pub(super) y: T,
}

impl<T> Index<Way> for Both<T> {
    type Output = T;

    fn index(&self, way: Way) -> &T {
        match way {
            Way::X => &self.x,
            Way::Y => &self.y,
        }
    }
}

impl<T> IndexMut<Way> for Both<T> {
    fn index_mut(&mut self, way: Way) -> &mut T {
        match way {
            Way::X => &mut self.x,
            Way::Y => &mut self.y,
        }
    }
}
