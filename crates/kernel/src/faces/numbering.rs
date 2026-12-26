//! The face number of each triangle, where every number owns one authoritative geometry record

use std::collections::HashMap;
use std::mem::take;
use std::ops::Deref;
use std::sync::Arc;

use super::blur::Blur;
use super::chords::Chords;
use super::geometry::{FaceGeometry, SmoothPatch};
use super::names::NameRow;
use super::{FaceNumber, Faces};
use crate::affine::Affine;
use crate::error::ShapeError;
use crate::ids::{Id, Table, Triangle};
use crate::surface::Surface;
use crate::trimmed::SurfaceSpline;

/// The number of the face for each triangle, and the authoritative geometry for each number
///
/// Everybody can read the two tables, and only the functions of [`Faces`] here can change them. So
/// no triangle ever has a number without a geometry record, and no face can hold conflicting
/// plain and spline records
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Numbering {
    pub(crate) of: Table<Triangle, FaceNumber>,
    pub(crate) geometries: Table<FaceNumber, FaceGeometry>,
}

impl Numbering {
    /// An edit that gives out a number without its geometry is wrong itself, so it ends here, and
    /// not in the first search that somebody starts on the finished part
    fn new(of: Table<Triangle, FaceNumber>, geometries: Table<FaceNumber, FaceGeometry>) -> Self {
        let beyond = of.numbered().find(|(_, f)| f.row() >= geometries.len());
        assert!(
            beyond.is_none(),
            "a triangle has a face number without a geometry: {beyond:?} of {}",
            geometries.len()
        );
        Self { of, geometries }
    }

    /// The authoritative geometry of face `f`
    pub(crate) fn geometry(&self, f: FaceNumber) -> &FaceGeometry {
        &self.geometries[f]
    }

    /// Plain surface classification of face `f` (`Surface::Free` for smooth spline patches)
    pub(crate) fn surface(&self, f: FaceNumber) -> Surface {
        self.geometries[f].surface()
    }

    /// Smooth spline patch of face `f`, if any
    pub(crate) fn smooth_patch(&self, f: FaceNumber) -> Option<&SmoothPatch> {
        self.geometries[f].smooth_patch()
    }

    /// Number of allocated face numbers
    pub(crate) fn face_count(&self) -> usize {
        self.geometries.len()
    }

    /// Plain surface classification for every face number in order
    pub(crate) fn surfaces_iter(&self) -> impl Iterator<Item = Surface> + '_ {
        self.geometries.iter().map(FaceGeometry::surface)
    }
}

impl Deref for Faces {
    type Target = Numbering;

    fn deref(&self) -> &Numbering {
        &self.numbering
    }
}

impl Faces {
    /// Faces with plain surfaces, no names, which no sweep counted and no grid made
    pub(crate) fn new(
        of: Table<Triangle, FaceNumber>,
        surfaces: Table<FaceNumber, Surface>,
    ) -> Self {
        Self::with_geometries(of, surfaces.map(|&s| FaceGeometry::Plain(s)))
    }

    /// Faces with authoritative geometry records, no names, which no sweep counted and no grid made
    pub(crate) fn with_geometries(
        of: Table<Triangle, FaceNumber>,
        geometries: Table<FaceNumber, FaceGeometry>,
    ) -> Self {
        Self {
            numbering: Numbering::new(of, geometries),
            names: Vec::new(),
            sides: None,
            blur: Blur::default(),
            chords: Chords::default(),
        }
    }

    /// The same faces with another number for each triangle, and all else as it was
    pub(crate) fn with_numbers(self, of: Table<Triangle, FaceNumber>) -> Self {
        let numbering = Numbering::new(of, self.numbering.geometries);
        Self { numbering, ..self }
    }

    /// Hands out the numbers of all triangles, and leaves faces without any triangle
    pub(crate) fn take_numbers(&mut self) -> Table<Triangle, FaceNumber> {
        take(&mut self.numbering.of)
    }

    /// The same faces with another authoritative geometry behind each number
    pub(crate) fn with_geometries_table(self, geometries: Table<FaceNumber, FaceGeometry>) -> Self {
        let numbering = Numbering::new(self.numbering.of, geometries);
        Self {
            numbering,
            chords: Chords::default(),
            ..self
        }
    }

    /// The same faces with these names
    pub(crate) fn with_names(self, names: Vec<NameRow>) -> Self {
        Self { names, ..self }
    }

    /// The same faces with these errors from grids
    pub(crate) fn with_blur(self, blur: Blur) -> Self {
        Self { blur, ..self }
    }

    /// The same faces with these promises about their facets
    pub(crate) fn with_chords(self, chords: Chords) -> Self {
        Self { chords, ..self }
    }

    /// The same faces with the walls that a sweep counted, or none where an edit made them
    pub(crate) fn with_sides(self, sides: Option<usize>) -> Self {
        Self { sides, ..self }
    }

    /// Gives out a new number for a face on a plain surface
    pub(crate) fn add(&mut self, surface: Surface) -> FaceNumber {
        self.add_geometry(FaceGeometry::Plain(surface))
    }

    /// Gives out a new number for a face with authoritative geometry
    pub(crate) fn add_geometry(&mut self, geometry: FaceGeometry) -> FaceNumber {
        self.numbering.geometries.push(geometry)
    }

    /// Gives out a new number for a part of a face, which is as exact as the rest of it
    pub(crate) fn add_part_of(&mut self, f: FaceNumber) -> FaceNumber {
        let part = self.add_geometry(self.geometry(f).clone());
        self.blur.copy(f, part);
        self.chords.copy(f, part);
        part
    }

    /// Puts a plain surface behind a number, replacing any previous geometry
    pub(crate) fn set_surface(&mut self, f: FaceNumber, surface: Surface) {
        self.numbering.geometries[f] = FaceGeometry::Plain(surface);
        self.chords.forget(f);
    }

    /// Describes the same face by a fitted patch, keeping the bound on its existing facets
    pub(crate) fn attach_patch(&mut self, f: FaceNumber, patch: &SmoothPatch) {
        self.numbering.geometries[f] = FaceGeometry::Spline(Box::new(patch.clone()));
    }

    /// Reverses the material side of the cut faces without changing their facet errors
    pub(crate) fn flip_from(&mut self, first: usize) {
        for f in self.geometries.ids().skip(first) {
            self.numbering.geometries[f] = self.geometries[f].flipped();
        }
    }

    /// Transforms every face geometry by `m`, deduplicating shared spline allocations
    pub(crate) fn moved_geometries(
        &self,
        m: Affine,
    ) -> Result<Table<FaceNumber, FaceGeometry>, ShapeError> {
        let mut cache: HashMap<*const SurfaceSpline, Arc<SurfaceSpline>> = HashMap::new();
        self.numbering
            .geometries
            .iter()
            .map(|g| g.moved(m, &mut cache))
            .collect()
    }

    /// The same faces without the last numbers from `kept` on, which no triangle has any more
    pub(crate) fn without_numbers_from(self, kept: usize) -> Self {
        let geometries = self.geometries.iter().take(kept).cloned().collect();
        let is_kept = |f: FaceNumber| (f.row() < kept).then_some(f);
        let chords = self.chords.renamed(self.face_count(), is_kept);
        self.with_geometries_table(geometries).with_chords(chords)
    }

    /// Makes a triangle a part of the face `f`, which has to have its number already
    pub(crate) fn give(&mut self, t: Triangle, f: FaceNumber) {
        assert!(f.row() < self.geometries.len(), "{f:?} has no geometry");
        self.numbering.of[t] = f;
    }
}
