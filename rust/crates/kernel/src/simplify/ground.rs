//! What has to be known about the old surface before any point goes

use std::f64::consts::PI;

use crate::bounds::Bounds;
use crate::budget::check_budget;
use crate::error::ShapeError;
use crate::faces::SMOOTH;
use crate::facet::{DEEP, Facet, are_folded};
use crate::ids::{Id, PointId, Side, Table, Triangle};
use crate::solid::Solid;
use crate::surface::Surface;
use crate::tangle::{CREASE, NEEDLE};
use crate::trig::{atan2, cos, sin_cos_degrees};
use crate::vector::{ORIGIN, V3};

use super::opposite::OtherSide;
use super::proof::{Look, Reach, Target};

/// Neighbors within this many degrees belong to one flat face
const FLAT_TURN: f64 = 0.1;

/// How many triangles on each side of an edge tell its turn. Enough to even out noise
const MOST_BESIDE: usize = 200;

/// How much of the turn has to be there on both sides, as the surface may bend back beside an edge
const SHARP_BESIDE: f64 = 0.8;

/// Two sides of a straight line point in opposite directions, up to about 30 degrees
const STRAIGHT: f64 = -0.85;

/// How many slivers can lie side by side
const SLIVERS_IN_A_ROW: usize = 16;

/// The old surface, how far it may move at each place, and which lines have to stay
pub(super) struct Ground<'a> {
    pub(super) solid: &'a Solid,
    pub(super) old: Target,
    /// How far the surface may move at each triangle
    pub(super) room: Table<Triangle, f64>,
    /// Whether each side lies on a line that has to stay
    pub(super) crease: Table<Side, bool>,
    pub(super) within: f64,
    /// The cosine of the turn that makes an edge sharp
    pub(super) sharp: f64,
}

/// What a check of a new surface against the old one finds
#[derive(Debug, Default)]
pub(super) struct Judged {
    /// Where the new surface passes through itself or folds back
    pub(super) crossings: Vec<V3>,
    /// Where one of the surfaces is too far from the other
    pub(super) far_off: Vec<V3>,
    /// The largest distance everywhere else
    pub(super) farthest: f64,
}

impl Judged {
    /// A place where something is wrong
    pub(super) fn fault(&self) -> Option<V3> {
        self.crossings.first().or(self.far_off.first()).copied()
    }
}

impl<'a> Ground<'a> {
    pub(super) fn new(s: &'a Solid, within: f64, sharp: f64) -> Self {
        let mut old = Target::new(s.places().collect(), within);
        let room = OtherSide::new(&old).room_beside(within);
        let crease = s.creases(&old.normals, within, sharp);
        // a new triangle covers several old ones, and the closest may be the one with the least
        // room. That one is kept close to the new surface already, so here the most room around it
        // counts
        let mut at: Table<PointId, f64> = Table::filled(s.points().len(), 0.0);
        for (h, &p) in s.corners().numbered() {
            at[p] = at[p].max(room[h.triangle()]);
        }
        old.limits = s
            .triangles()
            .map(|t| {
                let [a, b, c] = t.sides().map(|h| at[s.corners()[h]]);
                a.max(b).max(c)
            })
            .collect();
        Self {
            solid: s,
            old,
            room,
            crease,
            within,
            sharp: cos(radians(sharp)),
        }
    }

    /// The points that may not go: where creases end, branch or turn a corner
    pub(super) fn corners_of_creases(&self) -> Table<PointId, bool> {
        let s = self.solid;
        #[derive(Clone, Copy)]
        struct Lines {
            count: usize,
            way: V3,
            is_bent: bool,
        }
        let none = Lines {
            count: 0,
            way: ORIGIN,
            is_bent: false,
        };
        let mut lines: Table<PointId, Lines> = Table::filled(s.points().len(), none);
        for h in self.crease.marked() {
            let mine = &mut lines[s.corners()[h]];
            let way = (s.corner(h.after()) - s.corner(h)).unit();
            mine.count += 1;
            mine.is_bent |= mine.count == 2 && way.dot(mine.way) > STRAIGHT;
            mine.way = way;
        }
        lines.map(|l| l.count == 1 || l.count > 2 || l.is_bent)
    }

    /// The old triangles whose boxes come within `reach` of a place
    pub(super) fn near(&self, place: V3, reach: f64) -> impl Iterator<Item = Triangle> {
        let mut found = Vec::new();
        let probe = Bounds::point(place).grown(reach);
        self.old.tree.collect(probe, &mut Vec::new(), &mut found);
        found.into_iter().map(|t| Triangle::new(t as usize))
    }

    /// Checks a new surface against the old one from scratch, without anything that the search
    /// remembers
    pub(super) fn judge(&self, new: &Solid) -> Result<Judged, ShapeError> {
        let facets: Table<Triangle, Facet> = new.places().map(|t| Facet::new(t, DEEP)).collect();
        let mut out = Judged::default();
        for (h, &g) in new.pair().numbered() {
            let (a, b) = (&facets[h.triangle()], &facets[g.triangle()]);
            if new.leads(h)
                && a.height >= NEEDLE
                && b.height >= NEEDLE
                && are_folded(a.at, b.at, CREASE)
            {
                out.crossings.push(new.corner(h));
            }
        }
        let target = Target::new(facets.map(|f| f.at), self.within);
        target.tree.any_meeting(|i, j| {
            let [a, b] = [i, j].map(|i| &facets[Triangle::new(i)]);
            out.crossings.extend(a.pierced_at(b));
            out.crossings.extend(b.pierced_at(a));
            false
        });
        check_budget()?;
        let (mut farthest, mut known, mut stack) = (0f64, 0.0, Vec::new());
        let mut take = |reach: Reach| match reach {
            Reach::Within(far) => farthest = farthest.max(far),
            Reach::TooFar(place) => out.far_off.push(place),
        };
        let look = Look {
            limit: self.within,
            most_steps: self.old.most_steps(),
        };
        for (t, f) in facets.numbered() {
            check_budget()?;
            let normal = target.normals[t];
            take(
                self.old
                    .reach_of(f.at, normal, look, &mut known, &mut stack),
            );
        }
        for (t, &limit) in self.room.numbered() {
            check_budget()?;
            let look = Look {
                limit,
                most_steps: target.most_steps(),
            };
            let (at, normal) = (self.old.triangles[t], self.old.normals[t]);
            take(target.reach_of(at, normal, look, &mut known, &mut stack));
        }
        out.farthest = farthest.sqrt();
        Ok(out)
    }
}

impl Solid {
    /// The sides where the surface turns sharply, or where a flat face ends
    fn creases(&self, normals: &Table<Triangle, V3>, within: f64, sharp: f64) -> Table<Side, bool> {
        let facing = self.directions(normals);
        let width = self.face_widths(&facing);
        let most = radians(sharp);
        let mut seen: Table<Triangle, Option<Side>> = Table::filled(self.triangle_count(), None);
        let is_crease = |(h, &g): (Side, &Side)| {
            let (a, b) = (h.triangle(), g.triangle());
            let turn = turn_between(facing[a], facing[b]);
            let wide = width[a].max(width[b]);
            // a chord of this width that turns by this much at its end is this far from its arc. A
            // face that is farther from any arc than allowed was not a facet of a curve, but flat on
            // purpose
            let was_flat = wide * turn / 8.0 > within;
            let is_sharp = turn >= most
                && (wide >= within
                    || self.turn_beside(h, normals, 2.0 * within, &mut seen)
                        >= SHARP_BESIDE * most);
            is_sharp || was_flat || self.is_named_border(a, b, turn)
        };
        self.pair().numbered().map(is_crease).collect()
    }

    /// The turn between what lies on both sides of an edge, up to `reach` away from it
    ///
    /// On a dense surface no face beside an edge is wide, and on a rough one single triangles turn
    /// sharply everywhere. The averages of both sides differ at a real edge only
    fn turn_beside(
        &self,
        h: Side,
        normals: &Table<Triangle, V3>,
        reach: f64,
        seen: &mut Table<Triangle, Option<Side>>,
    ) -> f64 {
        let g = self.pair()[h];
        let (from, to) = (self.corner(h), self.corner(h.after()));
        let middle = (from + to) * 0.5;
        // from the edge into the first side, the same for both
        let apart = (normals[h.triangle()] + normals[g.triangle()]).cross(to - from);
        let mut sum_beside = |start: Triangle, away: V3| {
            let mut sum = ORIGIN;
            let mut members = vec![start];
            seen[start] = Some(h);
            let mut at = 0;
            while let Some(&t) = members.get(at)
                && at < MOST_BESIDE
            {
                at += 1;
                sum = sum + self.normal(t);
                for k in t.sides() {
                    let next = self.pair()[k].triangle();
                    if seen[next] == Some(h) {
                        continue;
                    }
                    seen[next] = Some(h);
                    let [a, b, c] = self.triangle(next);
                    let way = (a + b + c) * (1.0 / 3.0) - middle;
                    if way.dot(away) > 0.0 && way.len() < reach {
                        members.push(next);
                    }
                }
            }
            sum
        };
        let first = sum_beside(h.triangle(), apart);
        turn_between(first, sum_beside(g.triangle(), apart * -1.0))
    }

    /// Whether the border between two triangles parts two faces that somebody named, and not only an
    /// angle
    ///
    /// Numbers by angle never change where the surface turns by less than `SMOOTH`, and give no round
    /// surface
    fn is_named_border(&self, a: Triangle, b: Triangle, turn: f64) -> bool {
        let faces = self.faces();
        let (f, g) = (faces.of[a], faces.of[b]);
        let is_round = |s: &Surface| {
            !matches!(
                s,
                Surface::Flat { .. } | Surface::Free | Surface::Unknown { .. }
            )
        };
        f != g
            && (turn < radians(SMOOTH)
                || is_round(&faces.surfaces[f])
                || is_round(&faces.surfaces[g]))
    }

    /// The normals, with that of the neighbor across the longest side for a sliver
    fn directions(&self, normals: &Table<Triangle, V3>) -> Table<Triangle, V3> {
        let direction = |t: Triangle| {
            let mut k = t;
            for _ in 0..SLIVERS_IN_A_ROW {
                if normals[k] != ORIGIN {
                    break;
                }
                let [a, b, c] = k.sides();
                let longest = [b, c].into_iter().fold(a, |best, h| {
                    if self.side_length(h) > self.side_length(best) {
                        h
                    } else {
                        best
                    }
                });
                k = self.pair()[longest].triangle();
            }
            normals[k]
        };
        self.triangles().map(direction).collect()
    }

    /// About how wide the flat face of each triangle is: its area over the longest side of its box
    fn face_widths(&self, facing: &Table<Triangle, V3>) -> Table<Triangle, f64> {
        let (_, least) = sin_cos_degrees(FLAT_TURN);
        let mut out: Table<Triangle, Option<f64>> = Table::filled(self.triangle_count(), None);
        let mut members: Vec<Triangle> = Vec::new();
        for seed in self.triangles() {
            if out[seed].is_some() {
                continue;
            }
            members.clear();
            members.push(seed);
            out[seed] = Some(0.0);
            let (mut around, mut area) = (Bounds::NONE, 0.0);
            let mut at = 0;
            while let Some(&t) = members.get(at) {
                at += 1;
                area += self.normal(t).len() / 2.0;
                around = around.join(Bounds::of(&self.triangle(t)));
                for h in t.sides() {
                    let next = self.pair()[h].triangle();
                    if out[next].is_none() && facing[next].dot(facing[seed]) >= least {
                        out[next] = Some(0.0);
                        members.push(next);
                    }
                }
            }
            let size = around.size();
            let width = area / size.x.max(size.y).max(size.z);
            for &t in &members {
                out[t] = Some(width);
            }
        }
        out.map(|w| w.unwrap_or(0.0))
    }
}

fn radians(degrees: f64) -> f64 {
    degrees * PI / 180.0
}

/// The angle between two directions, in radians
fn turn_between(a: V3, b: V3) -> f64 {
    atan2(a.cross(b).len(), a.dot(b))
}

#[cfg(test)]
mod tests;
