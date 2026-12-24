//! Numbers of points, triangles and their sides, each with a type of its own, and lists that only
//! take the right one

use std::marker::PhantomData;
use std::ops::{Index, IndexMut};

/// A number that counts the rows of a [`Table`]
pub trait Id: Copy + Eq {
    /// The number of a row. Panics beyond 4 billion, which [`Table`] never reaches
    fn new(row: usize) -> Self;
    /// The row that it names
    fn row(self) -> usize;
}

macro_rules! id {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(u32);

        impl $crate::ids::Id for $name {
            #[inline]
            fn new(row: usize) -> Self {
                Self(u32::try_from(row).expect("a table has fewer than 4 billion rows"))
            }
            #[inline]
            fn row(self) -> usize {
                self.0 as usize
            }
        }
    };
}
pub(crate) use id;

id! {
    /// A corner point of a mesh
    PointId
}
id! {
    /// A triangle of a mesh
    Triangle
}
id! {
    /// One side of a triangle. Sides 0 to 2 belong to triangle 0, and side `h` runs from corner `h`
    /// to the next one
    ///
    /// A side also stands for the corner where it starts
    Side
}

/// How the numbers of triangles and of their sides hang together
macro_rules! three_sides {
    ($triangle:ident, $side:ident) => {
        impl $side {
            /// The triangle that it belongs to
            #[inline]
            pub fn triangle(self) -> $triangle {
                $triangle(self.0 / 3)
            }

            /// The next side of the same triangle
            #[inline]
            pub fn after(self) -> Self {
                if self.0 % 3 == 2 {
                    Self(self.0 - 2)
                } else {
                    Self(self.0 + 1)
                }
            }

            /// The side before it in the same triangle
            #[inline]
            pub fn before(self) -> Self {
                if self.0.is_multiple_of(3) {
                    Self(self.0 + 2)
                } else {
                    Self(self.0 - 1)
                }
            }

            /// 0, 1 or 2 within its triangle
            #[inline]
            pub(crate) fn place(self) -> usize {
                (self.0 % 3) as usize
            }
        }

        impl $triangle {
            /// Its three sides in order
            #[inline]
            pub fn sides(self) -> [$side; 3] {
                let first = self.0 * 3;
                [$side(first), $side(first + 1), $side(first + 2)]
            }

            /// Side 0, 1 or 2
            #[inline]
            pub(crate) fn side(self, place: usize) -> $side {
                self.sides()[place]
            }
        }
    };
}
pub(crate) use three_sides;

three_sides!(Triangle, Side);

/// A list whose rows are numbered by one kind of [`Id`], so that the number of a side cannot pick a
/// triangle
pub struct Table<I, T> {
    rows: Vec<T>,
    of: PhantomData<fn(I)>,
}

impl<I: Id, T> Table<I, T> {
    /// A list without rows
    pub fn new() -> Self {
        Self::from(Vec::new())
    }

    /// A list without rows that has room for some
    pub fn with_capacity(rows: usize) -> Self {
        Self::from(Vec::with_capacity(rows))
    }

    /// The same value in every row
    pub fn filled(rows: usize, value: T) -> Self
    where
        T: Clone,
    {
        Self::from(vec![value; rows])
    }

    /// Makes room for so many more rows
    pub(crate) fn reserve(&mut self, rows: usize) {
        self.rows.reserve(rows);
    }

    /// Adds a row and gives its number
    #[inline]
    pub fn push(&mut self, value: T) -> I {
        let id = I::new(self.rows.len());
        self.rows.push(value);
        id
    }

    /// How many rows it has
    #[inline]
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// Whether it has no row
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The numbers of all rows
    #[inline]
    pub fn ids(
        &self,
    ) -> impl DoubleEndedIterator<Item = I> + ExactSizeIterator + Clone + use<I, T> {
        (0..self.rows.len()).map(I::new)
    }

    /// The rows
    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, T> {
        self.rows.iter()
    }

    /// The rows, to change them
    #[inline]
    pub fn iter_mut(&mut self) -> std::slice::IterMut<'_, T> {
        self.rows.iter_mut()
    }

    /// Each row with its number
    pub fn numbered(&self) -> impl DoubleEndedIterator<Item = (I, &T)> + ExactSizeIterator {
        self.rows
            .iter()
            .enumerate()
            .map(|(row, value)| (I::new(row), value))
    }

    /// The rows as a plain slice
    #[inline]
    pub fn as_slice(&self) -> &[T] {
        &self.rows
    }

    /// Forgets all rows from number `rows` on
    pub(crate) fn truncate(&mut self, rows: usize) {
        self.rows.truncate(rows);
    }

    /// The rows as a plain list
    pub fn into_vec(self) -> Vec<T> {
        self.rows
    }

    /// The row, if there is one with this number
    pub fn get(&self, id: I) -> Option<&T> {
        self.rows.get(id.row())
    }

    /// Another value for each row
    pub fn map<U>(&self, f: impl FnMut(&T) -> U) -> Table<I, U> {
        Table::from(self.rows.iter().map(f).collect::<Vec<_>>())
    }
}

impl<I: Id> Table<I, bool> {
    /// The numbers of the rows that hold `true`, in order. Quick where they are few
    pub(crate) fn marked(&self) -> impl Iterator<Item = I> {
        let mut from = 0;
        std::iter::from_fn(move || {
            let row = self.next_marked(from)?;
            from = row + 1;
            Some(I::new(row))
        })
    }

    /// The first row from number `from` on that holds `true`
    pub(crate) fn next_marked(&self, from: usize) -> Option<usize> {
        // looking at many rows at once skips those without a mark several times faster
        const AT_ONCE: usize = 64;
        let mut row = from;
        loop {
            let rest = self.rows.get(row..)?;
            match rest.first_chunk::<AT_ONCE>() {
                Some(some) if !some.iter().fold(false, |any, &is| any | is) => row += AT_ONCE,
                _ => {
                    let near = &rest[..rest.len().min(AT_ONCE)];
                    if near.is_empty() {
                        return None;
                    }
                    if let Some(k) = near.iter().position(|&is| is) {
                        return Some(row + k);
                    }
                    row += near.len();
                }
            }
        }
    }
}

impl<I, T> From<Vec<T>> for Table<I, T> {
    fn from(rows: Vec<T>) -> Self {
        Self {
            rows,
            of: PhantomData,
        }
    }
}

impl<I, T> FromIterator<T> for Table<I, T> {
    fn from_iter<A: IntoIterator<Item = T>>(rows: A) -> Self {
        Self::from(rows.into_iter().collect::<Vec<_>>())
    }
}

impl<I, T> Extend<T> for Table<I, T> {
    fn extend<A: IntoIterator<Item = T>>(&mut self, rows: A) {
        self.rows.extend(rows);
    }
}

impl<I: Id, T> Default for Table<I, T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<I, T: Clone> Clone for Table<I, T> {
    fn clone(&self) -> Self {
        Self::from(self.rows.clone())
    }
}

impl<I, T: PartialEq> PartialEq for Table<I, T> {
    fn eq(&self, other: &Self) -> bool {
        self.rows == other.rows
    }
}

impl<I, T: std::fmt::Debug> std::fmt::Debug for Table<I, T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.rows.fmt(f)
    }
}

impl<I: Id, T> Index<I> for Table<I, T> {
    type Output = T;
    #[inline]
    fn index(&self, id: I) -> &T {
        &self.rows[id.row()]
    }
}

impl<I: Id, T> IndexMut<I> for Table<I, T> {
    #[inline]
    fn index_mut(&mut self, id: I) -> &mut T {
        &mut self.rows[id.row()]
    }
}

impl<'a, I, T> IntoIterator for &'a Table<I, T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.rows.iter()
    }
}
