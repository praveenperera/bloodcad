//! Round surfaces that grow from facet to facet

use std::collections::{HashMap, HashSet};

use super::SLACK;
use super::net::{Net, PatchId};
use super::round::{FIT_POINTS, Round};
use crate::ids::{PointId, Table};
use crate::surface::Surface;
use crate::vector::{ORIGIN, V3};

/// A round surface and the patches of a net that follow it
#[derive(Clone)]
pub(super) struct Growth {
    pub(super) surface: Round,
    pub(super) members: Vec<PatchId>,
    /// The largest distance of a corner where facets meet from the surface
    pub(super) off: f64,
    /// The deepest place of a facet under the surface
    pub(super) sag: f64,
}

/// The widest facet may be this much broader than the first ones
const SPREAD: f64 = 2.2;

/// So many ends of ridges are enough for a fit
const RIDGE_ENDS: usize = 12;

/// After so many tries that came to nothing around a patch, no search starts from it
pub(super) const TIRED: u8 = 3;

/// How a patch lies on a round surface
#[derive(Clone, Copy)]
pub(super) struct Fit {
    /// How many corners lie on it
    on: usize,
    /// The largest distance of a corner that lies on it
    off: f64,
    /// The largest distance of any corner
    pub(super) worst: f64,
    /// How many corners lie outside of it. On the inner side of a ring that is no sign of anything, so
    /// for a ring this stays 0
    outside: usize,
    /// How deep the middle lies under it
    pub(super) sag: f64,
    /// Whether it looks the same way
    pub(super) level: bool,
    /// The sine of the angle between the patch and the straight line through its middle that a
    /// cylinder or a cone holds, past what rounding explains
    lean: f64,
}

impl Fit {
    pub(super) fn touches(self) -> bool {
        self.on > 0
    }

    /// Whether it runs out of the surface, over a whole edge
    ///
    /// A facet of a surface that bulges is a chord, so a cut leaves corners under the surface and never
    /// outside. A sliver of something else that rounding has made one with it can put a single one there
    pub(super) fn leaves(self) -> bool {
        self.outside >= 2 && self.outside >= self.on
    }
}

/// How deep the facets of one surface lie under it
#[derive(Clone, Copy)]
struct Depths {
    first: f64,
    deepest: f64,
    /// Near the pole of a ball the facets are smaller than at its equator, so the deepest one counts
    /// too
    doubly: bool,
    /// How much deeper a corner that a cut left can lie than the middle of its facet
    corner: f64,
}

/// A facet that ends in the tip of a cone is deepest at its rim, and its middle lies at two thirds of
/// the way there
const RIM_DEPTH: f64 = 1.5;

impl Depths {
    /// Of a surface with one facet so far, or with others that lie no deeper
    fn new(s: Round, sag: f64) -> Self {
        Self {
            first: sag,
            deepest: sag,
            doubly: s.curves_doubly(),
            corner: if s.is_cone() { RIM_DEPTH } else { 1.0 },
        }
    }

    fn typical(self) -> f64 {
        if self.doubly {
            self.first.max(self.deepest / SPREAD)
        } else {
            self.first
        }
    }
}

impl Net<'_> {
    pub(super) fn fit_of(&self, s: Round, i: PatchId, within: f64) -> Fit {
        let p = &self.patches[i];
        let gap = s.gap(p.middle);
        let mut fit = Fit {
            on: 0,
            off: 0.0,
            worst: 0.0,
            outside: 0,
            sag: gap.off.abs(),
            level: s.turned_out(gap.way).dot(p.normal) > 0.8,
            lean: 0.0,
        };
        if !fit.level {
            return fit;
        }
        let bulges = !matches!(s.surface(), Surface::Torus { .. });
        for corner in self.corners(i) {
            let gap = s.gap(corner).off;
            let off = gap.abs();
            fit.worst = fit.worst.max(off);
            if bulges && gap > 2.0 * within {
                fit.outside += 1;
            }
            if off <= within {
                fit.on += 1;
                fit.off = fit.off.max(off);
            } else if fit.worst > 1e3 * within {
                break;
            }
        }
        let line = match s.surface() {
            Surface::Cylinder { axis, .. } => axis.direction.vector(),
            Surface::Cone { axis, .. } => (p.middle - axis.through).unit(),
            _ => return fit,
        };
        // rounding turns a narrow facet by its height
        let long = p.bounds.size().len();
        let tilt = 4.0 * self.noise * long / p.area.max(1e-12);
        fit.lean = (p.normal.dot(line).abs() - 1e-6 - tilt).max(0.0);
        fit
    }

    /// Whether a patch has all corners on the surface, and is no facet that a cut went through
    fn is_whole(&self, fit: Fit, i: PatchId) -> bool {
        fit.on == self.patches[i].points.len()
    }

    /// Whether a patch can be a facet of a surface
    ///
    /// A facet either has all corners on the surface, or a cut went through it. Then corners lie on
    /// its plane, which is no deeper than those of its neighbors
    fn takes(&self, fit: Fit, i: PatchId, depths: Depths, within: f64) -> bool {
        if !fit.level {
            return false;
        }
        if self.is_whole(fit, i) {
            return fit.sag <= SPREAD * SPREAD * depths.typical() + within;
        }
        let most = 1.3 * depths.deepest;
        fit.worst <= depths.corner * most + within && fit.sag <= most + within
    }

    /// Follows a surface from facet to facet, and fits it again each time that the number of facets
    /// has doubled
    ///
    /// `free` tells which patches no other surface has yet. `None` when nothing beyond the first
    /// patch follows it, and then the patches near the start count as `tired`
    pub(super) fn grow(
        &self,
        first: Round,
        seed: PatchId,
        free: &Table<PatchId, bool>,
        tired: &mut Table<PatchId, u8>,
    ) -> Option<Growth> {
        let mut members = vec![seed];
        let found = self.spread(first, free, &mut members);
        // a start close to this one would come to the same end
        if found.is_none() && members.len() >= 8 {
            for &i in &members[..members.len() / 2] {
                tired[i] = tired[i].saturating_add(1);
            }
        }
        found
    }

    /// Grows from the only one of `members`, which gets all that it takes in
    fn spread(
        &self,
        first: Round,
        free: &Table<PatchId, bool>,
        members: &mut Vec<PatchId>,
    ) -> Option<Growth> {
        let mut surface = first;
        let mut inside: HashSet<PatchId> = members.iter().copied().collect();
        let sag = self.fit_of(surface, members[0], 8.0 * self.noise).sag;
        // a flat wall between two rounds is no facet
        if sag.is_nan() || sag <= 0.0 {
            return None;
        }
        let mut depths = Depths::new(surface, sag);
        let mut still = 0;
        for _ in 0..60 {
            // three facets tell the size of a wide circle only roughly
            let within = self.noise * if members.len() < 8 { 8.0 } else { 3.0 };
            let most = 2 * members.len() + 4;
            let was = members.len();
            let mut at = 0;
            while at < members.len() && members.len() < most {
                let i = members[at];
                at += 1;
                for (_, bend, other) in self.beyond(i) {
                    if bend.turn > self.turn || !free[other] || inside.contains(&other) {
                        continue;
                    }
                    let fit = self.fit_of(surface, other, within);
                    if !self.takes(fit, other, depths, within) {
                        continue;
                    }
                    if self.is_whole(fit, other) {
                        depths.deepest = depths.deepest.max(fit.sag);
                    }
                    inside.insert(other);
                    members.push(other);
                }
            }
            if members.len() < 3 {
                return None;
            }
            still = if members.len() == was { still + 1 } else { 0 };
            let points = self.points_on(surface, members, within);
            let most = if members.len() < 400 { 150 } else { FIT_POINTS };
            let tip = self.tip_of(surface, members);
            surface = surface.fitted_with_tip(&points, most, tip)?;
            if still == 2 {
                break;
            }
        }
        self.kept_on(surface, members, depths)
    }

    /// The same as [`Net::kept_with`] for a surface that already holds other patches up to `sag` deep
    pub(super) fn kept_with(&self, s: Round, members: &[PatchId], sag: f64) -> Option<Growth> {
        self.kept_on(s, members, Depths::new(s, sag))
    }

    /// The patches that lie on a surface. `None` when they scatter around it more than rounding does
    fn kept_on(&self, s: Round, members: &[PatchId], depths: Depths) -> Option<Growth> {
        let within = SLACK * self.noise;
        let fits: Vec<(PatchId, Fit)> = members
            .iter()
            .map(|&i| (i, self.fit_of(s, i, within)))
            .collect();
        // a cut facet leans no more than whole ones do. One that does is the first strip of a round
        // beside the surface
        let lean = fits
            .iter()
            .filter(|&&(i, fit)| self.is_whole(fit, i))
            .fold(0.0, |lean: f64, (_, fit)| lean.max(fit.lean));
        let mut kept = Vec::new();
        let (mut off, mut sag) = (0f64, 0f64);
        for (i, fit) in fits {
            // a surface on its way through the facets is not exact yet, so only here a facet may not leave
            // it
            if !self.takes(fit, i, depths, within) || fit.leaves() || fit.lean > lean {
                continue;
            }
            kept.push(i);
            off = off.max(fit.off);
            sag = sag.max(fit.sag);
        }
        // rounding scatters the corners evenly. A wrong surface leaves the true one step by step and
        // uses the whole slack up
        if kept.len() < 3 || s.scatter(&self.points_on(s, &kept, within)) > 0.6 * self.noise {
            return None;
        }
        kept.sort_unstable();
        Some(Growth {
            surface: s,
            members: kept,
            off,
            sag,
        })
    }

    /// The ends of the ridges between the facets of a surface that lie on it
    ///
    /// Other corners of a facet can lie on its plane, where a cut ended it. On a rough file those are
    /// as close to the surface as rounding is, and always on one side of it, so a fit through them
    /// comes out too small. Rounding also splits flat facets, along lines that hardly bend
    fn ridges_on(&self, s: Round, members: &[PatchId], within: f64) -> Vec<V3> {
        let inside: HashSet<PatchId> = members.iter().copied().collect();
        let mut ridges = Vec::new();
        let mut most = 0f64;
        for &i in members {
            for (_, &bend, _) in self.beyond(i) {
                if bend.a == i && inside.contains(&bend.b) && bend.turn <= self.turn {
                    ridges.push(bend);
                    most = most.max(bend.turn);
                }
            }
        }
        let clear = ridges.iter().filter(|b| b.turn >= 0.3 * most);
        let ends = clear.flat_map(|b| [b.from, b.to]);
        ends.filter(|&p| s.off(p) <= within).collect()
    }

    /// The corners of some patches that lie on a surface, each once, or the ends of the ridges when
    /// there are enough
    pub(super) fn points_on(&self, s: Round, members: &[PatchId], within: f64) -> Vec<V3> {
        if self.is_rough() && members.len() >= 8 {
            let ridges = self.ridges_on(s, members, within);
            if ridges.len() >= RIDGE_ENDS {
                return ridges;
            }
        }
        self.corners_on(s, members, within)
    }

    /// The corners of some patches that lie on a surface, each once
    pub(super) fn corners_on(&self, s: Round, members: &[PatchId], within: f64) -> Vec<V3> {
        let mut seen: HashSet<PointId> = HashSet::new();
        let all = members.iter().flat_map(|&i| &self.patches[i].points);
        all.filter(|&&v| seen.insert(v))
            .map(|&v| self.point(v))
            .filter(|&p| s.off(p) <= within)
            .collect()
    }

    /// The corner at the tip of a cone, where its facets meet from all around
    ///
    /// The fit has to hold this one at the tip itself. A cone that leans by a thousandth still runs past
    /// all corners closer than rounding tells, and a rim alone lies on cones of every angle
    pub(super) fn tip_of(&self, s: Round, members: &[PatchId]) -> Option<V3> {
        let Surface::Cone { axis, .. } = s.surface() else {
            return None;
        };
        let way = axis.direction.vector();
        // the facets that meet at each corner, and the sum of the ways that they look
        let mut here: HashMap<PointId, (usize, V3)> = HashMap::new();
        for &i in members {
            let p = &self.patches[i];
            let toward = (p.normal - way * p.normal.dot(way)).unit();
            for &v in &p.points {
                let (count, sum) = here.entry(v).or_insert((0, ORIGIN));
                *count += 1;
                *sum = *sum + toward;
            }
        }
        let is_tip = |&(&v, &(count, sum)): &(&PointId, &(usize, V3))| {
            count >= 3 && count == self.meeting[v] && sum.len() < 0.5 * count as f64
        };
        let mut tips = here.iter().filter(is_tip).map(|(&v, _)| v);
        let tip = tips.next()?;
        tips.next().is_none().then(|| self.point(tip))
    }
}
