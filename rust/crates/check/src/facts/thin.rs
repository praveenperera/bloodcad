//! The thinnest wall of a part, as docs/facts.md says what a wall is
//!
//! A way through a wall goes straight in from a face, from the edge of a dent or from its deepest corner. The search takes
//! each face, edge and corner in turn as the start, goes down the tree of the surface to all that may lie across from it,
//! and leaves out what is farther than the thinnest wall so far. So it looks at pairs and not at places, and nothing between
//! two places can hide. Between a face and another one the thickness changes evenly, so the thinnest way of a pair is at a
//! corner of what they have across from each other

use std::cell::Cell;
use std::ops::ControlFlow;
use std::sync::atomic::{AtomicU64, Ordering};

use rayon::prelude::*;

use self::further::{Further, NOTHING, SHARP, SLOW, Spot, further};
use self::look::Look;
use self::outline::InPlane;
use self::plate::Plate;
use self::surface::{Side, Surface};
use super::shape::{JOINT, Shape};
use crate::mesh::{Triangle, edges_apart};
use crate::overlap::Solid;
use crate::point::{Bounds, Point};
use crate::tree::Passage;

mod further;
mod line;
mod look;
mod outline;
mod plate;
mod surface;
#[cfg(test)]
mod tests;

/// The cosine of the most that a way through a wall may be off from straight where it comes out. That is 40 degrees, so a
/// bevel of 45 degrees is none also where it goes around a curve in flat pieces
const FACING: f64 = 0.766_044_443_118_978;

/// How much thinner than asked a wall may be where it runs out in a curve, as flat pieces there are thinner than the curve
const CURVED: f64 = 0.99;

/// What stands out of a surface by less than this share of its thickness is a step in it and no wall
const STEP: f64 = 0.05;

/// The same for a flap or a ridge that is hardly thicker than nothing, in mm
const LOW_STEP: f64 = 0.02;

/// How far beside a wall without thickness there has to be air, in mm
pub(super) const NEAR: f64 = 0.01;

/// How much work a search may take: cells and triangles that are looked at, and steps along a surface
pub(super) const WORK: u64 = 1_500_000_000;

/// How many starts are looked at side by side with one limit, at the least and at the most
const LEAST_AT_ONCE: usize = 256;
const MOST_AT_ONCE: usize = 1 << 15;

/// A place where a wall is too thin
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Thin {
    pub thick: f64,
    /// In the middle of the wall
    pub at: Point,
}

/// How a search for thin walls ended
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Searched {
    /// The thinnest wall there is
    Thinnest(Thin),
    /// Every wall is as thick as asked
    AllThick,
    /// The work ran out. A thin wall that was found until then is one, but there may be thinner ones. Without one nobody
    /// knows
    Unfinished(Option<Thin>),
    /// The sides of some faces do not come in pairs, so nobody knows how the surface goes on
    Unclear(Option<Thin>),
    /// Every wall of each solid is, but some of them touch, and nobody knows how thick what goes through a joint is
    Joined,
    /// There is no surface to begin at
    NoSurface,
}

/// The limits of one search
#[derive(Clone, Copy)]
struct Asked {
    most: f64,
    within: Option<Bounds>,
}

/// Counts the work of all threads together
struct Work<'a> {
    all: &'a AtomicU64,
    most: u64,
    own: Cell<u64>,
    is_over: Cell<bool>,
}

impl<'a> Work<'a> {
    fn new(all: &'a AtomicU64, most: u64) -> Self {
        Self {
            all,
            most,
            own: Cell::new(0),
            is_over: Cell::new(false),
        }
    }

    /// Whether there is work left after this much
    fn take(&self, count: u64) -> bool {
        let own = self.own.get() + count;
        self.own.set(own);
        if own >= 1024 {
            self.hand_in();
        }
        !self.is_over.get()
    }

    fn hand_in(&self) {
        let own = self.own.replace(0);
        let all = self.all.fetch_add(own, Ordering::Relaxed) + own;
        self.is_over.set(self.is_over.get() || all > self.most);
    }
}

/// What a way may begin at
#[derive(Clone, Copy, Debug)]
enum Start {
    Face(usize),
    Edge(Side),
    Pit(Side),
}

/// A way through the material from one place of the surface to another one
#[derive(Clone, Copy, Debug)]
struct Way {
    from: Point,
    to: Point,
    thick: f64,
}

impl Way {
    fn thin(self) -> Thin {
        Thin {
            thick: self.thick,
            at: (self.from + self.to) * 0.5,
        }
    }
}

/// What one side of a wall begins with, from where it is followed on
#[derive(Clone, Copy)]
enum Follow {
    /// In a face
    Face { number: usize, at: Point },
    /// Along the edge of a dent, whose side leads that way
    Edge(Side),
}

/// A way with both sides of its wall, for the rule that looks further on
#[derive(Clone, Copy)]
struct Walls {
    way: Way,
    /// The thickness at the end that the way is right beside
    least: f64,
    /// Where the sides run together, square to the way
    on: Point,
    /// How fast they do, as a share of the way along
    fall: f64,
    first: Follow,
    second: Follow,
    /// Only a box ends it here, and the wall itself goes on
    is_cut: bool,
    /// Whether both sides are faces, whose pieces of a curve are not as thick as the curve
    is_flat: bool,
}

/// The least thickness and a place of it, of one start
type Best = Option<Thin>;

fn thinner(a: Best, b: Best) -> Best {
    match (a, b) {
        // the first of two that are alike, so that the order of threads changes nothing
        (Some(x), Some(y)) => Some(if y.thick < x.thick { y } else { x }),
        (x, y) => x.or(y),
    }
}

struct Search<'a> {
    shape: &'a Shape<'a>,
    /// Index of `surface.solid` inside `shape.solids`
    solid: usize,
    /// Of one solid. A way ends where it comes out of it
    surface: Surface<'a>,
    asked: Asked,
}

/// The thinnest wall of a shape that is thinner than `most`, all over or among those that begin in a box
pub(super) fn thinnest(
    shape: &Shape<'_>,
    most: f64,
    within: Option<Bounds>,
    work: u64,
) -> Searched {
    let is_there = |b: &Bounds| {
        shape
            .triangles()
            .any(|t| Plate::new(t).is_some_and(|p| p.is_in(b)))
    };
    if within.is_some_and(|b| !is_there(&b)) {
        return Searched::NoSurface;
    }
    let is_joined = has_joints(&shape.solids);
    let mut spent = 0;
    let mut found: Best = None;
    for (index, solid) in shape.solids.iter().enumerate() {
        let Some(surface) = Surface::new(solid) else {
            return Searched::Unclear(found);
        };
        let search = Search {
            shape,
            solid: index,
            surface,
            asked: Asked { most, within },
        };
        match search.run(found, &mut spent, work) {
            (best, true) => found = best,
            (best, false) => return Searched::Unfinished(best),
        }
    }
    match found {
        Some(thin) => Searched::Thinnest(thin),
        None if is_joined => Searched::Joined,
        None => Searched::AllThick,
    }
}

/// Whether some of these solids come so near to each other that they count as one
fn has_joints(solids: &[&Solid]) -> bool {
    let is_joint = |one: &Solid, two: &Solid| {
        let near = |b: &Bounds, other: Bounds| b.apart2(other) <= JOINT * JOINT;
        let meets_two = |t: &Triangle| {
            let look = |u: &Triangle| {
                if are_near(t, u) {
                    ControlFlow::Break(())
                } else {
                    ControlFlow::Continue(())
                }
            };
            let found = two.tree.search_until(|b| near(b, t.bounds), |_, u| look(u));
            found.is_some()
        };
        near(&one.bounds(), two.bounds()) && one.mesh.triangles().par_iter().any(meets_two)
    };
    (1..solids.len()).any(|i| (0..i).any(|j| is_joint(solids[i], solids[j])))
}

/// Whether two triangles meet or come as near as at a joint
fn are_near(t: &Triangle, u: &Triangle) -> bool {
    let least = JOINT * JOINT;
    let sides = |t: &Triangle| [0, 1, 2].map(|k| [t.at[k], t.at[(k + 1) % 3]]);
    let goes_through = |t: &Triangle, u: &Triangle| {
        sides(t).iter().any(|&[a, b]| {
            matches!(Passage::of(u, a, b - a), Passage::Through { far, .. } if (0.0..=1.0).contains(&far))
        })
    };
    t.at.iter().any(|&p| u.distance2(p) <= least)
        || u.at.iter().any(|&p| t.distance2(p) <= least)
        || sides(t).iter().any(|&e| {
            sides(u).iter().any(|&f| {
                let (p, q) = edges_apart(e, f);
                (p - q).dot(p - q) <= least
            })
        })
        || goes_through(t, u)
        || goes_through(u, t)
}

impl Search<'_> {
    /// The thinnest wall of the solid that is thinner than the one so far, and whether all was looked at
    fn run(&self, so_far: Best, spent: &mut u64, work: u64) -> (Best, bool) {
        let mut found = so_far;
        let count = self.surface.solid.mesh.count();
        let (mut from, mut room) = (0, LEAST_AT_ONCE);
        while from < count {
            let to = (from + room).min(count);
            let limit = found.map_or(self.asked.most, |f| f.thick);
            // all of them have one limit, and whether the work runs out depends on their sum alone. So neither the number of
            // threads nor their order can change the answer
            let all = AtomicU64::new(*spent);
            let best = (from..to)
                .into_par_iter()
                .map(|i| {
                    let own = Work::new(&all, work);
                    let best = self.triangle(i, limit, &own);
                    own.hand_in();
                    best
                })
                .reduce(|| None, thinner);
            *spent = all.into_inner();
            if *spent > work {
                return (found, false);
            }
            if best.is_some() {
                (found, room) = (best, LEAST_AT_ONCE);
            } else {
                room = (2 * room).min(MOST_AT_ONCE);
            }
            from = to;
        }
        (found, true)
    }

    /// The thinnest wall that begins at a triangle, at its sides or at its corners
    fn triangle(&self, i: usize, limit: f64, work: &Work) -> Best {
        let s = &self.surface;
        let mut best = None;
        let mut try_from = |start| {
            let limit = best.map_or(limit, |b: Thin| b.thick);
            best = self.ways_of(start, limit, work).or(best);
        };
        if s.normal(i).is_some() {
            try_from(Start::Face(i));
        }
        for k in 0..3 {
            let side = Side::new(i, k);
            // each edge once, by the first of its triangles, and so each corner
            if (s.has_dent(side) || s.has_ridge(side)) && i < s.across(side).face {
                try_from(Start::Edge(side));
            }
            if s.has_pit(side) && s.around(side).all(|e| i <= e.face) {
                try_from(Start::Pit(side));
            }
        }
        best
    }

    fn ways_of(&self, start: Start, limit: f64, work: &Work) -> Best {
        let mut look = Look::new(self, start, limit, work)?;
        look.through();
        look.best
    }

    /// The first face that a way comes out at before its end
    fn blocker(&self, way: Way, work: &Work) -> Option<usize> {
        let d = (way.to - way.from) * (1.0 / way.thick);
        let along = Bounds::around(&[way.from, way.to]);
        let mut first: Option<(f64, usize)> = None;
        let s = &self.surface;
        {
            let edge = 1e-3 * way.thick + 2.0 * s.rounding;
            s.solid.tree.search(
                |b| work.take(1) && b.meets(along) && passes(way.from, d, way.thick, b),
                |face, t| {
                    let (far, steep) = match Passage::of(t, way.from, d) {
                        Passage::Missed => return,
                        Passage::Through { far, sum, .. } => (far, sum / t.cross().len()),
                        // one that comes out through an edge is stopped by both faces beside it
                        Passage::Unclear if holds(t.at, way.from, d) => {
                            let steep = t.cross().unit().dot(d);
                            (t.cross().unit().dot(t.at[0] - way.from) / steep, steep)
                        }
                        Passage::Unclear => return,
                    };
                    if s.normal(face).is_none() || steep < 1e-3 {
                        return;
                    }
                    if far > edge && far < way.thick - edge && first.is_none_or(|(f, _)| far < f) {
                        first = Some((far, face));
                    }
                },
            );
        }
        first.map(|(_, b)| b)
    }

    /// Whether a way through material counts, by what lies further on
    fn counts(&self, w: &Walls, work: &Work) -> bool {
        let thick = w.way.thick;
        let is_slow = w.fall < SLOW;
        let is_clear = w.least < CURVED * self.asked.most;
        // nothing further on can speak against a wall that hardly gets thinner, unless it is part of a curve
        if is_slow && (is_clear || w.fall < 1e-4) {
            return true;
        }
        if w.least < SHARP && !is_slow {
            return false;
        }
        let across = (w.way.to - w.way.from) * (1.0 / thick);
        let plane = InPlane {
            at: w.way.from,
            on: w.on,
            across,
            side: w.on.cross(across),
            reach: thick / SLOW,
        };
        let one = self.outline(&plane, w.first, work);
        let other = self.outline(&plane, w.second, work);
        let _ = work.take((one.len() + other.len()) as u64);
        match (further(&one, &other, thick, w.least), w.is_cut) {
            (Further::Nothing, _) | (Further::Thinner, false) => false,
            (Further::End, false) => true,
            // the box ends it here, so it counts with the thickness that it has
            (_, true) => true,
            (Further::Same, false) => !w.is_flat || is_slow || is_clear,
        }
    }

    /// Whether a way goes through a wall of the whole shape
    fn stands(&self, way: Way) -> bool {
        !self.is_step(way) && self.is_free(way)
    }

    /// Whether both ends of a way are in the open. At a joint the material of another solid goes on from there
    fn is_free(&self, way: Way) -> bool {
        if self.shape.solids.len() < 2 {
            return true;
        }
        let past = (way.to - way.from) * (2.0 * JOINT / way.thick.max(NOTHING));
        let limit = (JOINT * JOINT).next_up();
        // check only other solids so a groove wall or pocket corner of this solid never hides its own thin wall
        let touches_other = |end: Point| {
            self.shape.solids.iter().enumerate().any(|(i, other)| {
                i != self.solid
                    && (other.tree.has_inside(end)
                        || other.tree.distance2(end, limit) <= JOINT * JOINT)
            })
        };
        !touches_other(way.from - past) && !touches_other(way.to + past)
    }

    /// Whether a way goes through what stands out of a surface by next to nothing, such as the rim that is left where two
    /// curves in flat pieces nearly meet
    fn is_step(&self, way: Way) -> bool {
        let reach = (STEP * way.thick).max(LOW_STEP);
        let across = (way.to - way.from) * (1.0 / way.thick);
        let middle = way.thin().at;
        // at a corner of the surface each face beside it can be the one that stands out
        self.shape.around(middle, reach).iter().any(|t| {
            let Some(n) = t.unit_normal() else {
                return false;
            };
            let out = n - across * n.dot(across);
            if out.len() < 0.5 {
                return false;
            }
            let out = out.unit();
            // behind a step there is more material past both ends of the way or one of them. Behind the end of a wedge there
            // is more too, but less than this. And below the bottom of a groove there is as much in front as behind
            let behind = middle.along(out, -reach);
            let past = way.thick / 2.0 + 2.0 * reach;
            !self.shape.holds(middle.along(out, 1.01 * reach))
                && [past, -past]
                    .iter()
                    .any(|&past| self.shape.holds(behind.along(across, past)))
        })
    }

    /// Whether there is clear air on both sides of a place without thickness. Two faces of one plane that only touch at a
    /// corner have material there
    fn is_nothing_between(&self, at: Point, across: Point) -> bool {
        [NEAR, -NEAR].iter().all(|&step| {
            let beside = at.along(across, step);
            self.shape.nearest(beside).far > 0.02 * NEAR && !self.shape.holds(beside)
        })
    }

    /// How a side of a wall goes on in a plane, until it bends too much or is far enough
    fn outline(&self, plane: &InPlane, from: Follow, work: &Work) -> Vec<Spot> {
        let s = &self.surface;
        let mut out = Vec::new();
        let (face, at, side) = match from {
            Follow::Face { number, at } => {
                out.push(plane.spot(at));
                (number, at, plane.side)
            }
            Follow::Edge(side) => match s.along_dents(plane, side, &mut out, work) {
                Some(on) => on,
                None => return out,
            },
        };
        let walk = InPlane { side, ..*plane };
        s.along_faces(&walk, face, at, &mut out, work);
        out
    }
}

/// Whether a piece of a line goes through a box, with room for rounding
fn passes(from: Point, way: Point, long: f64, b: &Bounds) -> bool {
    let (mut near, mut far) = (0.0_f64, long);
    for k in 0..3 {
        let (at, d) = (from.part(k), way.part(k));
        let (l, h) = (b.low.part(k) - 1e-6 - at, b.high.part(k) + 1e-6 - at);
        if d.abs() < 1e-12 {
            if l > 0.0 || h < 0.0 {
                return false;
            }
            continue;
        }
        let (l, h) = (l / d, h / d);
        (near, far) = (near.max(l.min(h)), far.min(l.max(h)));
    }
    near <= far
}

/// Whether a line goes through a triangle or its border
fn holds(at: [Point; 3], from: Point, way: Point) -> bool {
    let [a, b, c] = at.map(|p| p - from);
    let v = [
        way.dot(a.cross(b)),
        way.dot(b.cross(c)),
        way.dot(c.cross(a)),
    ];
    let long = a.len() + b.len() + c.len();
    let near = 1e-13 * long * long;
    v.iter().all(|&x| x >= -near) || v.iter().all(|&x| x <= near)
}
