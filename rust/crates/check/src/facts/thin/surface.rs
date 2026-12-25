//! A surface with what lies beside each triangle, for searches that go from face to face

use rayon::prelude::*;

use super::further::BEND;
use crate::facts::skins::{Beyond, beyond};
use crate::mesh::Triangle;
use crate::overlap::Solid;
use crate::point::Point;

/// A triangle that is lower than this many times what rounding moves a corner says nothing about which way it faces
const LOW: f64 = 64.0;

/// Two faces that turn by less than this, as a sine, make no dent. A wall below it is as thick as beside it, up to a share
/// of 0.00005
const LEVEL: f64 = 0.01;

/// A curve that turns by less than this at an edge, as a sine, has faces across from each other that are so nearly parallel
/// that its edges are no places of their own
const COARSE: f64 = 0.05;

/// The cosine of 25 degrees, so that no two faces at a corner of a curve turn by more than at one of its edges
const HALF_BEND: f64 = 0.906_307_787_036_65;

/// How many triangles without a clear side are crossed at most to find one that has it
const MOST_CROSSED: usize = 8;

/// One side of a triangle, from its corner of that number to the next one
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Side {
    pub face: usize,
    pub number: usize,
}

impl Side {
    pub(super) fn new(face: usize, number: usize) -> Self {
        Self { face, number }
    }
}

/// What a surface has at one triangle, as bits: a dent along each side, one at each corner, and the same for the edges and
/// corners of curves
#[derive(Clone, Copy, Default)]
struct Bends(u16);

const DENT: usize = 0;
const PIT: usize = 3;
const RIDGE: usize = 6;
const TOP: usize = 9;

impl Bends {
    fn has(self, kind: usize, number: usize) -> bool {
        self.0 >> (kind + number) & 1 == 1
    }
}

/// How two faces meet at an edge
struct Turn {
    /// How far one leads up from the other one, as a sine. Above zero in a dent
    into: f64,
    /// How much they look the same way, as a cosine
    along: f64,
}

/// The ways that the faces of a cell look, as the box around their normals
#[derive(Clone, Copy)]
struct Looks {
    low: Point,
    high: Point,
}

impl Looks {
    fn any_along(self, way: Point) -> bool {
        let most = |k: usize| (self.low.part(k) * way.part(k)).max(self.high.part(k) * way.part(k));
        most(0) + most(1) + most(2) > 0.0
    }
}

/// The surface of one solid
pub(super) struct Surface<'a> {
    pub solid: &'a Solid,
    next: Beyond,
    /// The way out of each face, or nothing for one that is too low to tell
    normals: Vec<Option<Point>>,
    bends: Vec<Bends>,
    looks: Vec<Looks>,
    /// How far rounding can have moved a corner
    pub rounding: f64,
}

impl<'a> Surface<'a> {
    /// Nothing for a surface with open edges, or whose sides do not come in clear pairs
    pub(super) fn new(solid: &'a Solid) -> Option<Self> {
        let next = beyond(&solid.mesh)?;
        // where many faces lie on each other, two sides can both claim a third one
        let is_mutual = (0..)
            .zip(&next)
            .all(|(own, &(face, number))| next[(3 * face + number) as usize] == (own / 3, own % 3));
        if !is_mutual {
            return None;
        }
        let rounding = solid.bounds().rounding();
        let normals = solid.mesh.triangles().par_iter().map(|t| {
            let n = t.cross();
            let long = n.len();
            // the smallest height, as the area over the longest side
            (long > LOW * rounding * t.longest()).then(|| n * (1.0 / long))
        });
        let mut out = Self {
            normals: normals.collect(),
            next,
            solid,
            bends: Vec::new(),
            looks: Vec::new(),
            rounding,
        };
        out.looks = out.looks_of_cells();
        let count = solid.mesh.count();
        out.bends = (0..count)
            .into_par_iter()
            .map(|i| {
                let bits = [0, 1, 2].map(|k| match out.turn(Side::new(i, k)) {
                    Some(turn) if turn.into > LEVEL => 1 << (DENT + k),
                    Some(turn) if turn.into < -COARSE && turn.along > BEND => 1 << (RIDGE + k),
                    _ => 0,
                });
                Bends(bits[0] | bits[1] | bits[2])
            })
            .collect();
        out.find_corners();
        Some(out)
    }

    /// Cells come before those inside of them, so going backward finds the halves first
    fn looks_of_cells(&self) -> Vec<Looks> {
        let tree = &self.solid.tree;
        let nothing = Looks {
            low: Point::ALL_WAYS * f64::INFINITY,
            high: Point::ALL_WAYS * f64::NEG_INFINITY,
        };
        let join = |a: Looks, b: Looks| Looks {
            low: a.low.lowest(b.low),
            high: a.high.highest(b.high),
        };
        let mut out = vec![nothing; tree.cells.len()];
        for at in (0..tree.cells.len()).rev() {
            out[at] = match tree.inside(at) {
                crate::tree::Inside::Halves(l, r) => join(out[l], out[r]),
                crate::tree::Inside::Leaf => tree.order[tree.cells[at].range()]
                    .iter()
                    .filter_map(|&i| self.normals[i as usize])
                    .fold(nothing, |all, n| join(all, Looks { low: n, high: n })),
            };
        }
        out
    }

    /// Whether a face of a cell may look to the same side as one of these ways
    pub(super) fn may_look(&self, cell: usize, ways: &[Point]) -> bool {
        ways.is_empty() || ways.iter().any(|&w| self.looks[cell].any_along(w))
    }

    pub(super) fn face(&self, i: usize) -> &Triangle {
        &self.solid.mesh.triangles()[i]
    }

    pub(super) fn normal(&self, i: usize) -> Option<Point> {
        self.normals[i]
    }

    /// The same side seen from the triangle that goes on beyond it
    pub(super) fn across(&self, s: Side) -> Side {
        let (face, number) = self.next[3 * s.face + s.number];
        Side::new(face as usize, number as usize)
    }

    /// Both ends of a side, in the order of its triangle
    pub(super) fn ends(&self, s: Side) -> [Point; 2] {
        let t = self.face(s.face);
        [t.at[s.number], t.at[(s.number + 1) % 3]]
    }

    /// The way that the surface goes on from an edge, square to it and into the face of this side, with the way out of that
    /// face
    ///
    /// A triangle that is as low as rounding has no way of its own, and the one behind it tells
    pub(super) fn way_to_face(&self, s: Side) -> Option<(Point, Point)> {
        let [from, to] = self.ends(s);
        let long = (to - from).len();
        if long <= 0.0 {
            return None;
        }
        let along = (to - from) * (1.0 / long);
        let mut at = s;
        for _ in 0..MOST_CROSSED {
            if let Some(n) = self.normals[at.face] {
                // the face looks out, and its sides go around it by the right-hand rule
                let way = n.cross(along);
                let size = way.len();
                return (size > 0.5).then(|| (way * (1.0 / size), n));
            }
            let other = [1, 2]
                .map(|k| Side::new(at.face, (at.number + k) % 3))
                .into_iter()
                .max_by(|&a, &b| self.long(a).total_cmp(&self.long(b)))?;
            at = self.across(other);
        }
        None
    }

    fn long(&self, s: Side) -> f64 {
        let [a, b] = self.ends(s);
        (b - a).len()
    }

    /// How the surface turns at an edge
    fn turn(&self, s: Side) -> Option<Turn> {
        let (_, n) = self.way_to_face(s)?;
        // seen along the same edge the other way, so its way in is still into that face
        let (way, m) = self.way_to_face(self.across(s))?;
        Some(Turn {
            into: n.dot(way),
            along: n.dot(m),
        })
    }

    /// Whether the material goes more than halfway around an edge
    pub(super) fn has_dent(&self, s: Side) -> bool {
        self.bends[s.face].has(DENT, s.number)
    }

    /// The same for the corner that a side begins at
    pub(super) fn has_pit(&self, s: Side) -> bool {
        self.bends[s.face].has(PIT, s.number)
    }

    /// Whether an edge is part of a curve in coarse pieces, with the material inside of it
    pub(super) fn has_ridge(&self, s: Side) -> bool {
        self.bends[s.face].has(RIDGE, s.number)
    }

    /// The same for the corner that a side begins at
    pub(super) fn has_top(&self, s: Side) -> bool {
        self.bends[s.face].has(TOP, s.number)
    }

    /// The sides that go out from the first corner of a side, all around it, each in the triangle to its left
    pub(super) fn around(&self, s: Side) -> impl Iterator<Item = Side> + '_ {
        let mut next = Some(s);
        std::iter::from_fn(move || {
            let own = next?;
            // the side that comes in at the corner, seen from its other triangle, goes out of it
            let on = self.across(Side::new(own.face, (own.number + 2) % 3));
            next = (on != s).then_some(on);
            Some(own)
        })
    }

    /// Marks each corner from which some way into the material leads away from all that is right beside it, and each one of a
    /// curve in coarse pieces
    fn find_corners(&mut self) {
        let mut is_seen = vec![false; 3 * self.bends.len()];
        for first in 0..is_seen.len() {
            if is_seen[first] {
                continue;
            }
            let first = Side::new(first / 3, first % 3);
            let all: Vec<Side> = self.around(first).collect();
            let bit = if self.is_pointed(first) {
                1 << PIT
            } else if self.is_top(first) {
                1 << TOP
            } else {
                0
            };
            for s in all {
                is_seen[3 * s.face + s.number] = true;
                self.bends[s.face].0 |= bit << s.number;
            }
        }
    }

    fn is_top(&self, s: Side) -> bool {
        if self.around(s).filter(|&e| self.has_ridge(e)).count() < 3 {
            return false;
        }
        let looks = || self.around(s).filter_map(|e| self.normals[e.face]);
        let out = looks().fold(Point::ORIGIN, |all, n| all + n).unit();
        looks().all(|n| n.dot(out) > HALF_BEND)
    }

    fn is_pointed(&self, s: Side) -> bool {
        let at = self.ends(s)[0];
        // a side of a dent is one from both of its triangles
        if self.around(s).filter(|&e| self.has_dent(e)).count() < 3 {
            return false;
        }
        let beside: Vec<Point> = self
            .around(s)
            .map(|e| (self.ends(e)[1] - at).unit())
            .collect();
        let inward = self
            .around(s)
            .filter_map(|e| self.normals[e.face])
            .fold(Point::ORIGIN, |all, n| all - n);
        if inward.len() <= 0.0 {
            return false;
        }
        let mut way = inward.unit();
        // turns the way off whatever it leads toward, until it leads toward nothing
        for _ in 0..64 {
            let Some(&worst) = beside
                .iter()
                .max_by(|a, b| a.dot(way).total_cmp(&b.dot(way)))
            else {
                return false;
            };
            if worst.dot(way) <= 0.0 {
                return true;
            }
            way = way.along(worst, -1.5 * worst.dot(way));
            if way.len() < 1e-6 {
                return false;
            }
            way = way.unit();
        }
        false
    }

    /// Whether all that is right beside a corner is at least as far along a way as the corner itself
    pub(super) fn is_nearest_corner(&self, s: Side, way: Point) -> bool {
        let at = self.ends(s)[0];
        // out of the material at the deepest corner of a dent, and into it at one of a curve. Where it is nearly flat, all
        // beside it is about as far along the way to either side
        let sign = if self.has_pit(s) { 1.0 } else { -1.0 };
        let looks = |e: Side| self.normals[e.face].is_some_and(|n| n.dot(way) * sign > 0.0);
        self.around(s).any(looks)
            && self.around(s).all(|e| {
                let beside = self.ends(e)[1] - at;
                beside.dot(way) >= -EVEN * beside.len() - 4.0 * self.rounding
            })
    }

    /// The same for an edge, whose own direction does not count
    pub(super) fn is_nearest_edge(&self, s: Side, way: Point) -> bool {
        // the way leads out of the material at a dent and into it at a curve
        let sign = if self.has_dent(s) { 1.0 } else { -1.0 };
        self.way_out(s).is_some_and(|out| out.dot(way) * sign > 0.0)
            && [s, self.across(s)].iter().all(|&s| {
                self.way_to_face(s)
                    .is_some_and(|(into, _)| into.dot(way) >= -EVEN)
            })
    }

    /// About where out is at an edge, not of length 1
    ///
    /// Both faces of an edge that hardly bends lead just as well away from a way in as from a way out. This tells them apart
    pub(super) fn way_out(&self, s: Side) -> Option<Point> {
        let (_, own) = self.way_to_face(s)?;
        let (_, other) = self.way_to_face(self.across(s))?;
        Some(own + other)
    }
}

/// How far a way may lead toward a face that it runs along, as a sine
const EVEN: f64 = 1e-6;
