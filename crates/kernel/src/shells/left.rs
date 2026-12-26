//! Which narrow parts of a layer a grid left out

use crate::error::ShapeError;
use crate::field::Field;
use crate::field::error::{FieldError, FieldErrorKind, ThinSpot};
use crate::ids::{Table, Triangle};
use crate::shells::level::{Foot, Look, Search};
use crate::shells::reach::WallReach;
use crate::shells::room::OldSolid;
use crate::solid::Solid;
use crate::threads::map_all;
use crate::vector::{ORIGIN, V3, v3};
use crate::winding::Surrounding;

/// A narrow opening that a grid closes is refused if its middle is farther than this from the
/// walls, in cells
const LEAST_OPENING: f64 = 0.25;
/// Parts that are missing count from this distance to the new faces on, in cells
pub(super) const LEAST_MISSING: f64 = 1.0;
/// How far a missing place is on its side of the end of the layer, in cells. Two layers that meet
/// in a plane leave a sheet without thickness between them, and that is not missing
const CLEARLY: f64 = 0.002;
/// From how many of the farthest missing places to look for one still farther off
const FARTHEST_MISSING: usize = 16;
/// Farther than any place in reach, squared
const ANYWHERE: f64 = 1e18;

/// On which side of the end of a layer a place is
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Place {
    InLayer,
    Beyond,
}

/// A place that the new faces put on the wrong side
#[derive(Clone, Copy, Debug)]
struct Missing {
    at: V3,
    is: Place,
    /// How far it is from them
    gap: f64,
}

/// The surfaces on both sides of a layer
#[derive(Clone, Copy)]
pub(super) struct Faces<'a> {
    /// The surface from before
    pub(super) old: &'a Surrounding,
    /// The one on the far side of the layer
    pub(super) far: &'a Surrounding,
}

/// The 27 places around one, and that itself, up to `step` away along each axis
fn around(p: V3, step: f64) -> impl Iterator<Item = V3> {
    (0..27).map(move |k| {
        let [x, y, z] = [k % 3, k / 3 % 3, k / 9].map(|n| f64::from(n) - 1.0);
        p + v3(x, y, z) * step
    })
}

impl WallReach {
    /// How far the farthest missing place is from the new faces, or 0 if there is none. That can be
    /// a place beyond the layer that the grid closed, or one in the layer that it left open
    ///
    /// `built` is the field that the far surface came from. `wanted` are the distances to the end of
    /// the layer, and `closed` places at which the hollow should open
    pub(super) fn left_out(
        &self,
        built: &Field,
        wanted: &[f32],
        solid: &OldSolid<'_>,
        faces: Faces<'_>,
        closed: &[V3],
    ) -> Result<f64, ShapeError> {
        let grid = built.grid();
        let cell = grid.cell;
        let [row, deep, high] = grid.count;
        let rows: Vec<usize> = (0..deep * high).collect();
        // the farthest missing place near the samples of each row
        let found = map_all(&rows, |&r| {
            let mut search = Search::default();
            let mut farthest: Option<Missing> = None;
            for (x, p) in grid.row(r).enumerate() {
                let i = r * row + x;
                let off_solid = f64::from(solid.values[i]) * self.side.sign();
                if off_solid <= 0.0 {
                    continue;
                }
                // below zero where the sample is on the wrong side, and else how close it is to the
                // other one
                let wanted = f64::from(wanted[i]);
                let (is, value) = if (built.values()[i] < 0.0) == self.is_outside() {
                    (Place::Beyond, wanted)
                } else {
                    (Place::InLayer, -wanted)
                };
                // the hollow opens close to the old surface
                if value > cell || is == Place::Beyond && off_solid < cell {
                    continue;
                }
                let known = farthest.map_or(0.5 * LEAST_MISSING * cell, |m| m.gap);
                let near = known.max(value.max(0.2 * cell) + 0.3 * cell);
                if faces.far.nearest2(p, near * near, &mut search.nodes) < near * near {
                    continue;
                }
                // a sharp tip can lie between the samples
                for beside in around(p, cell / 3.0) {
                    let Some(at) = self.place_across(beside, is, cell, &mut search) else {
                        continue;
                    };
                    let gap = faces.far.nearest2(at, ANYWHERE, &mut search.nodes).sqrt();
                    let known = farthest.map_or(0.5 * LEAST_MISSING * cell, |m| m.gap);
                    if gap > known && self.is_missing(at, is, faces, &mut search) {
                        farthest = Some(Missing { at, is, gap });
                    }
                }
            }
            farthest
        })?;
        let mut found: Vec<Missing> = found.into_iter().flatten().collect();
        found.sort_by(|a, b| b.gap.total_cmp(&a.gap));
        let mut search = Search::default();
        let mut most: f64 = 0.0;
        for m in found.into_iter().take(FARTHEST_MISSING) {
            let gap = self.farthest_missing(m, faces, cell, &mut search);
            if gap > LEAST_MISSING * cell {
                most = most.max(gap);
            }
        }
        for &p in closed {
            let gap2 = faces.far.nearest2(p, ANYWHERE, &mut search.nodes);
            most = most.max(gap2.sqrt());
        }
        Ok(most)
    }

    /// How far from the new faces a missing part gets, on the way from one place in it to its end
    fn farthest_missing(
        &self,
        from: Missing,
        faces: Faces<'_>,
        cell: f64,
        search: &mut Search,
    ) -> f64 {
        let Missing { mut at, is, .. } = from;
        let mut gap = faces.far.nearest2(at, ANYWHERE, &mut search.nodes).sqrt();
        let mut step = 0.5 * cell;
        while step > 0.1 * cell {
            let mut best = at;
            for beside in around(at, step) {
                let Some(q) = self.place_across(beside, is, step, search) else {
                    continue;
                };
                let there = faces.far.nearest2(q, ANYWHERE, &mut search.nodes).sqrt();
                if there > gap + 0.05 * step && self.is_missing(q, is, faces, search) {
                    gap = there;
                    best = q;
                }
            }
            if (best - at).len() == 0.0 {
                step /= 2.0;
            }
            at = best;
        }
        gap
    }

    /// Whether the new faces put a place on the other side of the end of the layer
    pub(super) fn is_missing(
        &self,
        p: V3,
        is: Place,
        faces: Faces<'_>,
        search: &mut Search,
    ) -> bool {
        // beyond an open face everything outside looks like a part of the hollow
        if faces.old.encloses(p, &mut search.stack) == self.is_outside() {
            return false;
        }
        // the layer lies inside of new faces on the outside, and around those of a hollow
        let built = if faces.far.encloses(p, &mut search.stack) == self.is_outside() {
            Place::InLayer
        } else {
            Place::Beyond
        };
        built != is
    }

    /// A place on this side of the end of the layer that is about a cell from another place at most,
    /// if there is one
    fn place_across(&self, p: V3, is: Place, cell: f64, search: &mut Search) -> Option<V3> {
        let mut at = p;
        for _ in 0..4 {
            let level = self.level(at, Look::plain(cell), search);
            let is_there = match is {
                Place::InLayer => level > CLEARLY * cell,
                Place::Beyond => level < -CLEARLY * cell,
            };
            if is_there {
                return Some(at);
            }
            if level.abs() >= cell {
                return None;
            }
            // straight away from the nearest face, or towards it
            let (_, on) = self.nearest(at, ANYWHERE, search)?;
            let up = at - Foot::of(at, self.triangle(on)).at;
            if up.len() < 1e-9 {
                return None;
            }
            let past = match is {
                Place::InLayer => -0.01,
                Place::Beyond => 0.01,
            };
            at = at + up.unit() * (level + past * cell);
        }
        None
    }

    /// A place in the middle of each open face at which the hollow does not open. Fails if a grid is
    /// what closed it
    ///
    /// A face can also be so narrow that the walls beside it close it. That is no fault of the grid
    pub(super) fn closed_openings(
        &self,
        s: &Solid,
        kept: &Table<Triangle, bool>,
        room: &Field,
    ) -> Result<Vec<V3>, FieldError> {
        let cell = room.grid().cell;
        let mut seen = kept.clone();
        let mut search = Search::default();
        let mut closed = Vec::new();
        for first in s.triangles() {
            if seen[first] {
                continue;
            }
            seen[first] = true;
            let mut work = vec![first];
            let (mut deepest, mut at, mut opens) = (0.0, ORIGIN, false);
            while let Some(t) = work.pop() {
                let [a, b, c] = s.triangle(t);
                for h in t.sides() {
                    // the middles of the sides inside of the face, and of the triangle
                    let on = s.pair()[h].triangle();
                    let p = if kept[on] {
                        (a + b + c) * (1.0 / 3.0)
                    } else {
                        (s.corner(h) + s.corner(h.after())) * 0.5
                    };
                    let deep = -self.level(p, Look::plain(cell), &mut search);
                    if deep > deepest {
                        deepest = deep;
                        at = p;
                    }
                    opens |= room.at(p) < 0.0;
                    if !seen[on] {
                        seen[on] = true;
                        work.push(on);
                    }
                }
            }
            if opens || deepest == 0.0 {
                continue;
            }
            if deepest > LEAST_OPENING * cell {
                let thickness = None;
                return Err(FieldErrorKind::TooThin(ThinSpot { cell, thickness }).at(at));
            }
            closed.push(at);
        }
        Ok(closed)
    }
}
