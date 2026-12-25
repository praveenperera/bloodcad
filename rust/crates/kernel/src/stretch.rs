//! Parts that get longer or shorter where they run straight

mod error;
mod prism;
mod slab;
#[cfg(test)]
mod tests;

use crate::chosen::{ChosenFaces, FacesFrom};
use crate::error::ShapeErrorKind::Tangled;
use crate::faces::FaceNumber;
use crate::faces::names::{NamePlace, numbers_in_use};
use crate::ids::{Id, Triangle};
use crate::plane::{Direction, Plane};
use crate::solid::Solid;
use crate::surface::Surface;
use crate::tolerance::{LEVEL, REACH, SPECK};
use crate::topology::FACE_FLAT;
use crate::vector::{ORIGIN, V3};

use error::StretchErrorKind::{BadSize, Missed, NotFlat, NotStraight, TooLarge};
pub use error::{StretchError, StretchErrorKind};
use slab::Push;

/// The sine of the largest angle between a wall and a direction that it still runs along
const LEAN: f64 = 1e-4;

impl Solid {
    /// Moves everything on the front of a plane by `distance` along its normal, and fills the gap
    ///
    /// The solid has to run straight along the normal where the plane cuts it. A negative distance
    /// takes a slab of that thickness out behind the plane, which has to be straight all the way.
    /// Fails with `Missed` when the plane lies in the open air between two bodies, for both.
    /// All faces keep their numbers and names, and the walls along the gap get longer
    pub fn stretched(&self, at: Plane, distance: f64) -> Result<Self, StretchError> {
        if !(distance.abs() > SPECK && distance.abs() <= REACH) {
            return Err(BadSize.into());
        }
        let push = Push::new(at, distance);
        let heights = push.heights(self);
        let reaches = |fits: &dyn Fn(f64) -> bool| heights.iter().any(|&h| fits(h));
        if !(reaches(&|h| h > SPECK) && reaches(&|h| h < push.low() - SPECK)) {
            return Err(Missed.into());
        }
        // walls that lean would leave a step or a kink
        if let Some(p) = self.bend_between(at, push.low()) {
            return Err(NotStraight.at(p));
        }
        // without a wall through it, a slab of air would go away and nothing get shorter
        let middle = 0.5 * push.low();
        let is_held = self.triangles().any(|t| {
            let [a, b, c] = t.sides().map(|h| heights[self.corners()[h]]);
            a.min(b).min(c) < middle && a.max(b).max(c) >= middle
        });
        if !is_held {
            return Err(Missed.into());
        }
        let joined = if distance < 0.0 {
            let whole = push.without_overlaps(self)?;
            let lost = push.faces_cut(self, &whole);
            let parted = push.parted(&push.parted(&whole, push.low())?, 0.0)?;
            push.closed(push.numbered(parted, self.rows_without(&lost)))
        } else {
            push.opened(&push.numbered(push.parted(self, 0.0)?, self.rows_now()))?
        };
        let done = joined
            .with_names_measured()
            .settled_along_seams()?
            .without_spare_faces(self.face_count());
        match done.self_crossing()? {
            Some(p) => Err(Tangled.at(p).into()),
            None => Ok(done.proven_made()?),
        }
    }

    /// Moves a flat face along its outward normal, together with everything around it up to the
    /// nearest place behind it where the solid runs straight, as [`stretched`](Self::stretched) does
    /// at a plane there
    ///
    /// So the rounds and holes at that end keep their size, and what lies behind that place stays.
    /// Everything else in front of it moves along. Fails with `NotFlat` when the face is not flat,
    /// with `TooLarge` when a negative distance is longer than the straight piece, and with
    /// `NotStraight` when that piece is too short to take anything away
    pub fn stretched_at(&self, face: &ChosenFaces, distance: f64) -> Result<Self, StretchError> {
        let (on, facing) = self.plane_of(face)?;
        let normal = facing.vector();
        // the heights over the face where something does not run straight, from the top down
        let mut spans: Vec<(f64, f64)> = self
            .triangles()
            .filter(|&t| !self.runs_along(t, normal))
            .map(|t| {
                let [a, b, c] = self.triangle(t).map(|p| (p - on).dot(normal));
                (a.min(b).min(c), a.max(b).max(c))
            })
            .collect();
        spans.sort_by(|a, b| b.1.total_cmp(&a.1));
        let heights = self.points().iter().map(|&p| (p - on).dot(normal));
        let back = heights.fold(0.0, f64::min);
        let mut end = 0.0f64;
        for (low, high) in spans {
            if high >= end - 2.0 * SPECK {
                end = end.min(low);
                continue;
            }
            let room = end - high;
            // rounding leaves the face itself a little off zero on a slanted part. More than a speck
            // of material has to stay on both sides of a slab, unless rounds or other shapes follow
            // there
            let is_at_end = end >= -2.0 * SPECK || high <= back + 2.0 * SPECK;
            if -distance > room + LEVEL || is_at_end && -distance >= room - 2.0 * SPECK {
                let most = if is_at_end { room - 3.0 * SPECK } else { room };
                let kind = if most > SPECK {
                    TooLarge { most }
                } else {
                    NotStraight
                };
                return Err(kind.at(on));
            }
            // the gap or the slab lies in the middle of the straight piece
            let height = 0.5 * (end + high - distance.min(0.0));
            return self.stretched(Plane::facing(on + normal * height, facing)?, distance);
        }
        Err(NotStraight.at(on))
    }

    /// The middle of a flat face and the way it looks
    fn plane_of(&self, face: &ChosenFaces) -> Result<(V3, Direction), StretchError> {
        let on = self.meant(face)?;
        let slack = FACE_FLAT.max(4.0 * self.file_rounding());
        // a sliver knows its own direction badly
        let widest = on.iter().fold(on[0], |widest, &t| {
            if self.normal(t).len() > (1.0 + 1e-9) * self.normal(widest).len() {
                t
            } else {
                widest
            }
        });
        let through = self.triangle(widest)[0];
        let normal = self.normal(widest).unit();
        let mut middle = ORIGIN;
        let mut area = 0.0;
        for &t in &on {
            let corners = self.triangle(t);
            let n = self.normal(t).dot(normal);
            // a face on the same plane that looks the other way is another face
            let off = |p: &V3| (*p - through).dot(normal).abs() > slack;
            if n < 0.0 || corners.iter().any(off) {
                return Err(NotFlat.at(corners[0]));
            }
            area += n;
            middle = middle + (corners[0] + corners[1] + corners[2]) * (n / 3.0);
        }
        let center = middle * (1.0 / area);
        // back onto the plane of a corner, which the sum misses by its rounding
        let center = center - normal * (center - through).dot(normal);
        Ok((center, Direction::new(normal)?))
    }

    /// The triangles of the face that a choice points at. Of a choice by places that is the face
    /// right there, without the rounds beside it
    fn meant(&self, face: &ChosenFaces) -> Result<Vec<Triangle>, StretchError> {
        let all = face.triangles_on(self)?;
        let FacesFrom::Places(places) = face.from() else {
            return Ok(all.to_vec());
        };
        let topology = self.topology()?;
        let surface = |t: Triangle| topology.faces()[topology.face_of()[t]].surface();
        let own = surface(places[0][0]);
        let is_on = |t: Triangle| {
            topology.face_of()[t] == topology.face_of()[places[0][0]]
                || surface(t).is_flush_with(own)
        };
        if let Some(&t) = places.iter().flatten().find(|&&t| !is_on(t)) {
            return Err(NotFlat.at(self.triangle(t)[0]));
        }
        Ok(all.iter().copied().filter(|&t| is_on(t)).collect())
    }

    /// The most that the digits of a file put a point off, in mm. 0 for a part that did not come
    /// from one
    pub(crate) fn file_rounding(&self) -> f64 {
        let within = |x: &Surface| match x {
            Surface::Unknown { within, .. } => *within,
            _ => 0.0,
        };
        self.faces().surfaces.iter().map(within).fold(0.0, f64::max)
    }

    /// The middle of a triangle that does not run along the normal of a plane, from `low` below it
    /// up to the plane
    fn bend_between(&self, at: Plane, low: f64) -> Option<V3> {
        let normal = at.normal().vector();
        // a gap is filled between two walls that meet at the plane, so what lies beside it counts.
        // A slab that goes away has to be straight only between its ends
        let margin = if low < 0.0 { -LEVEL } else { LEVEL };
        self.triangles().find_map(|t| {
            let corners = self.triangle(t);
            let [a, b, c] = corners.map(|p| (p - at.origin()).dot(normal));
            let is_beside = a.max(b).max(c) <= low - margin || a.min(b).min(c) >= margin;
            let bends = !is_beside && !self.runs_along(t, normal);
            bends.then(|| (corners[0] + corners[1] + corners[2]) * (1.0 / 3.0))
        })
    }

    /// Whether a triangle runs along a direction, and is not a facet of a round face that turns away
    /// from it
    fn runs_along(&self, t: Triangle, way: V3) -> bool {
        // the first facets of a fine round lean so little that only the surface tells them from a
        // flat wall
        let surface = self.faces().surfaces[self.faces().of[t]];
        if turns_away(surface, way) {
            return false;
        }
        // the rounding of a file can move two corners apart by twice as much, which tilts the facets
        // of a wall far from the origin
        let loose = match surface {
            Surface::Unknown { within, .. } => 2.0 * within,
            _ => 0.0,
        };
        let [a, b, c] = self.triangle(t);
        let longest = (a - b).len().max((b - c).len()).max((c - a).len());
        // a sliver has no clear direction, but it cannot lead anywhere either
        let n = self.normal(t);
        n.dot(way).abs() <= LEAN * n.len() + loose.max(1e-5) * longest
    }

    /// The solid without the last face numbers from `own` on that have no triangles
    fn without_spare_faces(self, own: usize) -> Self {
        let count = self.face_count();
        let used = numbers_in_use(self.face_numbers(), count);
        let last = used.marked().last().map_or(0, |f| f.row() + 1);
        let kept = last.max(own);
        if kept == count {
            return self;
        }
        let mut faces = self.faces().clone();
        faces = faces.without_numbers_from(kept);
        // a union gives these numbers to the faces of the other solid, so nothing may say anything
        // about them any more. The name of such a face still has a row for the piece behind
        let is_kept = |f: FaceNumber| f.row() < kept;
        faces.blur = faces.blur.renamed(|f| is_kept(f).then_some(f));
        faces
            .names
            .retain(|r| !matches!(r.place, NamePlace::Gone(Some(f)) if !is_kept(f)));
        self.with_faces(faces)
    }
}

/// Whether a round surface does not run along a direction
///
/// The plane of a flat face does not count. On a solid from a mesh it is that of the largest
/// triangle, and others in the face can run along where it does not
fn turns_away(s: Surface, way: V3) -> bool {
    match s {
        Surface::Cylinder { axis, .. } => axis.direction.vector().cross(way).len() > LEAN,
        Surface::Cone { .. }
        | Surface::Sphere { .. }
        | Surface::Torus { .. }
        | Surface::Turned { .. } => true,
        Surface::Flat { .. } | Surface::Free | Surface::Unknown { .. } => false,
    }
}
