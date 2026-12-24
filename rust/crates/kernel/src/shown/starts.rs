//! The surfaces that a few facets beside each other can belong to, from which a search starts

use std::collections::HashSet;
use std::f64::consts::PI;

use super::net::{Bend, BendId, Net, Patch, PatchId};
use super::round::{FIT_POINTS, Round, ball_through, circle_around};
use crate::ids::{PointId, Side, Table};
use crate::moments::Moments;
use crate::order::by_key;
use crate::plane::{Axis, Direction};
use crate::topology::angle_between;
use crate::trig::asin;
use crate::vector::{ORIGIN, V3, v3};

/// Patches around a place that are enough to tell a cylinder or cone
const SCATTER_PATCHES: usize = 24;

/// More corners than this make a patch no facet beside a corner of a ball or ring
const FAN_CORNERS: usize = 64;

impl Net<'_> {
    /// The bends around the corner where a side starts, in order. `None` when patches do not meet
    /// smoothly there, as on an edge or a ridge
    pub(super) fn fan(&self, start: Side) -> Option<Vec<BendId>> {
        let mut out = Vec::new();
        let mut h = start;
        loop {
            let next = self.solid.pair()[h.before()];
            let (a, b) = (self.owner[h.triangle()], self.owner[next.triangle()]);
            if a != b {
                let (k, bend, _) = self.beyond(a).find(|&(_, _, other)| other == b)?;
                if bend.turn > self.turn {
                    return None;
                }
                out.push(k);
            }
            h = next;
            if h == start {
                break;
            }
        }
        (out.len() >= 3).then_some(out)
    }

    /// The balls and rings that the facets around a corner can belong to
    pub(super) fn curved_both_ways(&self, v: PointId, fan: &[BendId]) -> Vec<Round> {
        let mut out = Vec::new();
        let corner = self.point(v);
        let mut normal = ORIGIN;
        let mut near = HashSet::new();
        let mut places = Vec::new();
        for i in fan.iter().flat_map(|&k| [self.bends[k].a, self.bends[k].b]) {
            let patch = &self.patches[i];
            normal = normal + patch.normal;
            if patch.points.len() > FAN_CORNERS {
                return out;
            }
            let fresh = patch.points.iter().filter(|&&p| near.insert(p));
            places.extend(fresh.map(|&p| self.point(p)));
        }
        if places.len() >= 6
            && let Some((center, radius)) = ball_through(&places)
        {
            let is_near = |&p: &V3| ((p - center).len() - radius).abs() <= 8.0 * self.noise;
            if places.iter().all(is_near) {
                let hollow = (corner - center).dot(normal) < 0.0;
                out.push(Round::ball(center, radius, hollow));
            }
        }
        let &[a, b, c, d] = fan else {
            return out;
        };
        let ends = [a, b, c, d].map(|k| self.bends[k].far_from(corner));
        // two sides run along a circle around the axis, and the other two along the tube
        for k in 0..2 {
            let Some(axis) = circle_around(ends[k], corner, ends[k + 2]) else {
                continue;
            };
            let on = [ends[k + 1], corner, ends[(k + 3) % 4]].map(|p| {
                let at = axis.view(p);
                v3(at.out, at.along, 0.0)
            });
            let Some(tube) = circle_around(on[0], on[1], on[2]) else {
                continue;
            };
            let tube = tube.through;
            let radius = (tube - on[1]).len();
            if tube.x.is_nan() || tube.x <= 1e-3 * radius || radius > 1e4 {
                continue;
            }
            let middle = Axis {
                through: axis.through + axis.direction.vector() * tube.y,
                direction: axis.direction,
            };
            out.push(Round::ring(middle, tube.x, radius, false).facing(corner, normal));
        }
        out
    }

    /// The cylinders and cones that a patch and its neighbors can belong to
    pub(super) fn curved_one_way(&self, i: PatchId) -> Vec<Round> {
        let p = &self.patches[i];
        let mut near: Vec<(f64, BendId)> = self
            .beyond(i)
            .filter(|(_, bend, _)| bend.turn <= self.turn)
            .map(|(k, bend, _)| (-bend.len(), k))
            .collect();
        near.sort_by(by_key);
        near.truncate(6);
        let mut out = Vec::new();
        for (x, &(_, a)) in near.iter().enumerate() {
            for &(_, b) in &near[x + 1..] {
                let (a, b) = (&self.bends[a], &self.bends[b]);
                if a.convex != b.convex || out.len() >= 6 {
                    continue;
                }
                for (one, two) in [(a, b), (b, a)] {
                    let through = |c| round_through([one, two, c], p.normal, p.middle, self.noise);
                    out.extend(self.ridges_behind(i, one).filter_map(through));
                }
            }
        }
        out
    }

    /// The longest ridge behind the neighbor of a patch across a ridge, that bends the same way
    ///
    /// Where a short wall runs smoothly into a cone, that can be the rim between the two. So the
    /// longest one that does not touch the first ridge comes too, if it is another one
    fn ridges_behind(&self, i: PatchId, ridge: &Bend) -> impl Iterator<Item = &Bend> {
        let mut best: Option<&Bend> = None;
        let mut apart: Option<&Bend> = None;
        for (_, c, beyond) in self.beyond(ridge.other(i)) {
            let is_like = beyond != i && c.turn <= self.turn && c.convex == ridge.convex;
            if !is_like || c.len() < 0.2 * ridge.len() {
                continue;
            }
            if best.is_none_or(|old| old.len() < c.len()) {
                best = Some(c);
            }
            if apart.is_none_or(|old| old.len() < c.len()) && !c.touches(ridge) {
                apart = Some(c);
            }
        }
        let is_new = |c: &&Bend| best.is_some_and(|b| b.touches(ridge) && !std::ptr::eq(b, *c));
        best.into_iter().chain(apart.filter(is_new))
    }

    /// The cylinder or the cone that a patch and those around it lie on, however their triangles
    /// are laid
    ///
    /// A program that makes a new net of a part leaves no ridges along the axis. Then the directions
    /// of the facets tell the axis, and the corners the rest
    pub(super) fn scattered(&self, seed: PatchId, free: &Table<PatchId, bool>) -> Option<Round> {
        let near = self.patches_near(seed, free);
        if near.len() < 8 {
            return None;
        }
        let (mut whole, mut mean) = (Moments::default(), ORIGIN);
        let mut used = HashSet::new();
        let mut places = Vec::new();
        for &i in &near {
            let patch = &self.patches[i];
            // a net of strips has its ridges, and a wall between rounds has many corners
            if patch.points.len() > 6 {
                return None;
            }
            whole.add(patch.normal, 1.0);
            mean = mean + patch.normal * (1.0 / near.len() as f64);
            let fresh = patch.points.iter().filter(|&&v| used.insert(v));
            places.extend(fresh.map(|&v| self.point(v)));
        }
        let start = &self.patches[seed];
        let slack = 8.0 * self.noise;
        let fitted = |first: Round| {
            let found = first.fitted_to(&places, FIT_POINTS, Some(slack))?;
            let is_off = places.iter().any(|&p| found.off(p) > slack);
            (!is_off).then_some(found)
        };
        let round = Direction::of_unit(whole.main_axes()[2].axis);
        let cylinder = circle_beside(&places, round).and_then(|(through, radius)| {
            let hollow = (start.middle - through).dot(start.normal) < 0.0;
            let axis = Axis {
                through,
                direction: round,
            };
            fitted(Round::cylinder(axis, radius, hollow))
        });
        if cylinder.is_some() {
            return cylinder;
        }
        // the planes of all facets of a cone meet near its tip
        let (mut planes, mut right) = (Moments::default(), ORIGIN);
        let mut spread = Moments::default();
        for &i in &near {
            let Patch { normal, middle, .. } = self.patches[i];
            planes.add(normal, 1.0);
            right = right + normal * (middle - places[0]).dot(normal);
            spread.add(normal - mean, 1.0);
        }
        let tip = places[0] + planes.solve(right)?;
        let lean = spread.main_axes()[2].axis;
        let direction = if lean.dot(start.middle - tip) < 0.0 {
            lean * -1.0
        } else {
            lean
        };
        let sine = start.normal.dot(direction);
        let degrees = asin(sine.abs().min(1.0)) * 180.0 / PI;
        if !is_cone(degrees) {
            return None;
        }
        let axis = Axis {
            through: tip,
            direction: Direction::of_unit(direction),
        };
        fitted(Round::cone(axis, degrees, sine > 0.0))
    }

    /// A patch and the free ones around it that meet smoothly, the nearest first
    fn patches_near(&self, seed: PatchId, free: &Table<PatchId, bool>) -> Vec<PatchId> {
        let mut near = vec![seed];
        let mut seen = HashSet::from([seed]);
        let mut at = 0;
        while at < near.len() && near.len() < SCATTER_PATCHES {
            for (_, bend, other) in self.beyond(near[at]) {
                if bend.turn <= self.turn && free[other] && seen.insert(other) {
                    near.push(other);
                }
            }
            at += 1;
        }
        near
    }
}

/// Whether a cone with this half angle is neither a needle nor a plane
fn is_cone(degrees: f64) -> bool {
    degrees > 0.1 && degrees < 89.9
}

/// The surface of revolution that three neighboring ridges of a strip lie on: a cylinder, or a cone
/// when the ridges meet in a tip
fn round_through(ridges: [&Bend; 3], normal: V3, middle: V3, noise: f64) -> Option<Round> {
    let [a, b, c] = ridges;
    let mut ways = ridges.map(Bend::way);
    let lens = ridges.map(Bend::len);
    let way = if lens[0] >= lens[1] { ways[0] } else { ways[1] };
    for w in &mut ways {
        if w.dot(way) < 0.0 {
            *w = *w * -1.0;
        }
    }
    let short = lens[0].min(lens[1]).min(lens[2]);
    let slack = 6.0 * noise / short.max(1e-12) + 1e-9;
    let apart = ways[0]
        .cross(ways[1])
        .len()
        .max(ways[1].cross(ways[2]).len())
        .max(ways[0].cross(ways[2]).len());
    if apart <= slack {
        // the longest ridge has the best direction
        let mean = (ways[0] * lens[0] + ways[1] * lens[1] + ways[2] * lens[2]).unit();
        let at = Axis {
            through: a.from,
            direction: Direction::of_unit(mean),
        };
        let through = circle_around(a.from, at.leveled(b.from), at.leveled(c.from))?.through;
        let hollow = (middle - through).dot(normal) < 0.0;
        let radius = (through - a.from).len();
        return Some(Round::cylinder(Axis { through, ..at }, radius, hollow));
    }
    if apart <= 1e-3 {
        return None;
    }
    let lines = [(a.from, ways[0]), (b.from, ways[1]), (c.from, ways[2])];
    // the tip is the place nearest to all three lines
    let (mut fit, mut right) = (Moments::default(), ORIGIN);
    for (at, way) in lines {
        let (x, y) = Direction::of_unit(way).sides();
        for side in [x, y] {
            fit.add(side, 1.0);
            right = right + side * (at - a.from).dot(side);
        }
    }
    let tip = a.from + fit.solve(right)?;
    // all ridges make one angle with the axis, so their ends at distance one from the tip lie on a
    // circle around it
    let ends = lines.map(|(at, way)| (at + way * (short / 2.0) - tip).unit());
    let up = circle_around(ends[0], ends[1], ends[2])?.direction.vector();
    let up = if up.dot(ends[0]) < 0.0 { up * -1.0 } else { up };
    let degrees = angle_between(up, ends[0]) * 180.0 / PI;
    let axis = Axis {
        through: tip,
        direction: Direction::of_unit(up),
    };
    is_cone(degrees).then(|| Round::cone(axis, degrees, false).facing(middle, normal))
}

/// The circle that points make when seen along a direction, by least squares: its middle and radius
fn circle_beside(places: &[V3], along: Direction) -> Option<(V3, f64)> {
    let (x, y) = along.sides();
    let o = places[0];
    let count = places.len() as f64;
    let flat = || {
        places
            .iter()
            .map(|&p| v3((p - o).dot(x), (p - o).dot(y), 0.0))
    };
    let (mut mean, mut square) = (ORIGIN, 0.0);
    for p in flat() {
        mean = mean + p * (1.0 / count);
        square += p.dot(p) / count;
    }
    let (mut fit, mut right) = (Moments::default(), ORIGIN);
    for p in flat() {
        fit.add(p - mean, 2.0);
        right = right + (p - mean) * (p.dot(p) - square);
    }
    fit.zz = 1.0;
    let c = fit.solve(right)?;
    let radius = flat().fold(0.0, |sum, p| {
        sum + v3(p.x - c.x, p.y - c.y, 0.0).len() / count
    });
    (radius < 1e5).then(|| (o + x * c.x + y * c.y, radius))
}
