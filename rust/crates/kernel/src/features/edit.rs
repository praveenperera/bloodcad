//! Edits of a finished part: faces that move, and features that get another size, place or edge

mod drag;
mod error;
mod finish;

use crate::chosen::{ChosenFaces, FacesFrom, sorted_once};
use crate::error::ShapeErrorKind::WrongSolid;
use crate::ids::Table;
use crate::inspect_error::InspectError;
use crate::solid::Solid;
use crate::surface::Surface;
use crate::tolerance::{REACH, SPECK, Tolerance};
use crate::topology::{FaceId, Topology};
use crate::trig::tan;
use crate::vector::{ORIGIN, V3};

use super::Feature;
use super::again::FoundHole;
use super::kinds::{FeatureKind, HoleEnd};
use super::rims::Rims;
use drag::{FaceMove, Motion};

pub use error::EditError;
pub use finish::EdgeFinish;

/// Whether the cone of a countersink keeps its size, like a chamfer, or belongs to its hole
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Heads {
    Follow,
    Stay,
}

impl Solid {
    /// Moves faces outward by `distance` mm, or into the material for a negative one, and keeps the
    /// rest where it is
    ///
    /// Flat faces move along their normal, and the wall of a hole, a boss or a pin gets another
    /// radius. The faces beside them grow or shrink. Rounds and chamfers keep their size and follow
    /// the faces that they run between, and so does the countersink of a screw hole. So a plate gets
    /// thicker, a boss longer, or a pocket wider, however many holes and rounds are in it
    ///
    /// All other faces stay, where [`Solid::stretched_at`] takes along what lies in front of the
    /// cut. Of a choice by places only the faces right there move, and a place on the edge between
    /// two fails. So does a corner whose faces go different ways, with [`EditError::Parted`], a face
    /// that would vanish or whose mean width (`2 * area / border`) would fall to 0.01 mm or less,
    /// with [`EditError::TooLarge`], and one that would run into another one, with
    /// [`EditError::RunsInto`]
    pub fn push_faces(&self, faces: &ChosenFaces, distance: f64) -> Result<Self, EditError> {
        if distance == 0.0 || distance.is_nan() || distance.abs() > REACH {
            return Err(EditError::BadSize);
        }
        let t = self.topology()?;
        let rims = Rims::new(&t);
        let chosen = rims.meant(faces)?;
        let mut motions = rims.at_rest(Heads::Follow);
        for f in chosen {
            motions[f] = Motion::Goes(match rims.surface(f) {
                Surface::Flat { outward, .. } => FaceMove::by(outward.vector() * distance),
                Surface::Cylinder { hollow, .. } => {
                    FaceMove::wider(if hollow { -distance } else { distance })
                }
                _ => return Err(EditError::NotFlat(rims.place_on(f))),
            });
        }
        rims.dragged(&motions)
    }

    /// Moves a hole, slot, pocket, boss, post or the like to another place, with the rounds and
    /// chamfers beside it
    ///
    /// `by` is the way from the old place to the new one. What it leaves closes, and what it meets
    /// opens. Along its own axis a boss gets longer, and a blind hole deeper. A rounded edge has no
    /// place of its own and fails with [`EditError::OtherKind`]. Only a round hole can also move
    /// along a round wall, and other features need flat faces around them. Fails when it would run
    /// into something else or over an edge
    pub fn move_feature(&self, feature: &Feature, by: V3) -> Result<Self, EditError> {
        if !by.is_in_reach() || by == ORIGIN {
            return Err(EditError::BadSize);
        }
        if matches!(
            feature.kind(),
            FeatureKind::Round { .. } | FeatureKind::Chamfer { .. }
        ) {
            return Err(EditError::OtherKind);
        }
        let t = self.topology()?;
        let own = t.faces_of_feature(feature)?;
        let rims = Rims::new(&t);
        let mut motions = rims.at_rest(Heads::Stay);
        let going = Motion::Goes(FaceMove::by(by));
        for &f in own.iter().chain(&t.end_ball(feature)) {
            motions[f] = going;
        }
        // slivers between a ball and the wall that it runs into go with both
        for f in t.faces().ids() {
            if motions[f] != going || !matches!(rims.surface(f), Surface::Sphere { .. }) {
                continue;
            }
            for f in rims.ledges_beside(f) {
                if motions[f] != going {
                    motions[f] = Motion::Follows;
                }
            }
        }
        // along its own axis the drill would only go the same way again
        let is_sideways = |hole: &FoundHole| hole.lies_across(by);
        rims.dragged(&motions).or_else(|e| {
            let hole = FoundHole::of(feature).filter(is_sideways).ok_or(e)?;
            t.drilled_instead(e, feature, &hole, &hole.moved_by(by))
        })
    }

    /// Gives a round hole or boss another diameter in mm. Its place, depth, floor and head stay, and
    /// so do the rounds at its ends
    ///
    /// Fails with [`EditError::OtherKind`] for any other feature, and when the new size runs into
    /// something else
    pub fn resize_feature(&self, feature: &Feature, diameter: f64) -> Result<Self, EditError> {
        if !(diameter > SPECK && diameter <= REACH) {
            return Err(EditError::BadSize);
        }
        let (FeatureKind::Hole { radius, .. } | FeatureKind::Boss { radius, .. }, Some(axis)) =
            (feature.kind(), feature.axis())
        else {
            return Err(EditError::OtherKind);
        };
        let head = match feature.kind() {
            FeatureKind::Hole {
                mouth: HoleEnd::Counterbore { radius, .. } | HoleEnd::Countersink { radius, .. },
                ..
            } => radius,
            _ => f64::INFINITY,
        };
        let t = self.topology()?;
        let own = t.faces_of_feature(feature)?;
        let rims = Rims::new(&t);
        let mut motions = rims.at_rest(Heads::Stay);
        let wider = diameter / 2.0 - radius;
        // a hole that gets as wide as its head would lose it
        if wider > 0.0 && diameter / 2.0 + Tolerance::STANDARD.chord >= head {
            return Err(EditError::TooLarge(feature.at()));
        }
        let mut has_wall = false;
        for &f in own {
            match rims.surface(f) {
                Surface::Cylinder { radius: own, .. } if (own - radius).abs() <= slack(radius) => {
                    motions[f] = Motion::Goes(FaceMove::wider(wider));
                    has_wall = true;
                }
                // the tip of a drill moves along, so the wall stays as deep
                Surface::Cone { degrees, .. } if t.is_tip(f, feature) => {
                    let along = wider / tan(degrees * std::f64::consts::PI / 180.0);
                    motions[f] = Motion::Goes(FaceMove::by(axis.vector() * along));
                }
                _ => {}
            }
        }
        if !has_wall || wider == 0.0 {
            return Err(EditError::Unchanged);
        }
        if let Some(f) = t.end_ball(feature) {
            motions[f] = Motion::Goes(FaceMove::wider(wider));
        }
        // a rim on a round wall gets other corners, so such a hole is closed and drilled anew
        rims.dragged(&motions).or_else(|e| {
            let hole = FoundHole::of(feature).ok_or(e)?;
            t.drilled_instead(e, feature, &hole, &hole.with_radius(diameter / 2.0))
        })
    }
}

/// How far the radius of a piece of a round wall may be from that of the whole feature, in mm
fn slack(radius: f64) -> f64 {
    1e-3 + 1e-3 * radius
}

impl Topology<'_> {
    /// The faces of a feature of the same solid
    fn faces_of_feature<'f>(&self, feature: &'f Feature) -> Result<&'f [FaceId], EditError> {
        if feature.grouping() == self.grouping() {
            Ok(feature.face_ids())
        } else {
            Err(EditError::Shape(WrongSolid.into()))
        }
    }

    /// How far down a hole the middle of one of its cones lies, as a part of the depth. More than 1
    /// for the tip that a drill left
    fn cone_down(&self, f: FaceId, hole: &Feature) -> Option<f64> {
        let (FeatureKind::Hole { depth, .. }, Some(axis)) = (hole.kind(), hole.axis()) else {
            return None;
        };
        let face = &self.faces()[f];
        let down = || (face.center() - hole.at()).dot(axis.vector()) / depth;
        matches!(face.surface(), Surface::Cone { .. }).then(down)
    }

    /// Whether a face is the tip that a drill left
    fn is_tip(&self, f: FaceId, hole: &Feature) -> bool {
        let FeatureKind::Hole {
            floor: HoleEnd::Pointed { .. },
            ..
        } = hole.kind()
        else {
            return false;
        };
        self.cone_down(f, hole).is_some_and(|down| down > 1.0)
    }

    /// The round floor of a hole or the dome of a boss, which has the radius of the wall. Slivers
    /// can lie between the two
    fn end_ball(&self, feature: &Feature) -> Option<FaceId> {
        let (wide, long) = match feature.kind() {
            FeatureKind::Hole { radius, depth, .. } => (radius, depth),
            FeatureKind::Boss { radius, height } => (radius, height),
            _ => return None,
        };
        let end = feature.at() + feature.axis()?.vector() * long;
        let is_end = |s: Surface| {
            matches!(s, Surface::Sphere { center, radius, .. }
                if (radius - wide).abs() <= slack(wide) && (center - end).len() <= slack(wide))
        };
        let found = self.faces().numbered().find(|(_, f)| is_end(f.surface()));
        found.map(|(f, _)| f)
    }

    /// Drills a hole again whose faces could not move for the reason `e`
    ///
    /// What the new hole runs into is the better reason, and `e` where the old one does not close
    fn drilled_instead(
        &self,
        e: EditError,
        feature: &Feature,
        old: &FoundHole,
        again: &FoundHole,
    ) -> Result<Solid, EditError> {
        self.drilled_again(feature, old, again)
            .map_err(|other| match other {
                EditError::MeetsOther(_) | EditError::TooLarge(_) => other,
                _ => e,
            })
    }
}

impl Rims<'_, '_> {
    /// Some corner of a face
    fn place_on(&self, f: FaceId) -> V3 {
        let first = self.face(f).triangles()[0];
        self.t.solid().corner(first.side(0))
    }

    /// The slivers between the facets of a round face and another face beside it
    fn ledges_beside(&self, f: FaceId) -> Vec<FaceId> {
        let wide = 0.02 + 1.6 * self.sag_of(&[f]);
        let beside = self.of(f).iter().map(|r| r.other);
        beside.filter(|&other| self.is_ledge(other, wide)).collect()
    }

    /// The motions of all faces before one moves: rounds and chamfers follow, and the rest stays
    fn at_rest(&self, heads: Heads) -> Table<FaceId, Motion> {
        let t = self.t;
        let mut out = Table::filled(t.faces().len(), Motion::STAYS);
        for x in t.features().iter() {
            let is_head = heads == Heads::Follow
                && matches!(
                    x.kind(),
                    FeatureKind::Hole {
                        mouth: HoleEnd::Countersink { .. },
                        ..
                    }
                );
            let is_strip = matches!(
                x.kind(),
                FeatureKind::Round { .. } | FeatureKind::Chamfer { .. }
            );
            for &f in x.face_ids() {
                if is_strip || is_head && t.cone_down(f, x).is_some_and(|down| down < 1.0) {
                    out[f] = Motion::Follows;
                }
            }
        }
        // a round that nobody could prove runs smoothly between two faces
        for f in t.faces().ids() {
            if out[f] == Motion::Follows || !self.surface(f).is_free() {
                continue;
            }
            let beside = sorted_once(self.of(f).iter().map(|r| r.other).collect());
            if beside.len() == 2 && self.of(f).iter().all(|r| r.smooth) {
                out[f] = Motion::Follows;
            }
        }
        // slivers between two round faces with other facets belong to them
        for f in t.faces().ids() {
            if out[f] == Motion::Follows {
                for ledge in self.ledges_beside(f) {
                    out[ledge] = Motion::Follows;
                }
            }
        }
        out
    }

    /// The faces that a choice points at, in rising order, without those that only go on smoothly
    /// from them
    ///
    /// Pieces that go on in the same plane or cylinder count as one face. Fails with `Several` for a
    /// place on the edge between two
    fn meant(&self, faces: &ChosenFaces) -> Result<Vec<FaceId>, InspectError> {
        let chosen = faces.triangles_on(self.t.solid())?;
        let FacesFrom::Places(places) = faces.from() else {
            let face_of = self.t.face_of();
            return Ok(sorted_once(chosen.iter().map(|&t| face_of[t]).collect()));
        };
        let mut marked = Table::filled(self.t.solid().triangle_count(), false);
        for &t in chosen {
            marked[t] = true;
        }
        let mut out = Vec::new();
        for place in places {
            out.extend(self.meant_at(place, &marked)?);
        }
        Ok(sorted_once(out))
    }
}
