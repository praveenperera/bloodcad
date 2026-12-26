//! Cuts loose triangles along a plane, and closes the cut with a flat face

use std::collections::HashMap;

use crate::bounds::Bounds;
use crate::ids::{PointId, Side, Table, Triangle};
use crate::order::by_key;
use crate::plane::Plane;
use crate::solid::Solid;
use crate::vector::{ORIGIN, V3};

use super::bench::{Bench, Origin};
use super::error::{RepairError, RepairErrorKind};
use crate::mesh::alike::{Patch, Patches};
use crate::mesh::edges::{EdgeKey, Edges};

/// Points closer to the cut than this move onto it, in mm. Slivers thinner than that do not survive a
/// file
const CUT_SNAP: f64 = 1e-3;

/// A way around the cut face
struct CutLoop {
    ids: Vec<PointId>,
    /// How many stretches of it bridge a hole that the cut went through
    bridges: usize,
    /// Above 0 when it runs counterclockwise, seen from below the cut
    area: f64,
    bounds: Bounds,
}

/// What lies inside of a way around the cut
#[derive(Clone, Copy)]
enum CutRole {
    /// Material, also inside of another body that runs into this one. The face looks up for a body
    /// that is inside out
    Material { up: bool },
    /// The hollow of the outline with this number
    Hollow { of: usize },
}

impl Plane {
    /// How far a point lies in front of the plane
    pub(super) fn height_of(self, p: V3) -> f64 {
        (p - self.origin()).dot(self.normal().vector())
    }
}

impl Bench {
    /// Drops pieces that lie below the plane as a whole, whatever is wrong with them
    pub(super) fn drop_below(&mut self, at: Plane) -> Result<(), RepairError> {
        let height = self.points.map(|&p| at.height_of(p));
        let used = || self.triangles.iter().flatten().map(|&p| height[p]);
        if !used().any(|h| h < -CUT_SNAP) {
            return Err(RepairErrorKind::Missed.at(at.origin()));
        }
        if !used().any(|h| h > CUT_SNAP) {
            return Err(RepairErrorKind::Nothing.at(at.origin()));
        }
        let edges = Edges::of(&self.triangles);
        let patches = Patches::of(&self.triangles, &edges);
        let piece = patches.pieces(&edges);
        let mut reaches: Table<Patch, bool> = Table::filled(piece.len(), false);
        for (t, ids) in self.triangles.numbered() {
            if ids.iter().any(|&p| height[p] > CUT_SNAP) {
                reaches[piece[patches.of[t]]] = true;
            }
        }
        self.keep(&patches.of.map(|&p| reaches[piece[p]]));
        Ok(())
    }

    /// Keeps what lies in front of the plane, and closes the cut
    ///
    /// The triangles of each surface have to face alike. A hole across the plane is bridged there
    /// with a straight line, so what is left of it is a hole of its own. Returns how many holes that
    /// were
    pub(super) fn cut_flat(&mut self, at: Plane) -> Result<usize, RepairError> {
        let normal = at.normal().vector();
        let mut height = self.points.map(|&p| at.height_of(p));
        for (p, h) in height.iter_mut().enumerate() {
            if h.abs() <= CUT_SNAP {
                let p = <PointId as crate::ids::Id>::new(p);
                self.points[p] = self.points[p] - normal * *h;
                *h = 0.0;
            }
        }
        if !self.triangles.iter().flatten().any(|&p| height[p] > 0.0) {
            return Err(RepairErrorKind::Nothing.at(at.origin()));
        }
        let mut triangles: Table<Triangle, [PointId; 3]> = Table::new();
        let mut origin: Table<Triangle, Origin> = Table::new();
        let mut made: HashMap<EdgeKey, PointId> = HashMap::new();
        for (t, ids) in self.triangles.numbered() {
            // one that lies in the plane becomes a part of the cut face
            if !ids.iter().any(|&i| height[i] > 0.0) {
                continue;
            }
            let mut left: Vec<PointId> = Vec::with_capacity(4);
            for k in 0..3 {
                let (i, j) = (ids[k], ids[(k + 1) % 3]);
                if height[i] >= 0.0 {
                    left.push(i);
                }
                let is_passed =
                    height[i] > 0.0 && height[j] < 0.0 || height[i] < 0.0 && height[j] > 0.0;
                if !is_passed {
                    continue;
                }
                // the same point for both triangles at an edge
                let [low, high] = if i < j { [i, j] } else { [j, i] };
                let p = *made.entry([low, high]).or_insert_with(|| {
                    let share = height[low] / (height[low] - height[high]);
                    let (a, b) = (self.points[low], self.points[high]);
                    let p = a + (b - a) * share;
                    height.push(0.0);
                    self.points.push(p - normal * at.height_of(p))
                });
                left.push(p);
            }
            // of the two ways to divide four corners, the shorter one
            let across = |i: usize, k: usize| (self.points[left[i]] - self.points[left[k]]).len();
            let first = usize::from(left.len() == 4 && across(1, 3) < across(0, 2));
            for k in 2..left.len() {
                triangles.push([
                    left[first],
                    left[first + k - 1],
                    left[(first + k) % left.len()],
                ]);
                origin.push(self.origin[t]);
            }
        }
        (self.triangles, self.origin) = (triangles, origin);
        self.close_cut(&height, normal * -1.0)
    }

    /// The ways around the cut face, which looks along `out`, the largest first
    fn cut_loops(
        &self,
        height: &Table<PointId, f64>,
        out: V3,
    ) -> Result<Vec<CutLoop>, RepairError> {
        let mut loops = Vec::new();
        for rim in self.hole_rims()? {
            let mut on = Vec::new();
            let (mut sides, mut bridges) = (0, 0);
            for (i, &p) in rim.ids.iter().enumerate() {
                if height[p] != 0.0 {
                    continue;
                }
                on.push(p);
                if height[rim.ids[(i + 1) % rim.ids.len()]] == 0.0 {
                    sides += 1;
                } else {
                    bridges += 1;
                }
            }
            // a hole above the cut may touch it with a corner
            if sides == 0 || on.len() < 3 {
                continue;
            }
            let area = self.loop_area(&on, out);
            let bounds = Bounds::of(on.iter().map(|&i| &self.points[i]));
            let ids = on;
            loops.push((
                -area.abs(),
                CutLoop {
                    ids,
                    bridges,
                    area,
                    bounds,
                },
            ));
        }
        // equal ones keep their order
        loops.sort_by(|a, b| by_key(&(a.0, ()), &(b.0, ())));
        Ok(loops.into_iter().map(|(_, l)| l).collect())
    }

    /// What lies inside of each way around the cut. They have to come with the largest first
    ///
    /// Next to the void a way starts a body, whichever way that one faces. Inside of the body one that
    /// runs the other way is a hollow
    fn cut_roles(&self, loops: &[CutLoop], out: V3) -> Vec<CutRole> {
        let mut roles: Vec<CutRole> = Vec::with_capacity(loops.len());
        for (i, mine) in loops.iter().enumerate() {
            let up = mine.area < 0.0;
            // the smallest one around it decides
            let around = loops[..i].iter().enumerate().rev().find(|(_, l)| {
                l.area.abs() > mine.area.abs()
                    && l.bounds.holds(mine.bounds)
                    && self.rim_surrounds(&l.ids, out, &mine.ids)
            });
            roles.push(match around.map(|(k, _)| (k, roles[k])) {
                Some((of, CutRole::Material { up: other })) if other != up => {
                    CutRole::Hollow { of }
                }
                _ => CutRole::Material { up },
            });
        }
        roles
    }

    /// Covers the cut face, which looks along `out`, and returns how many holes the cut went through
    fn close_cut(&mut self, height: &Table<PointId, f64>, out: V3) -> Result<usize, RepairError> {
        let loops = self.cut_loops(height, out)?;
        let roles = self.cut_roles(&loops, out);
        // an outline comes before its hollows
        let mut faces: Vec<Vec<&[PointId]>> = vec![Vec::new(); loops.len()];
        for (i, l) in loops.iter().enumerate() {
            if l.area != 0.0 {
                let home = match roles[i] {
                    CutRole::Hollow { of } => of,
                    CutRole::Material { .. } => i,
                };
                faces[home].push(&l.ids);
            }
        }
        for (role, face) in roles.iter().zip(&faces) {
            if let CutRole::Material { up } = role
                && !face.is_empty()
            {
                self.cover_flat(face, if *up { out * -1.0 } else { out })?;
            }
        }
        Ok(loops.iter().map(|l| l.bridges).sum())
    }

    /// The area inside of points around a face that looks along `out`, below 0 for the way around a
    /// hollow
    fn loop_area(&self, ids: &[PointId], out: V3) -> f64 {
        let o = self.points[ids[0]];
        let next = ids.iter().cycle().skip(1);
        let twice = ids.iter().zip(next).fold(ORIGIN, |sum, (&p, &q)| {
            sum + (self.points[p] - o).cross(self.points[q] - o)
        });
        twice.dot(out) / 2.0
    }
}

impl Solid {
    /// The area of the faces in the plane of a cut
    pub(super) fn area_on(&self, at: Plane) -> f64 {
        // the cut left no other corner this close
        let is_on = |p: V3| at.height_of(p).abs() <= CUT_SNAP / 2.0;
        self.triangles()
            .filter(|&t| {
                t.sides()
                    .into_iter()
                    .map(|h: Side| self.corner(h))
                    .all(is_on)
            })
            .fold(0.0, |sum, t| sum + self.normal(t).len() / 2.0)
    }
}
