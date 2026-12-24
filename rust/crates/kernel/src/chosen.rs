//! Edges and faces that were picked on one solid, for the operations that work on them

use crate::error::{
    ShapeError,
    ShapeErrorKind::{Nothing, WrongSolid},
};
use crate::ids::{Id, Side, Triangle};
use crate::solid::Solid;

/// A solid as a selection remembers it: a digest of its points and triangles
///
/// Equal solids have the same mark, because a selection means the same thing on both
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Mark(u64);

impl Mark {
    /// Where a digest starts
    pub(crate) const START: Self = Self(0xcbf2_9ce4_8422_2325);

    /// The digest with one more word, by FNV-1a over whole words
    ///
    /// Selections go astray by mistake, not on purpose, so 64 bits are enough
    #[must_use]
    pub(crate) fn stirred(self, word: u64) -> Self {
        let x = (self.0 ^ word).wrapping_mul(0x0100_0000_01b3);
        Self(x ^ (x >> 29))
    }

    /// The digest with the number of a row
    #[must_use]
    pub(crate) fn with(self, id: impl Id) -> Self {
        self.stirred(id.row() as u64)
    }
}

/// Edges picked on one solid. Never empty
///
/// A long or curved edge of a model is many mesh edges, and the selection holds all of them. It
/// works on the solid it came from and on an exact copy, and every other solid refuses it
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChosenEdges {
    of: Mark,
    sides: Vec<Side>,
}

/// Faces picked on one solid. Never empty
///
/// A flat or curved face of a model is many triangles, and the selection holds all of them. It
/// works on the solid it came from and on an exact copy, and every other solid refuses it
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChosenFaces {
    of: Mark,
    triangles: Vec<Triangle>,
    from: FacesFrom,
}

/// How faces were chosen. A choice by places also has the faces that go on smoothly from the ones
/// there, and an operation that moves faces has to know which of them were meant
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FacesFrom {
    /// Each face by itself
    Faces,
    /// The faces of one feature. They surround a `hollow` one, such as a hole or a rounded corner
    /// that was cut away, or hold material
    Feature { hollow: bool },
    /// For each place the triangles right at it
    #[expect(
        dead_code,
        reason = "rounds and shells need it, which are not here yet"
    )]
    Places(Vec<Vec<Triangle>>),
}

impl ChosenEdges {
    /// Edges by the leading side of each, on the solid with this mark
    ///
    /// The leading one and no other, so that equal choices are equal however they were found
    pub(crate) fn new(of: Mark, sides: Vec<Side>) -> Result<Self, ShapeError> {
        let sides = sorted_once(sides);
        if sides.is_empty() {
            Err(Nothing.into())
        } else {
            Ok(Self { of, sides })
        }
    }

    /// The leading triangle side of every chosen edge, in rising order
    pub fn sides_on(&self, s: &Solid) -> Result<&[Side], ShapeError> {
        if self.of == s.mark() {
            Ok(&self.sides)
        } else {
            Err(WrongSolid.into())
        }
    }
}

impl ChosenFaces {
    /// Faces by their triangles, on the solid with this mark
    pub(crate) fn new(
        of: Mark,
        triangles: Vec<Triangle>,
        from: FacesFrom,
    ) -> Result<Self, ShapeError> {
        let triangles = sorted_once(triangles);
        if triangles.is_empty() {
            Err(Nothing.into())
        } else {
            Ok(Self {
                of,
                triangles,
                from,
            })
        }
    }

    /// The chosen triangles, in rising order
    pub fn triangles_on(&self, s: &Solid) -> Result<&[Triangle], ShapeError> {
        if self.of == s.mark() {
            Ok(&self.triangles)
        } else {
            Err(WrongSolid.into())
        }
    }

    #[expect(
        dead_code,
        reason = "rounds and shells need it, which are not here yet"
    )]
    pub(crate) fn from(&self) -> &FacesFrom {
        &self.from
    }
}

impl Solid {
    pub(crate) fn mark(&self) -> Mark {
        let points = self.points().iter().flat_map(|p| p.key());
        let start = points.fold(Mark::START, Mark::stirred);
        self.corners().iter().fold(start, |d, &c| d.with(c))
    }

    /// Picks edges by triangle side. Either side of an edge will do
    ///
    /// Fails with `WrongSolid` when the solid has no such side
    pub fn choose_edges(&self, sides: &[Side]) -> Result<ChosenEdges, ShapeError> {
        if sides.iter().any(|h| h.row() >= self.corners().len()) {
            return Err(WrongSolid.into());
        }
        ChosenEdges::new(self.mark(), sides.iter().map(|&h| self.leader(h)).collect())
    }

    /// Picks faces by triangle number
    ///
    /// Fails with `WrongSolid` when the solid has no such triangle
    pub fn choose_faces(&self, triangles: &[Triangle]) -> Result<ChosenFaces, ShapeError> {
        if triangles.iter().any(|t| t.row() >= self.triangle_count()) {
            return Err(WrongSolid.into());
        }
        ChosenFaces::new(self.mark(), triangles.to_vec(), FacesFrom::Faces)
    }
}

/// The values in rising order, each once
pub(crate) fn sorted_once<T: Ord>(mut all: Vec<T>) -> Vec<T> {
    all.sort_unstable();
    all.dedup();
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::affine::Affine;
    use crate::test_support::stood;
    use crate::vector::{ORIGIN, v3};

    #[test]
    fn a_selection_works_on_its_own_solid_and_an_exact_copy_and_nowhere_else() {
        let a = stood(2.0, 3.0, 4.0, ORIGIN);
        let sides = Triangle::new(0).sides();
        let twice = [sides[0], a.pair()[sides[0]], Side::new(5)];
        let edges = a.choose_edges(&twice).unwrap();
        assert_eq!(edges.sides_on(&a).unwrap().len(), 2);
        assert_eq!(edges.sides_on(&a.clone()).unwrap().len(), 2);
        let [three, seven] = [3, 7].map(Triangle::new);
        let faces = a.choose_faces(&[seven, three, seven]).unwrap();
        assert_eq!(faces.triangles_on(&a).unwrap(), [three, seven]);
        let other = stood(2.0, 3.0, 4.000001, ORIGIN);
        assert_eq!(edges.sides_on(&other), Err(WrongSolid.into()));
        let away = a.moved(Affine::shift(v3(1.0, 0.0, 0.0))).unwrap();
        assert_eq!(faces.triangles_on(&away), Err(WrongSolid.into()));
        assert_eq!(a.choose_edges(&[]), Err(Nothing.into()));
        assert_eq!(a.choose_faces(&[]), Err(Nothing.into()));
        // a box has 12 triangles with 36 sides
        let beyond = a.choose_faces(&[Triangle::new(12)]);
        assert_eq!(beyond, Err(WrongSolid.into()));
        assert_eq!(a.choose_edges(&[Side::new(36)]), Err(WrongSolid.into()));
    }
}
