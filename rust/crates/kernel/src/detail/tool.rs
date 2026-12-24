//! A solid that reaches a little into a part or out of it, and the Booleans that join the two

use super::error::{DetailError, DetailErrorKind};
use crate::budget::Limit;
use crate::error::ShapeError;
use crate::error::ShapeErrorKind::{Nothing, Tangled};
use crate::faces::{END_FACE, FaceNumber, START_FACE};
use crate::gap::Closest;
use crate::ids::{PointId, Table, Triangle};
use crate::mesh::height_and_normal;
use crate::skin::turned::triangle_middle;
use crate::solid::Solid;
use crate::tolerance::SPECK;
use crate::vector::V3;

/// How far tools reach beyond the surface, on top of what the facets need, in mm
pub(super) const REACH_OUT: f64 = 0.01;

/// The least area that counts as a piece of a face and not as rounding, in mm²
pub(super) const LEAST_AREA: f64 = 1e-6;

/// How much of a face a Boolean may lose to rounding
const ROUNDING: f64 = 1e-6;

/// Areas of one drawing that lie nearer than this may meet, in mm. Facets of either are off by up to
/// 0.01
const NEAR: f64 = 0.02;

/// What a cut has to leave of the low side of a tool
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Floor {
    /// All of it, as the floor
    Whole,
    /// Whatever is left, as where the tool reaches past the end of the part
    Open,
}

/// A solid that adds or removes material at the surface, for several drawings at once
#[derive(Clone, Debug)]
pub(super) struct Tool {
    pub(super) solid: Solid,
    /// The faces on the side of the material
    pub(super) lows: Vec<FaceNumber>,
    /// The faces on the outside
    pub(super) highs: Vec<FaceNumber>,
}

/// A triangle of a part that lies in the way of a tool
#[derive(Clone, Copy, Debug)]
pub(super) struct Facing {
    pub(super) corners: [V3; 3],
    pub(super) face: FaceNumber,
    /// Of length one
    pub(super) normal: V3,
}

/// The largest triangle so far, for the place of a fault
#[derive(Default)]
pub(super) struct Largest {
    size: f64,
    pub(super) middle: Option<V3>,
}

impl Largest {
    pub(super) fn look(&mut self, size: f64, corners: [V3; 3]) {
        if size > self.size {
            self.size = size;
            self.middle = Some(triangle_middle(corners));
        }
    }
}

impl Solid {
    fn is_wanted(&self, wanted: &[FaceNumber]) -> Table<FaceNumber, bool> {
        let mut is_wanted = Table::filled(self.face_count(), false);
        for &f in wanted {
            is_wanted[f] = true;
        }
        is_wanted
    }

    fn triangles_of(&self, wanted: &[FaceNumber]) -> impl Iterator<Item = Triangle> {
        let is_wanted = self.is_wanted(wanted);
        self.triangles()
            .filter(move |&t| is_wanted[self.faces().of[t]])
    }

    /// The area of some faces together
    pub(super) fn area_of_faces(&self, wanted: &[FaceNumber]) -> f64 {
        self.triangles_of(wanted)
            .fold(0.0, |sum, t| sum + self.normal(t).len() / 2.0)
    }

    /// The middle of the largest triangle of some faces, for the place of a fault
    pub(super) fn spot_on(&self, wanted: &[FaceNumber]) -> Option<V3> {
        let mut largest = Largest::default();
        for t in self.triangles_of(wanted) {
            largest.look(self.normal(t).len(), self.triangle(t));
        }
        largest.middle
    }
}

/// The numbers that faces of the second solid have in the result of a Boolean
pub(super) fn faces_behind(faces: &[FaceNumber], first: &Solid) -> Vec<FaceNumber> {
    faces.iter().map(|f| f.behind(first)).collect()
}

impl Tool {
    /// Joins the tools of several drawings. Each starts with its low and its high face
    pub(super) fn of(parts: &[Solid]) -> Result<Self, DetailError> {
        if parts.is_empty() {
            return Err(DetailErrorKind::Shape(Nothing).into());
        }
        let mut lows = Vec::with_capacity(parts.len());
        let mut highs = Vec::with_capacity(parts.len());
        let mut first = 0;
        for p in parts {
            lows.push(START_FACE.later(first));
            highs.push(END_FACE.later(first));
            first += p.face_count();
        }
        let solid = Solid::side_by_side(parts)?;
        // areas of one call may still lie on top of each other, or one inside of another
        if let Some(at) = solid.self_crossing()? {
            return Err(DetailErrorKind::AreasMeet.at(at));
        }
        if !solid.has_outside_out() {
            // an area inside of another one crosses nothing, and is the smaller one
            let start = |p: &Solid| p.points()[<PointId as crate::ids::Id>::new(0)];
            let (mut inner, mut least) = (start(&parts[0]), f64::INFINITY);
            for p in parts {
                let volume = p.volume();
                if volume < least {
                    inner = start(p);
                }
                least = least.min(volume);
            }
            return Err(DetailErrorKind::AreasMeet.at(inner));
        }
        Ok(Self { solid, lows, highs })
    }

    /// Several tools that stay apart, as one
    pub(super) fn side_by_side(tools: Vec<Self>) -> Result<Self, DetailError> {
        let (mut lows, mut highs, mut first) = (Vec::new(), Vec::new(), 0);
        for t in &tools {
            lows.extend(t.lows.iter().map(|f| f.later(first)));
            highs.extend(t.highs.iter().map(|f| f.later(first)));
            first += t.solid.face_count();
        }
        let solids: Vec<Solid> = tools.into_iter().map(|t| t.solid).collect();
        Ok(Self {
            solid: Solid::side_by_side(&solids)?,
            lows,
            highs,
        })
    }

    /// Where some faces of the tool lie in what a Boolean with the part leaves of it. The middle of
    /// the faces if they are not there
    fn spot_in(&self, rest: Result<Solid, ShapeError>, faces: &[FaceNumber]) -> V3 {
        rest.ok()
            .and_then(|r| r.spot_on(faces))
            .or_else(|| self.solid.spot_on(faces))
            .unwrap_or_else(|| self.solid.near())
    }

    /// Where some faces of the tool lie inside of the part
    pub(super) fn spot_inside(&self, faces: &[FaceNumber], part: &Solid) -> V3 {
        self.spot_in(self.solid.intersect(part), faces)
    }

    /// Where some faces of the tool lie outside of the part
    pub(super) fn spot_outside(&self, faces: &[FaceNumber], part: &Solid) -> V3 {
        self.spot_in(self.solid.cut(part), faces)
    }

    /// Why a Boolean with the part failed
    ///
    /// No surface keeps two areas apart that nearly touch, and the Boolean only knows that something
    /// folds. The tool knows which areas it holds, so it can name them and the place
    fn blame(&self, e: ShapeError) -> DetailError {
        if e.kind != Tangled {
            return e.into();
        }
        match self.narrowest_gap() {
            Ok(Some(gap)) if gap.distance < NEAR => {
                DetailErrorKind::AreasMeet.at(gap.first + (gap.second - gap.first) * 0.5)
            }
            Ok(_) => e.into(),
            Err(limit) => limit.into(),
        }
    }

    /// Where two areas of the tool come nearest to each other, of those that are close at all
    fn narrowest_gap(&self) -> Result<Option<Closest>, Limit> {
        let areas = self.solid.bodies()?;
        let mut least: Option<Closest> = None;
        for (i, a) in areas.iter().enumerate() {
            let room = a.bounds().grown(NEAR);
            for b in areas[i + 1..].iter().filter(|b| room.touches(b.bounds())) {
                let gap = a.closest_points(b)?;
                if least.is_none_or(|l| gap.distance < l.distance) {
                    least = Some(gap);
                }
            }
        }
        Ok(least)
    }

    /// Whether a Boolean took more from some faces of the tool than rounding does
    fn lost_some(&self, faces: &[FaceNumber], made: &Solid, part: &Solid) -> bool {
        let whole = self.solid.area_of_faces(faces);
        made.area_of_faces(&faces_behind(faces, part)) < whole * (1.0 - ROUNDING) - LEAST_AREA
    }

    /// Whether some faces of the tool show in the result of a Boolean
    pub(super) fn shows(faces: &[FaceNumber], made: &Solid, part: &Solid) -> bool {
        made.area_of_faces(&faces_behind(faces, part)) > LEAST_AREA
    }

    /// Adds the tool to a part. Its low faces have to end up inside the material, or something
    /// hangs in the air, and its high ones whole, or a step hides them
    pub(super) fn raise(&self, part: &Solid) -> Result<Solid, DetailError> {
        let all = part.union(&self.solid).map_err(|e| self.blame(e))?;
        if Self::shows(&self.lows, &all, part) {
            return Err(DetailErrorKind::OffFace.at(self.spot_outside(&self.lows, part)));
        }
        if self.lost_some(&self.highs, &all, part) {
            return Err(DetailErrorKind::OffFace.at(self.spot_inside(&self.highs, part)));
        }
        Ok(all)
    }

    /// Takes the tool out of a part. Its high faces have to end up in the air
    pub(super) fn engrave(&self, part: &Solid, floor: Floor) -> Result<Solid, DetailError> {
        let left = part.cut(&self.solid).map_err(|e| self.blame(e))?;
        if Self::shows(&self.highs, &left, part) {
            return Err(DetailErrorKind::Blocked.at(self.spot_inside(&self.highs, part)));
        }
        if floor == Floor::Whole && self.lost_some(&self.lows, &left, part) {
            return Err(DetailErrorKind::OffFace.at(self.spot_outside(&self.lows, part)));
        }
        Ok(left)
    }

    /// What a part and the tool have in common. Faces of the part come first
    pub(super) fn shared(&self, part: &Solid) -> Result<Solid, DetailError> {
        part.intersect(&self.solid).map_err(|e| {
            if e.kind == Nothing {
                DetailErrorKind::OffFace.at(self.spot_outside(&self.highs, part))
            } else {
                self.blame(e)
            }
        })
    }

    /// Refuses a tool that meets more of the part than its surface, such as a step above it or a
    /// cavity below it
    ///
    /// `is_surface` tells whether a triangle of the part belongs to the surface. `is_end` gets one
    /// that does not, and allows it where the part ends
    pub(super) fn check_way(
        &self,
        part: &Solid,
        is_surface: impl Fn([V3; 3]) -> bool,
        is_end: impl Fn(Facing) -> bool,
    ) -> Result<(), DetailError> {
        let shared = self.shared(part)?;
        let mut strange = 0.0;
        let mut largest = Largest::default();
        for t in shared.triangles() {
            let face = shared.faces().of[t];
            let corners = shared.triangle(t);
            // faces of the tool come after those of the part
            if face.index() >= part.face_count() || is_surface(corners) {
                continue;
            }
            let normal = shared.normal(t);
            let seen = Facing {
                corners,
                face,
                normal: normal.unit(),
            };
            if is_end(seen) || !self.goes_on(corners) {
                continue;
            }
            strange += normal.len() / 2.0;
            largest.look(normal.len() / 2.0, corners);
        }
        match largest.middle {
            Some(place) if strange > LEAST_AREA => Err(DetailErrorKind::OffFace.at(place)),
            _ => Ok(()),
        }
    }

    /// Whether the tool goes on behind a triangle of the shared solid
    ///
    /// It does behind a step or a cavity in its way. It does not where a face of the part is flush
    /// with its side
    fn goes_on(&self, [a, b, c]: [V3; 3]) -> bool {
        let (_, normal) = height_and_normal(a, b, c);
        let behind = triangle_middle([a, b, c]) + normal * (10.0 * SPECK);
        self.solid.winding_at(behind) > 0.5
    }
}
