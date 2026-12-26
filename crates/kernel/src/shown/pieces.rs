//! Facets that show their surface only together: small pieces of one, and claims that are parts of one

use std::collections::HashSet;
use std::f64::consts::PI;

use super::SLACK;
use super::grow::Growth;
use super::net::{Bend, BendId, Net, PatchId};
use super::proof::Claim;
use super::round::{FIT_POINTS, Round};
use crate::budget::{CURVES, Limit, step};
use crate::ids::Table;
use crate::plane::{Axis, Direction};
use crate::trig::{atan, cos};
use crate::vector::V3;

/// A few facets that meet smoothly, and that no surface was found for
struct Piece {
    /// At least two
    patches: Vec<PatchId>,
    /// At least one
    ridges: Vec<BendId>,
}

/// More facets than this would have shown their surface on their own
const PIECE_MOST: usize = 48;

/// How many other pieces one is held against, at most
const PIECE_TRIES: usize = 400;

/// So many pieces are the facets of a free shape and no family
const PIECE_CROWD: usize = 3000;

/// So many surfaces are too many to hold each piece against
const HOMES_MOST: usize = 5000;

/// How many axes of others a piece is tried around, at most
const AXES_MOST: usize = 100;

/// How many surfaces are tried for a piece, about
const IDEAS_MOST: usize = 12;

impl Net<'_> {
    /// The pieces among the patches that are free
    fn pieces(&self, free: &Table<PatchId, bool>) -> Result<Vec<Piece>, Limit> {
        let mut out = Vec::new();
        let mut seen = free.map(|f| !f);
        for seed in self.patches.ids() {
            if seen[seed] {
                continue;
            }
            seen[seed] = true;
            let mut patches = vec![seed];
            let mut ridges = Vec::new();
            let mut at = 0;
            while let Some(&i) = patches.get(at) {
                at += 1;
                step(self.around[i].len())?;
                for (k, bend, other) in self.beyond(i) {
                    if bend.turn > self.turn || !free[other] || !self.is_even(bend, [i, other]) {
                        continue;
                    }
                    if bend.a == i {
                        ridges.push(k);
                    }
                    if !seen[other] {
                        seen[other] = true;
                        patches.push(other);
                    }
                }
            }
            if (2..=PIECE_MOST).contains(&patches.len()) {
                out.push(Piece { patches, ridges });
            }
        }
        Ok(out)
    }

    /// Whether a piece follows a surface: its ridges lie on it, and its facets are chords of it
    fn piece_fits(&self, piece: &Piece, s: Round, within: f64) -> bool {
        let mut ridges = piece.ridges.iter().map(|&k| &self.bends[k]);
        if ridges.any(|b| s.off(b.from) > within || s.off(b.to) > within) {
            return false;
        }
        let mut worst = 0f64;
        for &i in &piece.patches {
            let fit = self.fit_of(s, i, within);
            if !fit.level || fit.leaves() {
                return false;
            }
            worst = worst.max(fit.worst);
        }
        // a chord that turns by this much from one ridge to the next is this deep. The middle of a cut
        // facet is less deep than that of a whole one, so it does not tell
        let turns = piece.ridges.iter().map(|&k| self.bends[k].turn);
        let turn = turns.fold(0.0, f64::max);
        let radius = s.tightest(self.bends[piece.ridges[0]].from);
        worst <= 1.5 * (radius * (1.0 - cos(turn / 2.0))) + within
    }

    /// Gives pieces to the surfaces that others found, and finds those that only show in many pieces,
    /// such as the rim of a knob between its scallops
    pub(super) fn join_pieces(
        &self,
        free: &mut Table<PatchId, bool>,
        claims: &mut Vec<Claim>,
    ) -> Result<(), Limit> {
        let within = SLACK * self.noise;
        let mut rest = Vec::new();
        let count = claims.len();
        for p in self.pieces(free)? {
            step(count.min(HOMES_MOST))?;
            let mut homes = claims
                .iter()
                .take(if count > HOMES_MOST { 0 } else { count });
            match homes.position(|c| self.piece_fits(&p, c.growth.surface, within)) {
                Some(home) => {
                    for &i in &p.patches {
                        free[i] = false;
                    }
                    claims[home].growth.members.extend(p.patches);
                }
                None => rest.push(p),
            }
        }
        if rest.len() > PIECE_CROWD {
            return Ok(());
        }
        for i in 0..rest.len() {
            if !free[rest[i].patches[0]] {
                continue;
            }
            let mut best: Option<Claim> = None;
            for idea in self.piece_ideas(&rest, i, claims)? {
                step(rest.len())?;
                let is_part =
                    |p: &&Piece| free[p.patches[0]] && self.piece_fits(p, idea, 8.0 * self.noise);
                let members: Vec<PatchId> = rest
                    .iter()
                    .filter(is_part)
                    .flat_map(|p| p.patches.iter().copied())
                    .collect();
                let count = members.len();
                if best
                    .as_ref()
                    .is_some_and(|b| b.growth.members.len() >= count)
                {
                    continue;
                }
                let found = self.settle(idea, members).and_then(|g| self.claimed(g));
                best = found.or(best);
            }
            if let Some(found) = best {
                for &k in &found.growth.members {
                    free[k] = false;
                }
                claims.push(found);
            }
        }
        Ok(())
    }

    /// Joins the claims that are parts of one surface
    ///
    /// On a rough file the search stops at a facet that rounding has tilted, and starts again behind it
    /// with slightly other numbers. On an exact one that happens inside of a ring, and only claims side
    /// by side are parts of one
    pub(super) fn joined_claims(&self, claims: Vec<Claim>) -> Result<Vec<Claim>, Limit> {
        let rough = self.is_rough();
        let beside = if rough {
            Vec::new()
        } else {
            self.claims_beside(&claims)?
        };
        // the one with the most facets has the best numbers
        let mut order: Vec<usize> = (0..claims.len()).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(claims[i].growth.members.len()));
        let mut left: Vec<Option<Claim>> = claims.into_iter().map(Some).collect();
        let mut out = Vec::new();
        for first in order {
            let Some(mut home) = left[first].take() else {
                continue;
            };
            // the claims to look at next
            let mut next: Vec<usize> = if rough {
                (0..left.len()).collect()
            } else {
                beside[first].clone()
            };
            while !next.is_empty() {
                let mut again = Vec::new();
                for i in next {
                    step(1)?;
                    let Some(other) = &left[i] else {
                        continue;
                    };
                    let Some(both) = self.joined(&home, other)? else {
                        continue;
                    };
                    home = both;
                    left[i] = None;
                    if rough {
                        again = (0..left.len()).collect();
                    } else {
                        again.extend(&beside[i]);
                    }
                }
                next = again;
            }
            out.push(home);
        }
        Ok(out)
    }

    /// The claims that meet each claim smoothly
    fn claims_beside(&self, claims: &[Claim]) -> Result<Vec<Vec<usize>>, Limit> {
        let mut owner: Table<PatchId, Option<usize>> = Table::filled(self.patches.len(), None);
        for (c, claim) in claims.iter().enumerate() {
            for &i in &claim.growth.members {
                owner[i] = Some(c);
            }
        }
        let mut out: Vec<Vec<usize>> = vec![Vec::new(); claims.len()];
        for b in &self.bends {
            let (Some(x), Some(y)) = (owner[b.a], owner[b.b]) else {
                continue;
            };
            step(out[x].len())?;
            if x != y && b.turn <= self.turn && !out[x].contains(&y) {
                out[x].push(y);
                out[y].push(x);
            }
        }
        Ok(out)
    }

    /// One claim for two, if one surface fits both
    fn joined(&self, a: &Claim, b: &Claim) -> Result<Option<Claim>, Limit> {
        // a surface that covers a part of a circle is a little off on the other side
        let near = 20.0 * self.noise;
        let (a, b) = (&a.growth, &b.growth);
        let mut theirs = b.members.iter();
        if theirs.any(|&i| !self.fit_of(a.surface, i, near).touches()) {
            return Ok(None);
        }
        step(CURVES * (a.members.len() + b.members.len()))?;
        Ok(self.fitted_to_both(a, b, near))
    }

    /// One claim for two that lie near one surface, unless a fit loses one of them
    fn fitted_to_both(&self, a: &Growth, b: &Growth, near: f64) -> Option<Claim> {
        let members: Vec<PatchId> = a.members.iter().chain(&b.members).copied().collect();
        let mut surface = a.surface;
        for within in [near, 3.0 * self.noise] {
            let points = self.points_on(surface, &members, within);
            let tip = self.tip_of(surface, &members);
            surface = surface.fitted_with_tip(&points, FIT_POINTS, tip)?;
        }
        let growth = self.kept_with(surface, &members, a.sag.max(b.sag))?;
        // a small one must not get lost beside a large one
        if !growth.holds_most(&a.members) || !growth.holds_most(&b.members) {
            return None;
        }
        self.claimed(growth)
    }

    /// Fits a surface to some patches, and tells how well they follow it
    fn settle(&self, idea: Round, mut members: Vec<PatchId>) -> Option<Growth> {
        let inside: HashSet<PatchId> = members.iter().copied().collect();
        let mut ends: Vec<V3> = Vec::new();
        for &i in &members {
            for (_, bend, _) in self.beyond(i) {
                if bend.a == i && inside.contains(&bend.b) {
                    ends.extend([bend.from, bend.to]);
                }
            }
        }
        let tip = self.tip_of(idea, &members);
        let surface = idea.fitted_with_tip(&ends, FIT_POINTS, tip)?;
        let within = SLACK * self.noise;
        let off = ends.iter().map(|&p| surface.off(p)).fold(0.0, f64::max);
        if off > within || surface.scatter(&ends) > 0.6 * self.noise {
            return None;
        }
        let deep = members.iter().map(|&i| self.fit_of(surface, i, within).sag);
        let sag = deep.fold(0.0, f64::max);
        members.sort_unstable();
        Some(Growth {
            surface,
            members,
            sag,
        })
    }

    /// The surfaces that a piece can belong to together with others: around a known axis, or around the
    /// axis that its normals and those of another piece point to
    fn piece_ideas(&self, all: &[Piece], at: usize, claims: &[Claim]) -> Result<Vec<Round>, Limit> {
        let mut out = Vec::new();
        let piece = &all[at];
        let mut long = &self.bends[piece.ridges[0]];
        for &k in &piece.ridges {
            if self.bends[k].len() > long.len() {
                long = &self.bends[k];
            }
        }
        let outward = |b: &Bend| (self.patches[b.a].normal + self.patches[b.b].normal).unit();
        let normal = outward(long);
        let hollow = !long.convex;
        let slack = 8.0 * self.noise;
        let way = long.way();
        step(claims.len())?;
        for axis in self.known_axes(claims) {
            // the normal must point to the axis
            let line = axis.direction.vector();
            let slant = normal.cross(line);
            let from = long.from - axis.through;
            if slant.len() < 1e-3 || from.dot(slant.unit()).abs() > 0.02 * from.cross(line).len() {
                continue;
            }
            let idea = around_axis(axis, long, hollow, self.noise);
            out.extend(idea.filter(|&s| self.piece_fits(piece, s, slack)));
        }
        let mut tries = 0;
        for (j, other) in all.iter().enumerate() {
            if j == at {
                continue;
            }
            if tries >= PIECE_TRIES || out.len() >= IDEAS_MOST {
                break;
            }
            tries += 1;
            step(1)?;
            let ridge = &self.bends[other.ridges[0]];
            let slant = slack / ridge.len().min(long.len()) + 1e-9;
            if ridge.convex != long.convex || ridge.way().cross(way).len() > slant {
                continue;
            }
            let toward = outward(ridge);
            // two normals in the plane across the ridges meet at the axis
            let side = way.cross(normal);
            let slope = toward.dot(side);
            if slope.abs() < 0.05 {
                continue;
            }
            let run = (ridge.from - long.from).dot(side) / slope;
            let center = ridge.from - toward * run;
            let gap = center - long.from;
            let radius = (gap - way * gap.dot(way)).len();
            if (radius - run.abs()).abs() > 0.02 * radius || radius > 1e4 {
                continue;
            }
            let axis = Axis {
                through: center,
                direction: Direction::of_unit(way),
            };
            let idea = Round::cylinder(axis, radius, hollow);
            // both pieces must fit before all others are tried
            if self.piece_fits(piece, idea, slack) && self.piece_fits(other, idea, slack) {
                out.push(idea);
            }
        }
        Ok(out)
    }

    /// The first axes of the surfaces that others found, each once
    fn known_axes(&self, claims: &[Claim]) -> Vec<Axis> {
        let mut axes: Vec<Axis> = Vec::new();
        for axis in claims.iter().filter_map(|c| c.growth.surface.axis()) {
            if axes.len() == AXES_MOST {
                break;
            }
            if !axes.iter().any(|a| a.is_near(axis, 10.0 * self.noise)) {
                axes.push(axis);
            }
        }
        axes
    }
}

impl Growth {
    /// Whether nine out of ten patches belong to a surface
    fn holds_most(&self, patches: &[PatchId]) -> bool {
        // its members are in order
        let is_own = |i: &&PatchId| self.members.binary_search(i).is_ok();
        10 * patches.iter().filter(is_own).count() >= 9 * patches.len()
    }
}

/// The cylinder or cone around an axis that a ridge lies on
fn around_axis(axis: Axis, ridge: &Bend, hollow: bool, noise: f64) -> Option<Round> {
    let (a, b) = (axis.view(ridge.from), axis.view(ridge.to));
    let (out, along) = (b.out - a.out, b.along - a.along);
    if a.way.cross(b.way).len() * a.out.max(b.out) > 4.0 * noise {
        return None;
    }
    if out.abs() <= 4.0 * noise {
        return Some(Round::cylinder(axis, (a.out + b.out) / 2.0, hollow));
    }
    if along.abs() <= 4.0 * noise {
        return None;
    }
    let slope = out / along;
    let tip = Axis {
        through: axis.through + axis.direction.vector() * (a.along - a.out / slope),
        direction: if slope > 0.0 {
            axis.direction
        } else {
            axis.direction.reversed()
        },
    };
    Some(Round::cone(tip, atan(slope.abs()) * 180.0 / PI, hollow))
}
