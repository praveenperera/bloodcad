//! Walls, plates and offsets that are built from the old faces
//!
//! A layer of even thickness grows over the faces: a slab over each patch of smooth faces, a round
//! at every sharp edge and a piece of a ball at every corner. Together with the solid, or without
//! it, they are a shell, a plate or a larger or smaller part. Every result is measured against the
//! old surface before anyone gets it

mod build;
mod convex;
mod draft;
mod error;
mod even;
mod fit;
mod layer;
mod levels;
mod plan;
mod proof;
mod slab;
mod strip;
mod tip;
mod wedge;

#[cfg(test)]
mod tests;

use crate::chosen::ChosenFaces;
use crate::faces::Faces;
use crate::ids::{Table, Triangle};
use crate::level::Level;
use crate::offset::layer::{Layer, LayerSide, LayerSpec};
use crate::solid::Solid;
use crate::tolerance::{REACH, Tolerance, is_off};

pub(crate) use build::LayerUse;
pub use error::{GridWall, NoExactWall, OffsetError, WallTrouble};
pub(crate) use layer::LayerEffort;

/// A layer over some faces, before it is built
#[derive(Clone, Copy)]
pub(crate) struct LayerPlace<'a> {
    pub(crate) solid: &'a Solid,
    /// The triangles that it covers
    pub(crate) kept: &'a Table<Triangle, bool>,
    /// Its thickness, above zero for one on the outside
    pub(crate) distance: f64,
    pub(crate) tolerance: Tolerance,
}

impl LayerPlace<'_> {
    pub(crate) fn made_into(
        self,
        what: LayerUse,
        effort: LayerEffort,
    ) -> Result<Solid, OffsetError> {
        let (side, depth) = LayerSide::of(self.distance);
        let spec = LayerSpec::new(side, depth, self.tolerance)?;
        let skin = if what.is_alone() { 0.0 } else { spec.skin };
        let spec = LayerSpec {
            effort,
            skin,
            ..spec
        };
        Layer::new(self.solid, self.kept, spec)?.made_into(what)
    }
}

impl Solid {
    /// Hollows the solid out and leaves a wall of even thickness inside its surface
    ///
    /// The `open` faces get no wall, so the hollow opens there. Fails with
    /// [`TooLarge`](OffsetError::TooLarge) when the wall leaves no hollow, and with
    /// [`NoExactWall`](OffsetError::NoExactWall) where it cannot be built from the old faces. That
    /// error names what to use instead, with its size
    pub fn shell(
        &self,
        open: &ChosenFaces,
        thickness: f64,
        tolerance: Tolerance,
    ) -> Result<Self, OffsetError> {
        self.layer(&self.all_but(open)?, -thickness, tolerance, LayerUse::Wall)
    }

    /// Hollows the solid out and leaves the space inside closed
    ///
    /// Fails like [`Solid::shell`]. A printer needs a way for the powder or resin to get out, or
    /// walls that carry the top of the hollow
    pub fn hollow(&self, thickness: f64, tolerance: Tolerance) -> Result<Self, OffsetError> {
        self.layer(&self.all_kept(), -thickness, tolerance, LayerUse::Wall)
    }

    /// Puts a wall of even thickness around the outside of the solid and takes the solid itself
    /// away
    ///
    /// The `open` faces get no wall. The wall ends in line with them. Fails with
    /// [`NoExactWall`](OffsetError::NoExactWall) where it cannot keep its thickness
    pub fn shell_around(
        &self,
        open: &ChosenFaces,
        thickness: f64,
        tolerance: Tolerance,
    ) -> Result<Self, OffsetError> {
        self.layer(&self.all_but(open)?, thickness, tolerance, LayerUse::Around)
    }

    /// Moves the whole surface outward, or inward for a negative distance
    ///
    /// Growing rounds outer edges and shrinking rounds inner ones, so every point of the new
    /// surface has the same distance to the old one. Fails with
    /// [`TooLarge`](OffsetError::TooLarge) when nothing would be left, and with
    /// [`NoExactWall`](OffsetError::NoExactWall) where it cannot be built from the old faces. A
    /// distance of 0 changes nothing
    pub fn offset(&self, distance: f64, tolerance: Tolerance) -> Result<Self, OffsetError> {
        if is_off(distance) {
            return Ok(self.clone());
        }
        let what = if distance > 0.0 {
            LayerUse::Grown
        } else {
            LayerUse::Shrunk
        };
        self.layer(&self.all_kept(), distance, tolerance, what)
    }

    /// Makes a plate of the given thickness out of faces, on their outside or for a negative
    /// thickness inside
    ///
    /// Sharp edges between the faces are rounded on the far side. Fails with
    /// [`TooLarge`](OffsetError::TooLarge) when a plate inside would come out of the solid on the
    /// other side or into a hollow, or when one cannot keep its thickness
    pub fn thicken(
        &self,
        faces: &ChosenFaces,
        thickness: f64,
        tolerance: Tolerance,
    ) -> Result<Self, OffsetError> {
        self.plate(faces, thickness, tolerance, LayerUse::Plate)
    }

    /// The part of the solid that lies up to `depth` below some faces, to cut another solid with
    ///
    /// Unlike a plate from [`Solid::thicken`], it may come out of the solid on the other side, so
    /// the result has to be measured
    pub(crate) fn layer_below(
        &self,
        faces: &ChosenFaces,
        depth: f64,
        tolerance: Tolerance,
    ) -> Result<Self, OffsetError> {
        self.plate(faces, -depth, tolerance, LayerUse::Tool)
    }

    fn plate(
        &self,
        faces: &ChosenFaces,
        thickness: f64,
        tolerance: Tolerance,
        what: LayerUse,
    ) -> Result<Self, OffsetError> {
        let kept = self.marked(faces)?;
        let made = self.layer(&kept, thickness, tolerance, what)?;
        // it is a part of its own, which has none of the faces
        let faces = Faces {
            names: self.faces().names_gone(),
            ..made.faces().clone()
        };
        Ok(made.with_faces(faces))
    }

    /// Moves faces along their normals by `distance`, outward for a positive one. All others move
    /// by `others`
    ///
    /// The faces around them grow or shrink to meet them, and edges stay sharp. Faces that go on
    /// without an edge from a chosen one move with it. Use it for more room in a hole, or for a taller
    /// boss
    pub fn move_faces(
        &self,
        faces: &ChosenFaces,
        distance: f64,
        others: f64,
    ) -> Result<Self, OffsetError> {
        let is_usable = distance.abs() <= REACH && others.abs() <= REACH;
        if !is_usable || distance == 0.0 && others == 0.0 {
            return Err(OffsetError::BadSize);
        }
        let mut moves = Table::filled(self.triangle_count(), false);
        let mut work = faces.triangles_on(self)?.to_vec();
        while let Some(t) = work.pop() {
            if moves[t] {
                continue;
            }
            moves[t] = true;
            let smooth = t.sides().into_iter().filter(|&h| self.bends_on(h));
            work.extend(smooth.map(|h| self.pair()[h].triangle()));
        }
        let moved = |(t, &is_chosen): (Triangle, &bool)| {
            let old = Level::of(self, t);
            Level {
                height: old.height + if is_chosen { distance } else { others },
                ..old
            }
        };
        self.on_levels(&moves.numbered().map(moved).collect())
    }

    fn layer(
        &self,
        kept: &Table<Triangle, bool>,
        distance: f64,
        tolerance: Tolerance,
        what: LayerUse,
    ) -> Result<Self, OffsetError> {
        let place = LayerPlace {
            solid: self,
            kept,
            distance,
            tolerance,
        };
        place.made_into(what, LayerEffort::Any)
    }

    pub(crate) fn all_kept(&self) -> Table<Triangle, bool> {
        Table::filled(self.triangle_count(), true)
    }

    fn marked(&self, faces: &ChosenFaces) -> Result<Table<Triangle, bool>, OffsetError> {
        let mut out = Table::filled(self.triangle_count(), false);
        for &t in faces.triangles_on(self)? {
            out[t] = true;
        }
        Ok(out)
    }

    /// Which triangles are not chosen
    pub(crate) fn all_but(&self, open: &ChosenFaces) -> Result<Table<Triangle, bool>, OffsetError> {
        Ok(self.marked(open)?.map(|is_open| !is_open))
    }
}
