//! Taking faces away and closing the part without them

mod across;

use crate::chosen::{ChosenFaces, FacesFrom};
use crate::heal::RemoveError;
use crate::ids::{Side, Table, Triangle};
use crate::inspect_error::{InspectError, InspectErrorKind::Several};
use crate::solid::Solid;
use crate::surface::Surface;
use crate::topology::FaceId;

use super::WHOLE;
use super::rims::Rims;

impl Solid {
    /// Takes faces away and lets the part close without them: holes, pockets, bosses, rounds and
    /// chamfers
    ///
    /// A rim that lies in one flat face, or in the wall of one cylinder or cone, gets closed there.
    /// So a hole, a pocket or a boss goes away when all of its faces are chosen. So does a slot that
    /// is open at its ends, or a notch in an edge or a corner, between flat faces. A round or a
    /// chamfer runs between two faces, and these grow until they meet in a sharp edge again. That
    /// also works for rounds that run around a corner, when all of them are chosen. When neither
    /// works, the faces that go on smoothly from the chosen ones go with them, such as the round at
    /// the mouth of a hole. Flat walls that [`Solid::faces_at`] chose along with a round stay
    ///
    /// Round holes that the faces cross, such as an oil bore through a groove, close with them and
    /// are drilled again
    ///
    /// All other faces keep their numbers. Fails with [`RemoveError::NoEdge`] when the faces around
    /// the opening do not meet nearby, and for the faces of a [`Feature`](crate::Feature) when only
    /// something else would close, such as the slots around a ring
    pub fn without_faces(&self, faces: &ChosenFaces) -> Result<Self, RemoveError> {
        let chosen = faces.triangles_on(self)?;
        let mut gone: Table<Triangle, bool> = Table::filled(self.triangle_count(), false);
        for &t in chosen {
            gone[t] = true;
        }
        if chosen.len() == self.triangle_count() {
            return Err(RemoveError::Everything);
        }
        let whole = self.closed_without(faces, &gone)?;
        // the openings beside a ring close as well as the ring goes away, and only one of these is
        // what a feature asks for
        if let FacesFrom::Feature { hollow } = faces.from()
            && (whole.volume() > self.volume()) != *hollow
        {
            return Err(RemoveError::NoEdge(self.corner(chosen[0].side(0))));
        }
        Ok(whole)
    }

    fn closed_without(
        &self,
        faces: &ChosenFaces,
        gone: &Table<Triangle, bool>,
    ) -> Result<Self, RemoveError> {
        let t = self.topology()?;
        if let Ok(whole) = t.capped(gone) {
            return Ok(whole);
        }
        let rims = Rims::new(&t);
        // strips go alone, though the faces beside them often go on smoothly. The wall of a hole is
        // none
        let is_wall = |f: FaceId| {
            matches!(rims.surface(f), Surface::Cylinder { axis, .. }
                if t.covered_around(&[f], axis) > WHOLE)
        };
        let mut chosen = t.faces().numbered().filter(|(_, f)| gone[f.triangles()[0]]);
        if !chosen.any(|(f, _)| is_wall(f)) {
            if let Ok(sharp) = rims.sharpened(gone) {
                return sharp.into_edges();
            }
            if let Some(strips) = rims.strips_at_places(faces, gone)?
                && let Ok(sharp) = rims.sharpened(&strips)
            {
                return sharp.into_edges();
            }
        }
        let smooth = self.spread_over(gone, |h| self.is_smooth(h));
        if let Ok(whole) = t.capped(&smooth) {
            return Ok(whole);
        }
        let is_flat = |h: Side| {
            let beyond = t.face_of()[self.pair()[h].triangle()];
            matches!(rims.surface(beyond), Surface::Flat { .. })
        };
        let round = self.spread_over(gone, |h| self.is_smooth(h) && !is_flat(h));
        t.capped(&round)
            .or_else(|e| rims.closed_across(gone).ok_or(e))
    }

    /// Marks the triangles that go on from the marked ones over each side that `goes_on` allows
    pub(super) fn spread_over(
        &self,
        from: &Table<Triangle, bool>,
        goes_on: impl Fn(Side) -> bool,
    ) -> Table<Triangle, bool> {
        let mut out = from.clone();
        let mut work: Vec<Triangle> = from
            .numbered()
            .filter(|(_, is_marked)| **is_marked)
            .map(|(t, _)| t)
            .collect();
        while let Some(t) = work.pop() {
            for h in t.sides() {
                let other = self.pair()[h].triangle();
                if !out[other] && goes_on(h) {
                    out[other] = true;
                    work.push(other);
                }
            }
        }
        out
    }
}

impl Rims<'_, '_> {
    /// The marked faces that are not flat, if places on such faces chose them
    ///
    /// A place on a round chooses the flat walls that it runs into as well, and they stay
    fn strips_at_places(
        &self,
        faces: &ChosenFaces,
        gone: &Table<Triangle, bool>,
    ) -> Result<Option<Table<Triangle, bool>>, InspectError> {
        let FacesFrom::Places(places) = faces.from() else {
            return Ok(None);
        };
        let is_flat = |f: FaceId| matches!(self.surface(f), Surface::Flat { .. });
        for place in places {
            if self.meant_at(place, gone)?.into_iter().any(is_flat) {
                return Ok(None);
            }
        }
        let strips: Table<Triangle, bool> = gone
            .numbered()
            .map(|(t, &is_gone)| is_gone && !is_flat(self.t.face_of()[t]))
            .collect();
        Ok(strips.iter().any(|&x| x).then_some(strips))
    }

    /// The faces that a place points at, without those that only go on smoothly from them
    ///
    /// Pieces that go on in the same plane or cylinder count as one face. Fails with `Several` for a
    /// place on the edge between two
    pub(super) fn meant_at(
        &self,
        place: &[Triangle],
        chosen: &Table<Triangle, bool>,
    ) -> Result<Vec<FaceId>, InspectError> {
        let face_of = self.t.face_of();
        let mut found = vec![face_of[place[0]]];
        let mut next = 0;
        while let Some(&f) = found.get(next) {
            next += 1;
            for r in self.of(f) {
                let other = r.other;
                let is_chosen = chosen[self.face(other).triangles()[0]];
                if is_chosen
                    && !found.contains(&other)
                    && (self.surface(f).is_flush_with(self.surface(other))
                        || self.is_one_round(f, other))
                {
                    found.push(other);
                }
            }
        }
        match place.iter().find(|&&t| !found.contains(&face_of[t])) {
            Some(&t) => Err(Several.at(self.t.solid().corner(t.side(0)))),
            None => Ok(found),
        }
    }

    /// Whether two faces are pieces of one round
    fn is_one_round(&self, a: FaceId, b: FaceId) -> bool {
        let (one, two) = (self.surface(a), self.surface(b));
        one.is_band_with(two) && (self.lies_on(a, two) || self.lies_on(b, one))
    }

    fn lies_on(&self, f: FaceId, wall: Surface) -> bool {
        let s = self.t.solid();
        let slack = 10.0 * s.rounding();
        let mut places = self.face(f).triangles().iter().map(|&t| s.triangle(t));
        places.all(|t| t.into_iter().all(|p| wall.passes(p, slack)))
    }
}
