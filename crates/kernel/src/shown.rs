//! The surfaces that the triangles of a file show
//!
//! A file knows only points and triangles. Flat facets that meet smoothly are put into a net, and a
//! cylinder, cone, ball or ring is fitted to a few of them and grows from facet to facet while the
//! corners lie on it. It counts only if its facets prove it, so that a polygon stays one

mod bands;
mod faces;
mod grow;
mod net;
mod patches;
mod pieces;
mod proof;
mod round;
mod search;
mod snap;
mod starts;

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use crate::budget::{Limit, step};
use crate::error::{ShapeError, ShapeErrorKind::BadTolerance};
use crate::faces::{FaceGeometry, FaceNumber, Faces};
use crate::ids::{PointId, Table, Triangle};
use crate::solid::Solid;
use crate::surface::Surface;
use crate::trig::hypot;
use grow::Growth;
use net::{Net, PatchId};
use proof::Claim;
pub(crate) use round::{FIT_POINTS, Round, ball_through, circle_around};
use snap::SnapProof;

/// How sure it is that the triangles of a file follow a surface
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sureness {
    /// So many corners lie on the surface that nothing else explains them
    Sure,
    /// The corners fit, but few or coarse facets could mean something else too, such as a polygon with
    /// 12 sides
    Likely,
}

/// A round surface that some triangles of a file follow
#[derive(Clone, Debug, PartialEq)]
pub struct FoundSurface {
    /// The cylinder, cone, ball or ring
    pub surface: Surface,
    /// Whether anything else could explain the triangles
    pub sureness: Sureness,
    /// How far the corners between facets lie from the surface at most, in mm
    pub off: f64,
    /// How deep the middle of a facet lies under the surface at most, in mm. The file was that coarse
    pub sag: f64,
    /// The number of flat facets
    pub facets: usize,
    /// The angle that the facets cover around the axis, in degrees. 360 for a whole hole
    pub around: f64,
    /// The angle that they cover across the tube of a ring, in degrees
    pub across: f64,
    /// The triangles, in rising order
    pub triangles: Vec<Triangle>,
}

/// A fit is not exact either, so a corner may lie this many times farther off than rounding explains
const SLACK: f64 = 1.5;

/// The typical distance of the corners from a surface, as a share of the largest that rounding
/// makes. Even errors give a third
const TYPICAL: f64 = 0.45;

/// Rounding of more than this in mm comes from cut off decimals, and can be as large as the facets
/// of a small hole are deep
const ROUGH: f64 = 1e-4;

/// More planes or round surfaces than this are not searched for one that fits
const PLANES_MOST: usize = 400;

/// The largest rounding of a file that a caller may name, in mm
const WITHIN_MOST: f64 = 0.1;

impl Solid {
    /// The round surfaces that the triangles without a known surface follow, the largest first
    ///
    /// For a part that came from a file. `within` is how far its points may lie from where they should
    /// be, in mm. When it is missing, it follows from how many digits the numbers of the file have
    pub fn find_surfaces(&self, within: Option<f64>) -> Result<Vec<FoundSurface>, ShapeError> {
        let mut out = self.shapes_in(self.rounding_or(within)?)?;
        out.sort_by_key(|f| Reverse(f.triangles.len()));
        Ok(out)
    }

    /// The same triangles, where the faces take the surfaces that they show
    ///
    /// A part from a file knows only its flat sides, and one long smooth face can hold a wall and the
    /// round beside it. After this each wall, hole and round is a face of its own, with the plane,
    /// cylinder, cone, ball or ring that its corners lie on, so the searches treat it like a built part.
    /// Only what is [`Sureness::Sure`] counts, and the rest stays [`Surface::Unknown`]. Numbers that lie
    /// closer to whole hundredths than the rounding of the file become whole. Names of faces are gone
    /// after it. The solid has these surfaces on record from then on, so [`Face::is_exact`] is true for
    /// them, and only [`Solid::find_surfaces`] tells how far the corners are off. `within` is the same as
    /// there
    ///
    /// [`Face::is_exact`]: crate::Face::is_exact
    pub fn with_surfaces_found(&self, within: Option<f64>) -> Result<Self, ShapeError> {
        Ok(self.with_surfaces_known(self.rounding_or(within)?)?)
    }

    /// The same for a file whose points lie up to `noise` mm off
    pub(crate) fn with_surfaces_known(&self, noise: f64) -> Result<Self, Limit> {
        let old = self.faces();
        // known faces keep their authoritative geometry (including splines), and all numbers start
        // anew without gaps
        let mut geometries: Table<FaceNumber, FaceGeometry> = Table::new();
        let mut fresh: HashMap<FaceNumber, FaceNumber> = HashMap::new();
        let mut of = old.of.clone();
        for t in self.triangles().filter(|&t| !self.is_unknown(t)) {
            let number = old.of[t];
            of[t] = *fresh
                .entry(number)
                .or_insert_with(|| geometries.push(old.geometry(number).clone()));
        }
        for f in self.surfaces_shown(noise)? {
            let number = geometries.push(FaceGeometry::Plain(f.surface));
            for t in f.triangles {
                of[t] = number;
            }
        }
        let blur = old.blur.taken_over(&old.of, &of);
        let chords = old.chords().taken_over(&old.of, &of, geometries.len());
        Ok(self.clone().with_faces(
            Faces::with_geometries(of, geometries)
                .with_names(old.names_gone())
                .with_blur(blur)
                .with_chords(chords),
        ))
    }

    fn rounding_or(&self, within: Option<f64>) -> Result<f64, ShapeError> {
        match within {
            None => Ok(self.rounding()),
            Some(w) if w > 0.0 && w <= WITHIN_MOST => Ok(w),
            Some(_) => Err(BadTolerance.into()),
        }
    }

    /// Whether nobody recorded a surface for the face of a triangle
    pub(crate) fn is_unknown(&self, t: Triangle) -> bool {
        let faces = self.faces();
        matches!(faces.surface(faces.of[t]), Surface::Unknown { .. })
    }

    /// The round surfaces that hold, with whole numbers where the file allows them
    fn shapes_in(&self, noise: f64) -> Result<Vec<FoundSurface>, Limit> {
        let is_rough = noise > ROUGH;
        let mut known: Vec<Round> = Vec::new();
        let mut out = Vec::new();
        let mut open: Table<Triangle, bool> =
            self.triangles().map(|t| self.is_unknown(t)).collect();
        // on a rough file, neighboring facets look like one flat patch. So what is left is searched again
        // by single triangles
        let slacks = [2.5 * noise, 0.6 * noise];
        for flat in slacks.into_iter().take(if is_rough { 2 } else { 1 }) {
            if !open.iter().any(|&o| o) {
                break;
            }
            let net = Net::new(self, noise, flat)?;
            let mut claims = net.without_bands(net.claims(&open)?)?;
            claims.sort_by_key(|c| Reverse(c.growth.members.len()));
            for claim in claims {
                step(8 * claim.growth.members.len())?;
                let found = net.found(&claim, &mut known, &open);
                for &t in found.iter().flat_map(|f| &f.triangles) {
                    open[t] = false;
                }
                out.extend(found);
            }
        }
        if is_rough {
            self.shapes_gathered(out, noise)
        } else {
            Ok(out)
        }
    }

    /// Gives each surface the triangles beside it that lie on it too, and those of its smaller copies
    ///
    /// On a rough file the search stops at a facet that rounding has tilted, and starts again behind it
    /// with other numbers
    fn shapes_gathered(
        &self,
        mut all: Vec<FoundSurface>,
        noise: f64,
    ) -> Result<Vec<FoundSurface>, Limit> {
        // the sure ones first, and the largest among them
        all.sort_by_key(|f| (f.sureness != Sureness::Sure, Reverse(f.facets)));
        let mut owner: Table<Triangle, Option<usize>> = Table::filled(self.triangle_count(), None);
        for (i, f) in all.iter().enumerate() {
            for &t in &f.triangles {
                owner[t] = Some(i);
            }
        }
        let rounds: Vec<Round> = all
            .iter()
            .map(|f| Round::new(f.surface).expect("the search finds only round surfaces"))
            .collect();
        let slack = SLACK * noise;
        let mut gone = vec![false; all.len()];
        for i in 0..all.len() {
            if gone[i] {
                continue;
            }
            let (surface, deep) = (rounds[i], 1.3 * all[i].sag + slack);
            // it can only have lost some of its own so far
            let own = all[i].triangles.iter().copied();
            let mut work: Vec<Triangle> = own.filter(|&t| owner[t] == Some(i)).collect();
            let mut lost: HashMap<usize, usize> = HashMap::new();
            while let Some(t) = work.pop() {
                step(8)?;
                for other in t.sides().map(|h| self.pair()[h].triangle()) {
                    let old = owner[other];
                    let is_copy = |k: usize| k > i && rounds[k].is_like(surface, 100.0 * noise);
                    if !old.is_none_or(is_copy)
                        || !self.is_unknown(other)
                        || !self.lies_on(other, surface, deep, slack)
                    {
                        continue;
                    }
                    if let Some(old) = old {
                        *lost.entry(old).or_default() += 1;
                    }
                    owner[other] = Some(i);
                    work.push(other);
                }
            }
            // what is left of a copy is no surface of its own
            for (old, count) in lost {
                if 2 * count > all[old].triangles.len() {
                    gone[old] = true;
                    for &t in &all[old].triangles {
                        if owner[t] == Some(old) {
                            owner[t] = None;
                        }
                    }
                }
            }
        }
        for f in &mut all {
            f.triangles.clear();
        }
        for (t, i) in owner.numbered() {
            if let Some(i) = *i {
                all[i].triangles.push(t);
            }
        }
        all.retain(|f| !f.triangles.is_empty());
        Ok(all)
    }

    /// Whether a triangle can be part of a facet of a surface, at most `deep` under it
    fn lies_on(&self, t: Triangle, s: Round, deep: f64, slack: f64) -> bool {
        let normal = self.normal(t);
        let row = self.triangle(t);
        let is_beside = row.iter().all(|&p| {
            let gap = s.gap(p);
            let lean = s.turned_out(gap.way).dot(normal);
            gap.off <= slack && gap.off >= -deep && lean >= 0.8 * normal.len()
        });
        let Surface::Torus { axis, .. } = s.surface() else {
            return is_beside;
        };
        // the lid that a round runs into has all its corners on the top line of the round, and a facet has
        // some on both of its sides
        let places = row.map(|p| axis.view(p));
        let first = places[0];
        let is_far = |a: &crate::surface::beside::AxisView| {
            hypot(a.out - first.out, a.along - first.along) > 4.0 * slack
        };
        is_beside && places.iter().any(is_far)
    }
}

impl Net<'_> {
    /// What a claim comes to with whole numbers. `None` for a ball or ring that only comes close to the
    /// patches here and there
    fn found(
        &self,
        claim: &Claim,
        known: &mut Vec<Round>,
        open: &Table<Triangle, bool>,
    ) -> Option<FoundSurface> {
        let Claim { growth, proof } = claim;
        let raw = growth.surface;
        let within = SLACK * self.noise;
        let points = self.points_on(raw, &growth.members, within);
        // two halves of one hole share its axis
        let snap = SnapProof::new(points, raw.surface(), self.noise);
        let old = known
            .iter()
            .find(|k| k.is_like(raw, 100.0 * self.noise) && snap.allows(k.surface()));
        let round = old.copied().unwrap_or_else(|| {
            let snapped = Round::new(snap.snapped(raw.surface()));
            let snapped = snapped.expect("rounder numbers do not change the kind");
            if known.len() < PLANES_MOST {
                known.push(snapped);
            }
            snapped
        });
        // a dent or an egg only touches a ball here and there
        if round.curves_doubly() && !self.holds_inside(growth, within) {
            return None;
        }
        let corners = self.corners_on(raw, &growth.members, within);
        let off = corners.iter().map(|&p| round.off(p)).fold(0.0, f64::max);
        // rounding puts most corners much nearer than the farthest. A ring or a ball that only comes close
        // to another shape has most of them far off
        let is_near = round.scatter(&corners) <= TYPICAL * self.noise;
        Some(FoundSurface {
            surface: round.surface(),
            sureness: if is_near || !round.curves_doubly() {
                proof.sureness
            } else {
                Sureness::Likely
            },
            off,
            sag: growth.sag,
            facets: growth.members.len(),
            around: proof.around,
            across: proof.across,
            triangles: self.triangles_in(&growth.members, open),
        })
    }

    /// Whether most corners inside a claimed patch lie on its surface. Those at its rim can lie on a
    /// facet that something cut
    fn holds_inside(&self, g: &Growth, within: f64) -> bool {
        let own: HashSet<PatchId> = g.members.iter().copied().collect();
        let mut seen: HashSet<PointId> = HashSet::new();
        for h in g
            .members
            .iter()
            .flat_map(|&i| &self.patches[i].triangles)
            .flat_map(|t| t.sides())
        {
            if !own.contains(&self.owner[self.solid.pair()[h].triangle()]) {
                seen.extend([h, h.after()].map(|h| self.solid.corners()[h]));
            }
        }
        let (mut inside, mut on) = (0, 0);
        for &v in g.members.iter().flat_map(|&i| &self.patches[i].points) {
            // a corner of several patches gets in once
            if !seen.insert(v) {
                continue;
            }
            inside += 1;
            if g.surface.off(self.point(v)) <= within {
                on += 1;
            }
        }
        2 * on >= inside
    }
}
