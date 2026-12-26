//! Which triangles make up a face of the model, and what keeps a face the same through an edit

pub(crate) mod blur;
pub(crate) mod chords;
pub(crate) mod geometry;
pub(crate) mod names;
mod naming;
mod numbering;

use std::collections::HashMap;
use std::f64::consts::PI;

use crate::error::{ShapeError, ShapeErrorKind::BadAngle};
use crate::ids::{Id, PointId, Side, Table, Triangle, id};
use crate::mesh::height_and_normal;
use crate::plane::Direction;
use crate::solid::Solid;
use crate::surface::Surface;
use crate::tolerance::SPECK;
use crate::trig::{cos, sin_cos_degrees};
use crate::trimmed::SurfaceSpline;
use crate::vector::V3;
use blur::Blur;
use chords::Chords;
use names::{FaceLink, NamePlace, NameRow, face_areas, numbers_in_use, rows_in_use, rows_joined};

use numbering::Numbering;

pub use geometry::{FaceGeometry, SmoothPatch, SurfaceAccuracy};
pub use naming::{FaceName, FaceNameError, FaceNameErrorKind};

id! {
    /// The number of a model face, such as the lid of a box or the round side of a hole
    ///
    /// Numbers belong to one solid and count from 0. Every edit keeps them:
    ///
    /// - [`Solid::moved`] changes no number
    /// - In a Boolean the first solid keeps its numbers, and [`FaceNumber::behind`] gives those of the second
    /// - A face that a cut splits keeps one number for all its pieces
    /// - A face that vanishes leaves its number unused
    ///
    /// Sweeps give [`START_FACE`] and [`END_FACE`] to their two ends and [`FaceNumber::wall`] to
    /// the rest
    FaceNumber
}

/// The face where a sweep starts: the bottom of a box, or the profile at the start of a part turn
pub const START_FACE: FaceNumber = FaceNumber(0);
/// The face where a sweep ends: the top of a box, or the profile at the end of a part turn
pub const END_FACE: FaceNumber = FaceNumber(1);

impl FaceNumber {
    /// The face that edge `n` of the profile sweeps, counted from 0 over the outline and then the
    /// holes
    ///
    /// A whole circle or ellipse is one edge here. In a `loft` through more than two sections, the
    /// edges of the first gap come first, then those of the next. The round side of a cylinder,
    /// cone, ball or ring is wall 0
    pub fn wall(n: usize) -> Self {
        Self::new(n + 2)
    }

    /// The number that face `self` of the second solid has in the result of a Boolean with `first`
    pub fn behind(self, first: &Solid) -> Self {
        self.later(first.face_count())
    }

    /// The number as a plain count from 0
    pub fn index(self) -> usize {
        self.row()
    }

    pub(crate) fn later(self, by: usize) -> Self {
        Self::new(by + self.row())
    }
}

/// The model faces of a solid: the number of the face for each triangle, and one authoritative
/// [`FaceGeometry`] for each number
///
/// `names` holds the names that `Solid::named` and its relatives gave. `sides` is how many walls
/// the sweep made that built the solid, as long as nothing but moves changed it. An edit makes its
/// result out of the old value, so that nothing gets lost. `blur` tells which faces a grid made, and
/// `chords` how closely the facets of a face follow its curve
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Faces {
    numbering: Numbering,
    pub(crate) names: Vec<NameRow>,
    pub(crate) sides: Option<usize>,
    pub(crate) blur: Blur,
    chords: Chords,
}

/// Turns between neighbors up to this many degrees belong to one face when only triangles are known
pub(crate) const SMOOTH: f64 = 15.0;

/// Two facets of a coarse circle turn by no more than this, in radians
const SHAPE_TURN: f64 = 0.72;

/// The direction and the size of every triangle
struct Leans {
    normals: Table<Triangle, V3>,
    /// Twice the area, or zero for a sliver, whose direction means nothing
    sizes: Table<Triangle, f64>,
}

impl Faces {
    /// How closely the facets of each face follow its curve
    pub(crate) fn chords(&self) -> &Chords {
        &self.chords
    }

    /// Groups triangles into faces by how much their neighbors turn
    pub(crate) fn by_angle(
        points: &Table<PointId, V3>,
        corners: &Table<Side, PointId>,
        pair: &Table<Side, Side>,
        degrees: f64,
        within: f64,
    ) -> Self {
        let count = corners.len() / 3;
        let triangles = || (0..count).map(Triangle::new);
        let mut leans = Leans {
            normals: Table::with_capacity(count),
            sizes: Table::with_capacity(count),
        };
        for t in triangles() {
            let [a, b, c] = t.sides().map(|h| points[corners[h]]);
            let (height, normal) = height_and_normal(a, b, c);
            leans.normals.push(normal);
            leans.sizes.push(if height <= SPECK {
                0.0
            } else {
                (b - a).cross(c - a).len()
            });
        }
        // the allowance keeps facets of exactly the limit together after rounding in a file
        let (_, least) = sin_cos_degrees(degrees + 0.01);
        let mut of: Table<Triangle, Option<FaceNumber>> = Table::filled(count, None);
        let mut surfaces: Table<FaceNumber, Surface> = Table::new();
        // slivers wait until every face with a direction is known, and then follow a neighbor
        for wants_sliver in [false, true] {
            let is_sliver = |t: Triangle| leans.sizes[t] == 0.0;
            for seed in triangles() {
                if of[seed].is_some() || is_sliver(seed) != wants_sliver {
                    continue;
                }
                let id = FaceNumber::new(surfaces.len());
                let mut members = vec![seed];
                of[seed] = Some(id);
                let mut at = 0;
                while let Some(&t) = members.get(at) {
                    at += 1;
                    for next in t.sides().map(|h| pair[h].triangle()) {
                        if of[next].is_some() || is_sliver(next) != wants_sliver {
                            continue;
                        }
                        if !wants_sliver && leans.normals[t].dot(leans.normals[next]) < least {
                            continue;
                        }
                        of[next] = Some(id);
                        members.push(next);
                    }
                }
                let flat = flat_through(points, corners, &members, &leans);
                surfaces.push(flat.unwrap_or(Surface::Unknown {
                    degrees,
                    within,
                    flat: false,
                }));
            }
            if !wants_sliver {
                follow_neighbors(pair, &mut of);
            }
        }
        let of = of.map(|f| f.expect("every triangle was a seed or joined one"));
        if degrees >= SMOOTH {
            for f in doubtful_flats(&of, pair, &surfaces, &leans, degrees) {
                surfaces[f] = Surface::Unknown {
                    degrees,
                    within,
                    flat: true,
                };
            }
        }
        Self::new(of, surfaces)
    }

    /// The faces of two solids as one list, for a surface made of both, where `of` holds the new
    /// number of each triangle. The numbers of `next` follow behind those of `self`
    pub(crate) fn followed_by(&self, next: &Self, of: Table<Triangle, FaceNumber>) -> Self {
        let geometries = self
            .geometries
            .iter()
            .chain(&next.geometries)
            .cloned()
            .collect();
        let names = self
            .names
            .iter()
            .cloned()
            .chain(next.names_behind(self.face_count()))
            .collect();
        Self {
            names,
            blur: self.blur.followed_by(self.face_count(), &next.blur),
            chords: self.chords.followed_by(self.face_count(), &next.chords),
            ..Self::with_geometries(of, geometries)
        }
    }

    /// The names after `by` other faces moved in front of these
    pub(crate) fn names_behind(&self, by: usize) -> impl Iterator<Item = NameRow> {
        self.names.iter().map(move |r| r.at(r.place.behind(by)))
    }

    /// The same faces after an edit gave them other triangles
    pub(crate) fn with_triangles(&self, of: Table<Triangle, FaceNumber>) -> Self {
        let names = if self.names.is_empty() {
            Vec::new()
        } else {
            let used = numbers_in_use(&of, self.face_count());
            rows_in_use(&self.names, &used)
        };
        Self {
            names,
            blur: self.blur.clone(),
            chords: self.chords.clone(),
            ..Self::with_geometries(of, self.geometries.clone())
        }
    }

    /// The names without any face, for an operation that makes all faces anew
    pub(crate) fn names_gone(&self) -> Vec<NameRow> {
        let mut rows = rows_in_use(&self.names, &Table::filled(self.face_count(), false));
        for r in &mut rows {
            r.place = NamePlace::Gone(None);
        }
        rows
    }

    /// The faces of some of the triangles, in the order given, numbered anew without gaps
    ///
    /// For taking a file apart into many bodies, where a full list of surfaces in every piece would
    /// add up. A file has no names, and others are gone after it
    pub(crate) fn taken_from(&self, triangles: &[Triangle]) -> Self {
        let mut fresh = HashMap::new();
        let mut geometries = Table::new();
        let of = triangles.iter().map(|&t| {
            let old = self.of[t];
            *fresh
                .entry(old)
                .or_insert_with(|| geometries.push(self.geometries[old].clone()))
        });
        let of = of.collect();
        Self {
            names: self.names_gone(),
            blur: self.blur.renamed(|f| fresh.get(&f).copied()),
            chords: self
                .chords
                .renamed(self.face_count(), |f| fresh.get(&f).copied()),
            ..Self::with_geometries(of, geometries)
        }
    }

    /// The same faces of a new sweep numbered anew: `order[i]` is the old number of face `i`, and
    /// must name every face that has triangles. The first two are the start and the end
    pub(crate) fn renumbered(&self, order: &[FaceNumber]) -> Self {
        let mut fresh = Table::filled(self.face_count(), START_FACE);
        for (i, &old) in order.iter().enumerate() {
            fresh[old] = FaceNumber::new(i);
        }
        let of = self.of.map(|&f| fresh[f]);
        let geometries = order.iter().map(|&f| self.geometries[f].clone()).collect();
        let used = numbers_in_use(&self.of, self.face_count());
        let place = |f: FaceNumber| used[f].then(|| fresh[f]);
        Self {
            sides: Some(order.len() - 2),
            chords: self.chords.renamed(self.face_count(), place),
            ..Self::with_geometries(of, geometries)
        }
    }
}

/// The flat faces that at least two others meet at a small turn. Rounding can bend some facets of a
/// circle and leave others flat, so the others need not be flat
fn doubtful_flats(
    of: &Table<Triangle, FaceNumber>,
    pair: &Table<Side, Side>,
    surfaces: &Table<FaceNumber, Surface>,
    leans: &Leans,
    degrees: f64,
) -> Vec<FaceNumber> {
    let least = cos(SHAPE_TURN.max(degrees * PI / 180.0));
    let mut first: Table<FaceNumber, Option<FaceNumber>> = Table::filled(surfaces.len(), None);
    let mut seen = Table::filled(surfaces.len(), false);
    let mut out = Vec::new();
    for (h, &other) in pair.numbered() {
        let beyond = other.triangle();
        let (f, g) = (of[h.triangle()], of[beyond]);
        if f == g || seen[f] {
            continue;
        }
        let Surface::Flat { outward, .. } = surfaces[f] else {
            continue;
        };
        let theirs = if let Surface::Flat { outward, .. } = surfaces[g] {
            outward.vector()
        } else {
            leans.normals[beyond]
        };
        // a sliver tells no direction
        if leans.sizes[beyond] == 0.0 || outward.vector().dot(theirs) < least {
            continue;
        }
        match first[f] {
            None => first[f] = Some(g),
            Some(known) if known == g => {}
            Some(_) => {
                seen[f] = true;
                out.push(f);
            }
        }
    }
    out
}

/// Gives each triangle without a number that of a neighbor, from triangle to triangle
fn follow_neighbors(pair: &Table<Side, Side>, of: &mut Table<Triangle, Option<FaceNumber>>) {
    let mut known: Vec<Triangle> = of.ids().filter(|&t| of[t].is_some()).collect();
    let mut at = 0;
    while let Some(&t) = known.get(at) {
        at += 1;
        for next in t.sides().map(|h| pair[h].triangle()) {
            if of[next].is_none() {
                of[next] = of[t];
                known.push(next);
            }
        }
    }
}

/// The plane of the largest triangle, if all points lie on it to within a speck
fn flat_through(
    points: &Table<PointId, V3>,
    corners: &Table<Side, PointId>,
    members: &[Triangle],
    leans: &Leans,
) -> Option<Surface> {
    let first = *members.first()?;
    let best = members.iter().fold(first, |best, &t| {
        if leans.sizes[t] > leans.sizes[best] {
            t
        } else {
            best
        }
    });
    if leans.sizes[best] == 0.0 {
        return None;
    }
    let through = points[corners[best.side(0)]];
    let normal = leans.normals[best];
    let is_flat = members
        .iter()
        .flat_map(|t| t.sides())
        .all(|h| (points[corners[h]] - through).dot(normal).abs() <= SPECK);
    is_flat.then(|| Surface::Flat {
        through,
        outward: Direction::of_unit(normal),
    })
}

/// The end of the way up from `i` in a forest where each root names itself
pub(crate) fn root_of<I: Id>(parent: &Table<I, I>, i: I) -> I {
    let mut k = i;
    while parent[k] != k {
        k = parent[k];
    }
    k
}

impl Solid {
    /// How many face numbers the solid has given out, with those of vanished faces
    pub fn face_count(&self) -> usize {
        self.faces().face_count()
    }

    /// The face that each triangle belongs to
    pub fn face_numbers(&self) -> &Table<Triangle, FaceNumber> {
        &self.faces().of
    }

    /// The exact surface classification of a face. `None` if the solid never gave out that number
    pub fn surface(&self, f: FaceNumber) -> Option<Surface> {
        self.faces().geometries.get(f).map(FaceGeometry::surface)
    }

    /// The authoritative geometry record of a face. `None` if the solid never gave out that number
    pub fn face_geometry(&self, f: FaceNumber) -> Option<&FaceGeometry> {
        self.faces().geometries.get(f)
    }

    /// The smooth B-spline patch of a face, if recorded
    pub fn smooth_patch(&self, f: FaceNumber) -> Option<&SmoothPatch> {
        self.faces()
            .geometries
            .get(f)
            .and_then(FaceGeometry::smooth_patch)
    }

    /// The smooth B-spline surface and outward orientation of a face, if recorded
    pub fn surface_spline(&self, f: FaceNumber) -> Option<(&SurfaceSpline, bool)> {
        self.smooth_patch(f)
            .map(|patch| (&*patch.spline, patch.outward))
    }

    /// The same triangles, with one number for faces that touch and are flush with each other
    ///
    /// A union of two blocks side by side keeps two faces on top. This makes them one, under the
    /// lower number. The numbers of all other faces stay
    pub fn with_flush_faces_joined(&self) -> Self {
        self.with_seams_joined(self.face_count())
    }

    /// Faces from number `filler` on fill a gap between the others, so they do not count as
    /// neighbors with other names
    pub(crate) fn with_seams_joined(&self, filler: usize) -> Self {
        let faces = self.faces();
        let mut parent: Table<FaceNumber, FaceNumber> = faces.geometries.ids().collect();
        for (h, &other) in self.pair().numbered() {
            let a = root_of(&parent, faces.of[h.triangle()]);
            let b = root_of(&parent, faces.of[other.triangle()]);
            if a != b && faces.surface(a).is_flush_with(faces.surface(b)) {
                parent[a.max(b)] = a.min(b);
            }
        }
        let root: Table<FaceNumber, FaceNumber> =
            parent.ids().map(|f| root_of(&parent, f)).collect();
        let of = faces.of.map(|&f| root[f]);
        let names = if faces.names.is_empty() {
            Vec::new()
        } else {
            let used = numbers_in_use(&faces.of, self.face_count());
            let links: Vec<FaceLink> = root
                .numbered()
                .filter(|&(f, _)| used[f])
                .map(|(from, &to)| FaceLink { from, to })
                .collect();
            rows_joined(
                &self.rows_now(),
                &links,
                &face_areas(self.places(), &of, root.len()),
                filler,
            )
        };
        self.clone().with_faces(Faces {
            names,
            blur: faces.blur.renamed(|f| Some(root[f])),
            chords: faces.chords.renamed(root.len(), |f| Some(root[f])),
            ..Faces::with_geometries(of, faces.geometries.clone())
        })
    }

    /// The same triangles with new face numbers, for a solid that came from a file
    ///
    /// Neighbors that meet at a turn of at most `degrees` belong to one face. That is how a file
    /// gets its numbers when it becomes a solid, at 15 degrees. A flat face that runs smoothly into
    /// a rounding is one face with it. Only flat faces get a surface, the others are `Unknown`. At
    /// 15 degrees and more, so is a flat one with two neighbors that lean by less than 41 degrees,
    /// since it can be a facet of a coarse circle. Names of faces are gone after it
    pub fn with_faces_by_angle(&self, degrees: f64) -> Result<Self, ShapeError> {
        if !(0.0..90.0).contains(&degrees) {
            return Err(BadAngle.into());
        }
        let faces = Faces::by_angle(
            self.points(),
            self.corners(),
            self.pair(),
            degrees,
            self.rounding(),
        );
        let names = self.faces().names_gone();
        let old = self.faces();
        let blur = old.blur.taken_over(&old.of, &faces.of);
        let count = faces.face_count();
        let chords = old.chords.taken_over(&old.of, &faces.of, count);
        Ok(self.clone().with_faces(Faces {
            names,
            blur,
            chords,
            ..faces
        }))
    }

    /// How far a face may lie off the shape that was asked for because a grid made it, or because it
    /// lost triangles, in mm
    ///
    /// This is 0 for every other face. No place on the face is farther off than this. The other way
    /// around, a tip that gets thinner all the way can lose more of its end
    pub fn grid_error(&self, f: FaceNumber) -> f64 {
        self.faces().blur.of(f)
    }

    /// How far the curved shape of a face may lie off its facets, in mm, where the step that made it
    /// promised that. No place of the face lies farther off
    ///
    /// Walls of prisms, lofts and bodies of revolution have this, and keep it through moves and
    /// Booleans, where a larger scale makes it larger. `None` means that nobody knows, as for a file, a texture or
    /// most sweeps along a path. What a grid adds comes on top, as [`Solid::grid_error`]
    pub fn chord_bound(&self, f: FaceNumber) -> Option<f64> {
        self.faces().chords.of(f)
    }

    /// The same solid with this promise about the facets of every face
    pub(crate) fn with_chords(self, chord: f64) -> Self {
        let chords = Chords::even(self.face_count(), chord);
        let faces = self.faces().clone().with_chords(chords);
        self.with_faces(faces)
    }

    /// The largest [`Solid::grid_error`] of all faces that have triangles
    pub fn most_grid_error(&self) -> f64 {
        let errors = self.face_numbers().iter().map(|&f| self.grid_error(f));
        errors.fold(0.0, f64::max)
    }

    /// The largest error of the faces of some triangles, from a grid that made them
    pub(crate) fn blur_under(&self, kept: &Table<Triangle, bool>) -> f64 {
        let errors = kept
            .marked()
            .map(|t| self.grid_error(self.face_numbers()[t]));
        errors.fold(0.0, f64::max)
    }

    /// The same solid with at least this error in every face that a grid made
    pub(crate) fn with_blur_raised(self, least: f64) -> Self {
        let faces = Faces {
            blur: self.faces().blur.raised(least),
            ..self.faces().clone()
        };
        self.with_faces(faces)
    }

    /// The same solid as a grid made it, with this error in every face
    pub(crate) fn with_blur(self, error: f64) -> Self {
        let blur = Blur::even(self.face_count(), error);
        let faces = Faces {
            blur,
            ..self.faces().clone()
        };
        self.with_faces(faces)
    }
}
