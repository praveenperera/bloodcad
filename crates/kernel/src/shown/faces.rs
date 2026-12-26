//! Every face that the triangles of a file form: round, flat, or curved in a way that has no name

use std::collections::HashSet;
use std::f64::consts::PI;

use super::net::{BAND_SPREAD, FACET_CORNERS, Net, PatchId};
use super::snap::SnapProof;
use super::{PLANES_MOST, SLACK, Sureness};
use crate::budget::{Limit, step};
use crate::faces::root_of;
use crate::ids::{Table, Triangle};
use crate::order::by_key;
use crate::plane::Direction;
use crate::solid::Solid;
use crate::surface::Surface;
use crate::topology::angle_between;
use crate::vector::V3;

/// Triangles that no one recorded a surface for, and the surface that they show
pub(crate) struct ShownFace {
    /// In rising order, at least one
    pub(crate) triangles: Vec<Triangle>,
    pub(crate) surface: Surface,
}

/// Fewer facets in a row than this are flat faces, and more of them are a curve
const CURVED_LEAST: usize = 4;

/// Facets that are narrower, or lie nearer to the plane of another one, than this many times the
/// rounding of the file do not count
const FACET_LEAST: f64 = 20.0;

/// Rounding at both sides of a facet moves one side against the other by at most this many times the
/// rounding of a point, with some room
const ROUNDING_TILT: f64 = 4.0;

impl Solid {
    /// Every face that the unknown triangles form: the round ones that are sure, the flat ones, and as
    /// `Unknown` those that curve in a way that nobody can name
    pub(crate) fn surfaces_shown(&self, noise: f64) -> Result<Vec<ShownFace>, Limit> {
        let mut out = Vec::new();
        let mut open: Table<Triangle, bool> =
            self.triangles().map(|t| self.is_unknown(t)).collect();
        for f in self.shapes_in(noise)? {
            if f.sureness != Sureness::Sure {
                continue;
            }
            for &t in &f.triangles {
                open[t] = false;
            }
            out.push(ShownFace {
                triangles: f.triangles,
                surface: f.surface,
            });
        }
        if !open.iter().any(|&o| o) {
            return Ok(out);
        }
        let net = Net::new(self, noise, 2.5 * noise)?;
        net.take_crests(&mut out, &mut open);
        // on a rough file a patch can hold triangles of a known face too
        let free = net.patches.map(|p| p.triangles.iter().any(|&t| open[t]));
        let curved = net.curved_groups(&free)?;
        let mut members: Table<PatchId, Vec<PatchId>> =
            Table::filled(net.patches.len(), Vec::new());
        for (i, home) in curved.numbered() {
            if let Some(home) = *home {
                members[home].push(i);
            }
        }
        let is_flat = |x: &Surface| matches!(x, Surface::Flat { .. });
        let known = self.faces().surfaces.iter().copied().filter(is_flat);
        let mut planes: Vec<Surface> = known.take(PLANES_MOST).collect();
        // the largest flat face gives its plane to the others that lie in it
        for i in net.largest_first(&free) {
            step(planes.len())?;
            let (triangles, surface) = match curved[i] {
                None => (net.triangles_in(&[i], &open), net.plane_of(i, &mut planes)),
                Some(home) if home == i => (
                    net.triangles_in(&members[i], &open),
                    self.unknown_like(&net.patches[i].triangles),
                ),
                Some(_) => continue,
            };
            out.push(ShownFace { triangles, surface });
        }
        Ok(out)
    }

    /// The pieces of some triangles that hang together, in the order of their first triangle
    pub(crate) fn pieces_of(&self, triangles: &[Triangle]) -> Vec<Vec<Triangle>> {
        let mut left: HashSet<Triangle> = triangles.iter().copied().collect();
        let mut out = Vec::new();
        for &seed in triangles {
            if !left.remove(&seed) {
                continue;
            }
            let mut piece = vec![seed];
            let mut next = 0;
            while let Some(&t) = piece.get(next) {
                next += 1;
                let beside = t.sides().map(|h| self.pair()[h].triangle());
                piece.extend(beside.into_iter().filter(|other| left.remove(other)));
            }
            piece.sort_unstable();
            out.push(piece);
        }
        out
    }

    /// How far neighbors turn inside of one face that nobody recorded, in degrees
    fn unknown_turn(&self, triangles: &[Triangle]) -> f64 {
        match self.unknown_like(triangles) {
            Surface::Unknown { degrees, .. } => degrees,
            _ => 0.0,
        }
    }

    /// What is known about the file of some triangles that nobody recorded, for a face that they make
    fn unknown_like(&self, triangles: &[Triangle]) -> Surface {
        let faces = self.faces();
        let file = triangles.iter().find_map(|&t| {
            let surface = faces.surfaces[faces.of[t]];
            let Surface::Unknown {
                degrees, within, ..
            } = surface
            else {
                return None;
            };
            Some(Surface::Unknown {
                degrees,
                within,
                flat: false,
            })
        });
        file.unwrap_or(Surface::Free)
    }
}

impl Net<'_> {
    /// Some patches, the largest first
    fn largest_first(&self, free: &Table<PatchId, bool>) -> impl Iterator<Item = PatchId> + use<> {
        let all = self.patches.numbered().filter(|&(i, _)| free[i]);
        let mut order: Vec<(f64, PatchId)> = all.map(|(i, p)| (-p.area, i)).collect();
        order.sort_by(by_key);
        order.into_iter().map(|(_, i)| i)
    }

    /// Gives a ring the flat strip that runs all around on its top or bottom, where one of its facets
    /// happens to lie level
    ///
    /// Such a strip is one patch with many corners, which looks like a drawn face to the search. The lid
    /// that a round runs into and a wide cut are drawn faces
    fn take_crests(&self, out: &mut [ShownFace], open: &mut Table<Triangle, bool>) {
        let mut owner: Table<Triangle, Option<usize>> = Table::filled(open.len(), None);
        for (i, f) in out.iter().enumerate() {
            if let Surface::Torus { .. } = f.surface {
                for &t in &f.triangles {
                    owner[t] = Some(i);
                }
            }
        }
        for (id, p) in self.patches.numbered() {
            if p.points.len() <= FACET_CORNERS || !p.triangles.iter().all(|&t| open[t]) {
                continue;
            }
            let Some(crest) = self.crest_beside(id, out, &owner) else {
                continue;
            };
            for &t in &p.triangles {
                open[t] = false;
            }
            let taker = &mut out[crest].triangles;
            taker.extend(&p.triangles);
            taker.sort_unstable();
        }
    }

    /// The ring that a patch is the crest of, as a place in `rings`
    fn crest_beside(
        &self,
        id: PatchId,
        rings: &[ShownFace],
        owner: &Table<Triangle, Option<usize>>,
    ) -> Option<usize> {
        let p = &self.patches[id];
        let mut ring: Option<usize> = None;
        let mut turn = f64::INFINITY;
        for h in p.triangles.iter().flat_map(|t| t.sides()) {
            let other = self.solid.pair()[h].triangle();
            if self.owner[other] == id {
                continue;
            }
            let i = owner[other]?;
            let own = angle_between(self.solid.normal(other), p.normal);
            let is_same = |r: usize| rings[i].surface.is_flush_with(rings[r].surface);
            if !ring.is_none_or(is_same) || own > self.turn {
                return None;
            }
            ring = Some(i);
            turn = turn.min(own);
        }
        let ring = ring?;
        let surface = rings[ring].surface;
        let Surface::Torus {
            axis,
            ring_radius,
            tube_radius,
            ..
        } = surface
        else {
            return None;
        };
        // a facet turns as much to the next ones as it is wide, and a cut is wider
        let (mut inner, mut outer) = (0f64, 0f64);
        for corner in self.corners(id) {
            let side = (axis.view(corner).out - ring_radius) / tube_radius;
            inner = inner.max(-side);
            outer = outer.max(side);
        }
        let is_facet = inner.min(outer) >= 0.25 * turn && inner.max(outer) <= 0.75 * turn;
        let is_on = |p: V3| {
            let gap = surface.round_gap(p);
            gap.is_some_and(|gap| gap.off.abs() <= SLACK * self.noise)
        };
        (is_facet && self.corners(id).all(is_on)).then_some(ring)
    }

    /// Free patches side by side that rounding alone can have tilted against the first one, which is the
    /// largest
    ///
    /// It can break a flat side into several, and a very fine curve has many facets in each of its steps
    fn flat_parts(&self, free: &Table<PatchId, bool>) -> Result<Vec<Vec<PatchId>>, Limit> {
        let mut left = free.clone();
        let mut out = Vec::new();
        for seed in self.largest_first(free) {
            if !left[seed] {
                continue;
            }
            left[seed] = false;
            let p = &self.patches[seed];
            let is_level = |i: PatchId| {
                // a facet of a curve leans more than its own rounding tells
                let lean = angle_between(self.patches[i].normal, p.normal);
                lean * self.patches[i].thickness() <= ROUNDING_TILT * self.noise
                    && self.corners(i).all(|corner| {
                        (corner - p.middle).dot(p.normal).abs() <= FACET_LEAST * self.noise
                    })
            };
            let mut part = vec![seed];
            let mut next = 0;
            while let Some(&at) = part.get(next) {
                next += 1;
                step(self.around[at].len())?;
                for (_, _, i) in self.beyond(at) {
                    if left[i] && is_level(i) {
                        left[i] = false;
                        part.push(i);
                    }
                }
            }
            out.push(part);
        }
        Ok(out)
    }

    /// The group of each free patch that is a facet of an unknown curve, named by its largest patch
    fn curved_groups(
        &self,
        free: &Table<PatchId, bool>,
    ) -> Result<Table<PatchId, Option<PatchId>>, Limit> {
        let mut parent: Table<PatchId, PatchId> = self.patches.ids().collect();
        // how many steps of a curve each group has
        let mut steps: Table<PatchId, usize> = Table::filled(self.patches.len(), 0);
        for part in self.flat_parts(free)? {
            let side = part[0];
            let mut area = 0.0;
            for i in part {
                parent[i] = side;
                area += self.patches[i].area;
            }
            // rounding turns a sliver any way, so slivers beside a flat side make no curve of it
            let long = self.patches[side].bounds.size().len();
            if area >= FACET_LEAST * self.noise * long {
                steps[side] = 1;
            }
        }
        // a piece of a broken side is as broad as the side
        let side_of = parent.clone();
        for b in &self.bends {
            step(1)?;
            if !free[b.a] || !free[b.b] {
                continue;
            }
            // a turn of exactly the limit comes out a little more after rounding in a file
            let limit = |i: PatchId| self.solid.unknown_turn(&self.patches[i].triangles);
            let most = limit(b.a).min(limit(b.b)) + 0.01;
            if b.turn * 180.0 / PI > most {
                continue;
            }
            let one = self.breadth(side_of[b.a], b);
            let two = self.breadth(side_of[b.b], b);
            if one.max(two) > BAND_SPREAD * one.min(two) {
                continue;
            }
            let (x, y) = (root_of(&parent, b.a), root_of(&parent, b.b));
            if x == y {
                continue;
            }
            // the larger group keeps its name, so that the paths to it stay short
            let (up, down) = if steps[x] >= steps[y] { (x, y) } else { (y, x) };
            parent[down] = up;
            steps[up] += steps[down];
        }
        let mut largest: Table<PatchId, Option<PatchId>> = Table::filled(parent.len(), None);
        for i in self.patches.ids().filter(|&i| free[i]) {
            let root = root_of(&parent, i);
            let is_larger = |old: PatchId| self.patches[i].area > self.patches[old].area;
            if steps[root] >= CURVED_LEAST && largest[root].is_none_or(is_larger) {
                largest[root] = Some(i);
            }
        }
        let home = |i: PatchId| largest[root_of(&parent, i)].filter(|_| free[i]);
        Ok(self.patches.ids().map(home).collect())
    }

    /// The plane of a patch, or an earlier one that it lies in
    fn plane_of(&self, i: PatchId, planes: &mut Vec<Surface>) -> Surface {
        let p = &self.patches[i];
        let is_level = |old: &&Surface| {
            let Surface::Flat { through, outward } = **old else {
                return false;
            };
            let out = outward.vector();
            let is_on = |x: V3| (x - through).dot(out).abs() <= SLACK * self.noise;
            out.dot(p.normal) >= 0.99 && self.corners(i).all(is_on)
        };
        if let Some(&old) = planes.iter().find(is_level) {
            return old;
        }
        let raw = Surface::Flat {
            through: p.middle,
            outward: Direction::of_unit(p.normal),
        };
        let found = SnapProof::new(self.corners(i).collect(), raw, self.noise).snapped(raw);
        if planes.len() < PLANES_MOST {
            planes.push(found);
        }
        found
    }
}
