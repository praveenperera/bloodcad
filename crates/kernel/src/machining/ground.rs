//! The flat face that a sketch lies on

use std::collections::{HashMap, HashSet};

use super::error::{
    FeatureError,
    FeatureErrorKind::{NotFlat, SeveralHighest},
};
use crate::chosen::ChosenFaces;
use crate::faces::{FaceNumber, root_of};
use crate::ids::{PointId, Side, Table, Triangle, id};
use crate::plane::{Direction, Plane};
use crate::solid::Solid;
use crate::surface::Surface;
use crate::tolerance::SPECK;
use crate::vector::{ORIGIN, V3, v3};

/// A corner this far from a plane still lies on it, in mm
const FLAT_ENOUGH: f64 = 1e-4;

/// A plane with the side that it looks to
#[derive(Clone, Copy, Debug)]
struct FlatPlane {
    through: V3,
    normal: V3,
}

impl FlatPlane {
    fn of(s: &Solid, t: Triangle) -> Self {
        Self {
            through: s.triangle(t)[0],
            normal: s.normal(t).unit(),
        }
    }

    fn height_of(self, p: V3) -> f64 {
        (p - self.through).dot(self.normal)
    }

    fn is_same(self, other: Self, slack: f64) -> bool {
        self.normal.dot(other.normal) > 1.0 - 1e-6 && self.height_of(other.through).abs() <= slack
    }
}

/// Triangles of one flat face, at least one, and its plane where the corners of a file only lie
/// near it
struct Ground {
    on: Vec<Triangle>,
    plane: Option<FlatPlane>,
}

id! {
    /// One side in the border of a face
    Hem
}

impl Solid {
    /// A sketch plane on the flat face with the highest middle, or on a chosen one
    ///
    /// The floor of a hole or pocket does not count, and neither does a facet of a round side, so a
    /// cylinder that lies on its side has only its two ends. Fails with `NotFlat` when no face is
    /// flat, and with `SeveralHighest` when the two highest lie in different planes, such as those
    /// two ends or both sides of a roof. Choose the face then
    ///
    /// The origin is the middle of the face. On a level top, sketch x and y follow world x and y.
    /// On a level underside sketch x does, and y runs the other way, as seen from below. On any
    /// other face sketch y points up the face, and x to the right seen from outside
    pub fn sketch_plane(&self, face: Option<&ChosenFaces>) -> Result<Plane, FeatureError> {
        let Ground { on, plane } = match face {
            Some(face) => Ground {
                on: face.triangles_on(self)?.to_vec(),
                plane: None,
            },
            None => self.highest_face()?,
        };
        let slack = self.flat_slack();
        let size = |t: Triangle| self.normal(t).len();
        // a sliver knows its own direction badly
        let widest = on.iter().copied().reduce(|best, t| {
            if size(t) > (1.0 + 1e-9) * size(best) {
                t
            } else {
                best
            }
        });
        let widest = widest.ok_or(NotFlat)?;
        let plane = plane.unwrap_or_else(|| FlatPlane::of(self, widest));
        let normal = plane.normal;
        let mut middle = ORIGIN;
        let mut area = 0.0;
        for &t in &on {
            let corners = self.triangle(t);
            if let Some(&p) = corners.iter().find(|&&p| plane.height_of(p).abs() > slack) {
                return Err(NotFlat.at(p));
            }
            let n = self.normal(t).dot(normal);
            // a face on the same plane that looks the other way is another face
            if n < 0.0 {
                return Err(NotFlat.at(corners[0]));
            }
            area += n;
            middle = middle + (corners[0] + corners[1] + corners[2]) * (n / 3.0);
        }
        let center = middle * (1.0 / area);
        // back onto the plane of a corner, which the sum misses by its rounding
        let center = center - normal * plane.height_of(center);
        let x = if normal.z.abs() > 1.0 - 1e-9 {
            Direction::X
        } else {
            Direction::new(v3(0.0, 0.0, 1.0).cross(normal))?
        };
        Ok(Plane::new(center, x, Direction::new(normal)?)?)
    }

    /// The connected flat face whose middle is highest
    fn highest_face(&self) -> Result<Ground, FeatureError> {
        let surfaces = &self.faces().surfaces;
        let is_unknown = |f: FaceNumber| matches!(surfaces[f], Surface::Unknown { .. });
        let found = if self.faces().of.iter().any(|&f| is_unknown(f)) {
            Some(self.with_surfaces_found(None)?)
        } else {
            None
        };
        let known = found.as_ref().unwrap_or(self);
        let planes = known.flat_planes();
        let slack = self.flat_slack();
        let mut seen: Table<Triangle, bool> = Table::filled(self.triangle_count(), false);
        let mut best: Option<(f64, FlatPlane, Vec<Triangle>)> = None;
        let mut others = Vec::new();
        for t in self.triangles() {
            let Some(plane) = planes[known.faces().of[t]] else {
                continue;
            };
            if seen[t] {
                continue;
            }
            let face = known.flat_face_over(t, plane, &planes, slack, &mut seen);
            if self.is_walled_in(&face, plane) || self.is_crumb(&face) {
                continue;
            }
            let mut sum = 0.0;
            let mut area = 0.0;
            for &k in &face {
                let n = self.normal(k).len();
                let [a, b, c] = self.triangle(k);
                area += n;
                sum += n * (a.z + b.z + c.z) / 3.0;
            }
            let height = sum / area;
            others.push((height, plane));
            if best.as_ref().is_none_or(|(top, ..)| height > top + 1e-9) {
                best = Some((height, plane, face));
            }
        }
        let (top, plane, on) = best.ok_or(NotFlat)?;
        // no other plane may have a face as high as the best one
        let is_rival = |o: &&(f64, FlatPlane)| o.0 >= top - slack && !o.1.is_same(plane, slack);
        if let Some((_, rival)) = others.iter().find(is_rival) {
            return Err(SeveralHighest.at(rival.through));
        }
        Ok(Ground {
            on,
            plane: (slack > FLAT_ENOUGH).then_some(plane),
        })
    }

    /// Whether some triangles are too small to stand on, as a crumb that a cut left in a corner:
    /// less than 0.1 x 0.1 mm. A strip of a file is too narrow when the digits of the file tilt it
    /// by about a degree
    fn is_crumb(&self, face: &[Triangle]) -> bool {
        let first = self.triangle(face[0])[0];
        let mut area = 0.0;
        let mut long: f64 = 0.0;
        for &t in face {
            area += self.normal(t).len() / 2.0;
            for p in self.triangle(t) {
                long = long.max((p - first).len());
            }
        }
        area < 0.01 || area < 100.0 * self.file_rounding() * long
    }

    /// How far corners may lie from the plane of a flat face, which is more in a file with few
    /// digits
    fn flat_slack(&self) -> f64 {
        FLAT_ENOUGH.max(4.0 * self.file_rounding())
    }

    /// The plane of each face, by its number, after the search for surfaces. A round face has none,
    /// even if some of its facets could pass for one
    fn flat_planes(&self) -> Table<FaceNumber, Option<FlatPlane>> {
        let surfaces = &self.faces().surfaces;
        // a sliver knows its own direction badly
        let mut widest: Table<FaceNumber, Option<Triangle>> = Table::filled(surfaces.len(), None);
        let size = |t: Triangle| self.normal(t).len();
        for (t, &f) in self.faces().of.numbered() {
            let can_be_flat = match surfaces[f] {
                Surface::Unknown { flat, .. } => flat,
                Surface::Free => true,
                // the corners of a few wide facets can lie in one plane on a low dome
                Surface::Turned { curve, .. } => curve.bounds().height() <= FLAT_ENOUGH,
                // these are known to be flat, or curved
                Surface::Flat { .. }
                | Surface::Cylinder { .. }
                | Surface::Cone { .. }
                | Surface::Sphere { .. }
                | Surface::Torus { .. } => false,
            };
            if can_be_flat && widest[f].is_none_or(|w| size(w) < size(t)) {
                widest[f] = Some(t);
            }
        }
        let mut planes: Table<FaceNumber, Option<FlatPlane>> = widest
            .iter()
            .map(|w| w.map(|t| FlatPlane::of(self, t)))
            .collect();
        // a free surface does not tell whether it is flat
        for (t, &f) in self.faces().of.numbered() {
            let is_off = |plane: FlatPlane| {
                let corners = self.triangle(t);
                corners
                    .iter()
                    .any(|&p| plane.height_of(p).abs() > FLAT_ENOUGH)
            };
            if planes[f].is_some_and(is_off) {
                planes[f] = None;
            }
        }
        for (f, surface) in surfaces.numbered() {
            if let Surface::Flat { through, outward } = *surface {
                planes[f] = Some(FlatPlane {
                    through,
                    normal: outward.vector(),
                });
            }
        }
        planes
    }

    /// Whether the solid rises all around a flat face, as around the floor of a hole. Holes in that
    /// floor change nothing
    fn is_walled_in(&self, face: &[Triangle], plane: FlatPlane) -> bool {
        let own: HashSet<Triangle> = face.iter().copied().collect();
        let borders = face.iter().flat_map(|t| t.sides());
        let border: Table<Hem, Side> = borders
            .filter(|&h| !own.contains(&self.pair()[h].triangle()))
            .collect();
        // the way around each border, by the corner that a piece of it starts at
        let from: HashMap<PointId, Hem> = border
            .numbered()
            .map(|(i, &h)| (self.corners()[h], i))
            .collect();
        let mut parent: Table<Hem, Hem> = border.ids().collect();
        for (i, h) in border.numbered() {
            if let Some(&next) = from.get(&self.corners()[h.after()]) {
                let (a, b) = (root_of(&parent, i), root_of(&parent, next));
                parent[a.max(b)] = a.min(b);
            }
        }
        // the outer one turns the other way than those of the holes
        let mut areas = Table::filled(border.len(), 0.0);
        for (i, h) in border.numbered() {
            let [p, q] = [*h, h.after()].map(|h| self.corner(h) - plane.through);
            areas[root_of(&parent, i)] += p.cross(q).dot(plane.normal);
        }
        let is_open = |(i, h): (Hem, &Side)| {
            let beyond = self.corner(self.pair()[*h].before());
            areas[root_of(&parent, i)] > 0.0 && plane.height_of(beyond) <= SPECK
        };
        !border.numbered().any(is_open)
    }

    /// The connected triangles in the plane of a triangle, over all known flat faces that go on
    /// there
    fn flat_face_over(
        &self,
        first: Triangle,
        plane: FlatPlane,
        planes: &Table<FaceNumber, Option<FlatPlane>>,
        slack: f64,
        seen: &mut Table<Triangle, bool>,
    ) -> Vec<Triangle> {
        let of = &self.faces().of;
        let mut out = vec![first];
        let mut next = 0;
        seen[first] = true;
        while let Some(&k) = out.get(next) {
            next += 1;
            for h in k.sides() {
                let o = self.pair()[h].triangle();
                let goes_on =
                    |theirs: FlatPlane| of[o] == of[first] || plane.is_same(theirs, slack);
                if !seen[o] && planes[of[o]].is_some_and(goes_on) {
                    seen[o] = true;
                    out.push(o);
                }
            }
        }
        out
    }
}
