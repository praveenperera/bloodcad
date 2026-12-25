//! Faces that go away where round holes run into them, such as a groove in a bore that others cross

use crate::faces::FaceNumber;
use crate::ids::{Table, Triangle};
use crate::plane::Axis;
use crate::solid::Solid;
use crate::surface::Surface;
use crate::topology::FaceId;

use super::super::again::{FoundHole, HoleEnds, ONE_LINE};
use super::super::edit::EditError;
use super::super::kinds::FeatureKind;
use super::super::rims::Rims;

/// A hole that closes along with the faces, and is drilled again afterwards
struct Crossed {
    hole: FoundHole,
    ends: HoleEnds<FaceId>,
}

impl Rims<'_, '_> {
    /// Closes faces that round holes run into, or tells that there are none
    ///
    /// The holes close with them, and get drilled again afterwards. One that ended there now ends in
    /// a face beside what closed, or in the far end of the hole that goes on behind it. `None` where
    /// this does not work
    pub(super) fn closed_across(&self, chosen: &Table<Triangle, bool>) -> Option<Solid> {
        let t = self.t;
        let mut beside = Table::filled(t.faces().len(), false);
        let mut lines: Vec<Axis> = Vec::new();
        for (f, face) in t.faces().numbered() {
            if !chosen[face.triangles()[0]] {
                continue;
            }
            for r in self.of(f) {
                beside[r.other] = true;
            }
            if let Surface::Cylinder { axis, .. } = face.surface() {
                lines.push(axis);
            }
        }
        let mut gone = chosen.clone();
        let mut holes: Vec<Crossed> = Vec::new();
        for x in &t.features() {
            let Some(direction) = x.axis() else {
                continue;
            };
            let through = x.at();
            let axis = Axis { through, direction };
            // the bore that a groove runs around in stays
            let is_own = lines.iter().any(|l| l.is_near(axis, ONE_LINE));
            let is_crossed = matches!(x.kind(), FeatureKind::Hole { .. })
                && !x.triangles().iter().any(|&t| chosen[t])
                && x.face_ids().iter().any(|&f| beside[f]);
            if is_own || !is_crossed {
                continue;
            }
            for &t in x.triangles() {
                gone[t] = true;
            }
            let hole = FoundHole::of(x)?;
            let ends = t.hole_ends(x, &hole);
            holes.push(Crossed { hole, ends });
        }
        if holes.is_empty() {
            return None;
        }
        let closed = t.capped(&gone).ok()?;
        self.drilled_through(closed, &holes, &beside, &gone).ok()
    }

    fn drilled_through(
        &self,
        mut solid: Solid,
        holes: &[Crossed],
        beside: &Table<FaceId, bool>,
        gone: &Table<Triangle, bool>,
    ) -> Result<Solid, EditError> {
        let leaves: Table<FaceId, bool> = self.t.faces().map(|f| gone[f.triangles()[0]]);
        for x in holes {
            // the holes on both sides of what closed become one
            let mut beyond = beside.clone();
            for other in holes.iter().filter(|o| o.hole.is_in_line_with(&x.hole)) {
                for f in other.ends.mouth.marked().chain(other.ends.end.marked()) {
                    beyond[f] = true;
                }
            }
            let left = |side| self.numbers_left(side, &beyond, &leaves);
            let ends = HoleEnds {
                mouth: left(&x.ends.mouth),
                end: left(&x.ends.end),
            };
            solid = solid.drilled_like(&x.hole, &ends)?;
        }
        Ok(solid)
    }

    /// The numbers of the faces that a hole starts or ends in, with those of `beyond` when some of
    /// them go away
    fn numbers_left(
        &self,
        side: &Table<FaceId, bool>,
        beyond: &Table<FaceId, bool>,
        leaves: &Table<FaceId, bool>,
    ) -> Table<FaceNumber, bool> {
        let closes = side.marked().any(|f| leaves[f]);
        let left = side
            .ids()
            .map(|f| !leaves[f] && (side[f] || closes && beyond[f]))
            .collect();
        self.t.numbers_of(&left)
    }
}
