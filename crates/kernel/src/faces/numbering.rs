//! The face number of each triangle, where every number has a surface

use std::mem::take;
use std::ops::Deref;

use super::blur::Blur;
use super::names::NameRow;
use super::{FaceNumber, Faces};
use crate::ids::{Id, Table, Triangle};
use crate::surface::Surface;

/// The number of the face for each triangle, and the surface for each number
///
/// Everybody can read the two tables, and only the functions of [`Faces`] here can change them. So
/// no triangle ever has a number without a surface, which whoever reads the surface of a triangle
/// counts on
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Numbering {
    pub(crate) of: Table<Triangle, FaceNumber>,
    pub(crate) surfaces: Table<FaceNumber, Surface>,
}

impl Numbering {
    /// An edit that gives out a number without its surface is wrong itself, so it ends here, and
    /// not in the first search that somebody starts on the finished part
    fn new(of: Table<Triangle, FaceNumber>, surfaces: Table<FaceNumber, Surface>) -> Self {
        let beyond = of.numbered().find(|(_, f)| f.row() >= surfaces.len());
        assert!(
            beyond.is_none(),
            "a triangle has a face number without a surface: {beyond:?} of {}",
            surfaces.len()
        );
        Self { of, surfaces }
    }
}

impl Deref for Faces {
    type Target = Numbering;

    fn deref(&self) -> &Numbering {
        &self.numbering
    }
}

impl Faces {
    /// Faces without names, which no sweep counted and no grid made
    pub(crate) fn new(
        of: Table<Triangle, FaceNumber>,
        surfaces: Table<FaceNumber, Surface>,
    ) -> Self {
        Self {
            numbering: Numbering::new(of, surfaces),
            names: Vec::new(),
            sides: None,
            blur: Blur::default(),
        }
    }

    /// The same faces with another number for each triangle, and all else as it was
    pub(crate) fn with_numbers(self, of: Table<Triangle, FaceNumber>) -> Self {
        let numbering = Numbering::new(of, self.numbering.surfaces);
        Self { numbering, ..self }
    }

    /// Hands out the numbers of all triangles, and leaves faces without any triangle
    pub(crate) fn take_numbers(&mut self) -> Table<Triangle, FaceNumber> {
        take(&mut self.numbering.of)
    }

    /// The same faces with another surface behind each number
    pub(crate) fn with_surfaces(self, surfaces: Table<FaceNumber, Surface>) -> Self {
        let numbering = Numbering::new(self.numbering.of, surfaces);
        Self { numbering, ..self }
    }

    /// The same faces with these names
    pub(crate) fn with_names(self, names: Vec<NameRow>) -> Self {
        Self { names, ..self }
    }

    /// The same faces with these errors from grids
    pub(crate) fn with_blur(self, blur: Blur) -> Self {
        Self { blur, ..self }
    }

    /// The same faces with the walls that a sweep counted, or none where an edit made them
    pub(crate) fn with_sides(self, sides: Option<usize>) -> Self {
        Self { sides, ..self }
    }

    /// Gives out a new number for a face on this surface
    pub(crate) fn add(&mut self, surface: Surface) -> FaceNumber {
        self.numbering.surfaces.push(surface)
    }

    /// Puts another surface behind a number
    pub(crate) fn set_surface(&mut self, f: FaceNumber, surface: Surface) {
        self.numbering.surfaces[f] = surface;
    }

    /// The same faces without the last numbers from `kept` on, which no triangle has any more
    pub(crate) fn without_numbers_from(self, kept: usize) -> Self {
        let surfaces = self.surfaces.iter().take(kept).copied().collect();
        self.with_surfaces(surfaces)
    }

    /// Makes a triangle a part of the face `f`, which has to have its number already
    pub(crate) fn give(&mut self, t: Triangle, f: FaceNumber) {
        assert!(f.row() < self.surfaces.len(), "{f:?} has no surface");
        self.numbering.of[t] = f;
    }
}
