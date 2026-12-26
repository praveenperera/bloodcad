//! The flat pieces of a surface from a file, and how they meet

use std::f64::consts::PI;

use super::ROUGH;
use super::patches::FlatPatches;
use crate::bounds::Bounds;
use crate::budget::{Limit, step};
use crate::ids::{Id as _, PointId};
use crate::ids::{Table, Triangle, id};
use crate::solid::Solid;
use crate::surface::Surface;
use crate::topology::angle_between;
use crate::vector::{ORIGIN, V3};

id! {
    /// A patch of a [`Net`]
    PatchId
}
id! {
    /// A bend of a [`Net`]
    BendId
}

/// A flat piece of a surface: one facet, or a whole flat wall
pub(super) struct Patch {
    /// In rising order, at least one
    pub(super) triangles: Vec<Triangle>,
    /// Its corner points, each once
    pub(super) points: Vec<PointId>,
    pub(super) normal: V3,
    /// The mean of its corners
    pub(super) middle: V3,
    pub(super) area: f64,
    pub(super) bounds: Bounds,
}

impl Patch {
    /// How wide a long patch is, in mm
    pub(super) fn thickness(&self) -> f64 {
        self.area / self.bounds.size().len().max(1e-12)
    }
}

/// The line along which two patches meet
#[derive(Clone, Copy)]
pub(super) struct Bend {
    /// The patch with the lower number
    pub(super) a: PatchId,
    pub(super) b: PatchId,
    /// The angle between the two, in radians
    pub(super) turn: f64,
    pub(super) convex: bool,
    pub(super) from: V3,
    pub(super) to: V3,
}

impl Bend {
    pub(super) fn other(&self, patch: PatchId) -> PatchId {
        if self.a == patch { self.b } else { self.a }
    }

    /// The end that is farther from `p`
    pub(super) fn far_from(&self, p: V3) -> V3 {
        if (self.from - p).len() > (self.to - p).len() {
            self.from
        } else {
            self.to
        }
    }

    /// Whether they have an end in common
    pub(super) fn touches(&self, other: &Self) -> bool {
        let ends = [other.from, other.to];
        ends.contains(&self.from) || ends.contains(&self.to)
    }

    pub(super) fn len(&self) -> f64 {
        (self.to - self.from).len()
    }

    pub(super) fn way(&self) -> V3 {
        (self.to - self.from).unit()
    }

    /// Makes it reach another piece of the same line. Its farthest ends count
    fn stretch_to(&mut self, from: V3, to: V3) {
        let way = if self.len() > (to - from).len() {
            self.way()
        } else {
            (to - from).unit()
        };
        for p in [from, to] {
            let runs_along = (self.to - self.from).dot(way) > 0.0;
            let (past_from, past_to) = ((p - self.from).dot(way), (p - self.to).dot(way));
            if past_from < 0.0 && past_to < 0.0 {
                if runs_along {
                    self.from = p;
                } else {
                    self.to = p;
                }
            } else if past_from > 0.0 && past_to > 0.0 {
                if runs_along {
                    self.to = p;
                } else {
                    self.from = p;
                }
            }
        }
    }
}

/// The patches of a file and how they meet
pub(super) struct Net<'s> {
    pub(super) solid: &'s Solid,
    pub(super) patches: Table<PatchId, Patch>,
    pub(super) bends: Table<BendId, Bend>,
    /// The bends of each patch
    pub(super) around: Table<PatchId, Vec<BendId>>,
    /// The patch of each triangle
    pub(super) owner: Table<Triangle, PatchId>,
    /// How many patches have each point as a corner
    pub(super) meeting: Table<PointId, usize>,
    /// How far rounding may have moved a point, in mm
    pub(super) noise: f64,
    /// Patches that turn by more than this meet at an edge, in radians
    pub(super) turn: f64,
    /// Facets of at most this angle are fine enough for a round thing that somebody drew, in radians
    pub(super) fine: f64,
}

/// The least angle for an edge, in radians. Sides of a circle with 9 sides still turn less
const LEAST_EDGE: f64 = 0.72;

/// Facets of a circle with 16 sides and more are fine, in radians
const FINE: f64 = 0.42;

/// Facets of one smooth face differ in breadth by up to this factor
pub(super) const BAND_SPREAD: f64 = 4.0;

/// A patch with more corners than this is a flat face and no facet
pub(super) const FACET_CORNERS: usize = 12;

impl<'s> Net<'s> {
    /// `flat` is how far the triangles of one patch may lie from its plane, in mm
    ///
    /// Known faces are part of it, since a round one ends at them
    pub(super) fn new(solid: &'s Solid, noise: f64, flat: f64) -> Result<Self, Limit> {
        let FlatPatches { pieces, owner } = solid.flat_patches(flat)?;
        let mut patches: Table<PatchId, Patch> = Table::with_capacity(pieces.len());
        let mut seen: Table<PointId, Option<PatchId>> = Table::filled(solid.points().len(), None);
        let mut meeting: Table<PointId, usize> = Table::filled(solid.points().len(), 0);
        for (i, piece) in pieces.into_vec().into_iter().enumerate() {
            step(piece.triangles.len())?;
            let i = PatchId::new(i);
            let mut points = Vec::new();
            let mut middle = ORIGIN;
            for v in piece.triangles.iter().flat_map(|t| t.sides()) {
                let v = solid.corners()[v];
                if seen[v] == Some(i) {
                    continue;
                }
                seen[v] = Some(i);
                points.push(v);
                meeting[v] += 1;
                middle = middle + solid.points()[v];
            }
            let middle = middle * (1.0 / points.len() as f64);
            patches.push(Patch {
                triangles: piece.triangles,
                points,
                normal: piece.normal,
                middle,
                area: piece.area,
                bounds: piece.bounds,
            });
        }
        // whoever sets a wide angle says that the file is coarse
        let wide = solid.faces().surfaces_iter().fold(0f64, |wide, x| match x {
            Surface::Unknown { degrees, .. } => wide.max((degrees + 0.01) * PI / 180.0),
            _ => wide,
        });
        let mut net = Self {
            solid,
            around: Table::filled(patches.len(), Vec::new()),
            patches,
            bends: Table::new(),
            owner,
            meeting,
            noise,
            turn: LEAST_EDGE.max(wide),
            fine: FINE.max(wide),
        };
        net.bend()?;
        Ok(net)
    }

    /// Finds the bends between the patches
    fn bend(&mut self) -> Result<(), Limit> {
        let s = self.solid;
        for (h, &pair) in s.pair().numbered() {
            let (a, b) = (self.owner[h.triangle()], self.owner[pair.triangle()]);
            if a >= b {
                continue;
            }
            let (from, to) = (s.corner(h), s.corner(h.after()));
            step(self.around[a].len().min(self.around[b].len()))?;
            if let Some(k) = self.bend_between(a, b) {
                self.bends[k].stretch_to(from, to);
                continue;
            }
            let (one, two) = (self.patches[a].normal, self.patches[b].normal);
            let k = self.bends.push(Bend {
                a,
                b,
                turn: angle_between(one, two),
                // the edge runs around patch `a` with its material on the left
                convex: one.cross(two).dot(to - from) > 0.0,
                from,
                to,
            });
            self.around[a].push(k);
            self.around[b].push(k);
        }
        Ok(())
    }

    /// The bend where two patches meet
    pub(super) fn bend_between(&self, a: PatchId, b: PatchId) -> Option<BendId> {
        let (a, b) = (a.min(b), a.max(b));
        let (one, two) = (&self.around[a], &self.around[b]);
        // a wide face has very many, and its neighbors have few
        let shorter = if one.len() <= two.len() { one } else { two };
        let is_theirs = |k: &BendId| self.bends[*k].a == a && self.bends[*k].b == b;
        shorter.iter().copied().find(is_theirs)
    }

    /// Whether decimals were cut off, so that rounding can be as large as the facets of a small hole
    /// are deep
    pub(super) fn is_rough(&self) -> bool {
        self.noise > ROUGH
    }

    pub(super) fn point(&self, v: PointId) -> V3 {
        self.solid.points()[v]
    }

    /// The corners of a patch
    pub(super) fn corners(&self, i: PatchId) -> impl Iterator<Item = V3> + '_ {
        self.patches[i].points.iter().map(|&v| self.point(v))
    }

    /// The bends of a patch, each with the patch behind it
    pub(super) fn beyond(&self, i: PatchId) -> impl Iterator<Item = (BendId, &Bend, PatchId)> {
        self.around[i].iter().map(move |&k| {
            let bend = &self.bends[k];
            (k, bend, bend.other(i))
        })
    }

    /// How far a patch reaches from a bend at a right angle to it
    pub(super) fn breadth(&self, i: PatchId, bend: &Bend) -> f64 {
        let p = &self.patches[i];
        let across = p.normal.cross(bend.way());
        if p.points.len() > 200 {
            // only used to tell a wide face from a narrow facet, so the box around it is close enough
            let d = p.bounds.size();
            return across.x.abs() * d.x + across.y.abs() * d.y + across.z.abs() * d.z;
        }
        let gap = |p: V3| (p - bend.from).dot(across).abs();
        self.corners(i).map(gap).fold(0.0, f64::max)
    }

    /// Whether two patches at a bend are about equally broad, as the facets of one face are
    pub(super) fn is_even(&self, bend: &Bend, [a, b]: [PatchId; 2]) -> bool {
        let (one, two) = (self.breadth(a, bend), self.breadth(b, bend));
        one.max(two) <= BAND_SPREAD * one.min(two)
    }

    /// The `open` triangles of some patches, in rising order
    pub(super) fn triangles_in(
        &self,
        members: &[PatchId],
        open: &Table<Triangle, bool>,
    ) -> Vec<Triangle> {
        let all = members.iter().flat_map(|&i| &self.patches[i].triangles);
        let mut out: Vec<Triangle> = all.copied().filter(|&t| open[t]).collect();
        out.sort_unstable();
        out
    }
}
