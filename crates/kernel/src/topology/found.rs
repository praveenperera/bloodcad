//! How many answers a search has

use crate::inspect_error::{
    InspectError,
    InspectErrorKind::{NotFound, Several},
};

/// None, one or several answers, so that no caller takes the first of many by mistake
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found<T> {
    /// Nothing fits
    None,
    /// The only answer
    One(T),
    /// Two or more answers
    Many(Vec<T>),
}

impl<T> FromIterator<T> for Found<T> {
    fn from_iter<A: IntoIterator<Item = T>>(all: A) -> Self {
        let mut all = all.into_iter();
        let Some(first) = all.next() else {
            return Self::None;
        };
        let Some(second) = all.next() else {
            return Self::One(first);
        };
        Self::Many([first, second].into_iter().chain(all).collect())
    }
}

impl<T> Found<T> {
    /// How many answers there are
    pub fn count(&self) -> usize {
        self.as_slice().len()
    }

    /// The answers in order, maybe none
    pub fn as_slice(&self) -> &[T] {
        match self {
            Self::None => &[],
            Self::One(only) => std::slice::from_ref(only),
            Self::Many(all) => all,
        }
    }

    /// The only answer. Fails with `NotFound` or `Several`
    pub fn one(self) -> Result<T, InspectError> {
        match self {
            Self::None => Err(NotFound.into()),
            Self::One(only) => Ok(only),
            Self::Many(_) => Err(Several.into()),
        }
    }

    /// All answers, at least one. Fails with `NotFound`
    pub fn all(self) -> Result<Vec<T>, InspectError> {
        match self {
            Self::None => Err(NotFound.into()),
            Self::One(only) => Ok(vec![only]),
            Self::Many(all) => Ok(all),
        }
    }
}
