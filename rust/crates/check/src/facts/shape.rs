//! Lines through one mesh, or through several that are measured as if they were one part

use std::cmp::Ordering;
use std::ops::ControlFlow;

use rayon::prelude::*;

use crate::mesh::Triangle;
use crate::overlap::Solid;
use crate::point::{Bounds, Point, axis};
use crate::tree::{Passage, Tree};
use crate::trig::sin_cos;

/// Material that is thinner than this, or air, comes from rounding
pub(super) const SPECK: f64 = 1e-4;

/// Halves that lie on each other are not farther apart than this, in mm
const JOINT: f64 = 1e-3;

/// One mesh, or several that are measured as if they were one part
pub(super) struct Shape<'a> {
    pub solids: Vec<&'a Solid>,
    pub bounds: Bounds,
}

/// Where a line goes through the surface
#[derive(Clone, Copy)]
struct Crossing {
    at: f64,
    /// 1 into the material and -1 out of it
    turn: i64,
    /// How straight it goes, from 0 along the face to 1
    slope: f64,
}

/// A piece of a line. Both ends are in mm along it
#[derive(Clone, Copy, Debug)]
pub(super) struct Span {
    pub from: f64,
    pub to: f64,
}

impl Span {
    /// What any other piece can be joined with
    pub(super) const NOTHING: Self = Self {
        from: f64::INFINITY,
        to: f64::NEG_INFINITY,
    };

    pub(super) fn long(self) -> f64 {
        self.to - self.from
    }

    pub(super) fn has(self, x: f64) -> bool {
        self.from <= x && x <= self.to
    }

    pub(super) fn with(self, x: f64) -> Self {
        Self {
            from: self.from.min(x),
            to: self.to.max(x),
        }
    }
}

/// Smaller numbers first
pub(super) fn upward(a: f64, b: f64) -> Ordering {
    a.partial_cmp(&b).unwrap_or(Ordering::Equal)
}

fn in_order(all: &mut [Crossing]) {
    all.sort_by(|x, y| upward(x.at, y.at).then(y.turn.cmp(&x.turn)));
}

/// Whether a piece of a line meets a box, with room for rounding
fn piece_meets(p: Point, way: Point, piece: Span, b: Bounds) -> bool {
    let mut left = piece;
    for k in 0..3 {
        let (at, d) = (p.part(k), way.part(k));
        let (l, h) = (b.low.part(k) - 1e-6 - at, b.high.part(k) + 1e-6 - at);
        if d.abs() < 1e-12 {
            if !(l <= 0.0 && h >= 0.0) {
                return false;
            }
            continue;
        }
        let (a, b) = (l / d, h / d);
        left = Span {
            from: left.from.max(a.min(b)),
            to: left.to.min(a.max(b)),
        };
    }
    left.from <= left.to
}

impl Tree {
    /// All crossings on a piece of a line, or nothing if it passes too close to an edge to tell
    fn crossings(&self, p: Point, way: Point, piece: Span) -> Option<Vec<Crossing>> {
        let mut out = Vec::new();
        let unclear = self.search_until(
            |b| piece_meets(p, way, piece, *b),
            |_, f| match Passage::of(f, p, way) {
                Passage::Missed => ControlFlow::Continue(()),
                Passage::Unclear => ControlFlow::Break(()),
                Passage::Through { far, turn, sum } => {
                    if !(far < piece.from || far > piece.to) {
                        out.push(Crossing {
                            at: far,
                            turn,
                            slope: sum.abs() / f.cross().len(),
                        });
                    }
                    ControlFlow::Continue(())
                }
            },
        );
        if unclear.is_some() {
            return None;
        }
        in_order(&mut out);
        Some(out)
    }

    /// The same for a line that may move aside by a few microns, until it runs through no edge
    fn crossings_beside(&self, p: Point, way: Point, piece: Span) -> Option<Vec<Crossing>> {
        let u = way.across();
        let v = way.cross(u);
        (0..24).map(f64::from).find_map(|k| {
            let (s, c) = sin_cos(2.399_963 * k);
            let step = 2.1e-4 * k;
            self.crossings(p.along(u, step * c).along(v, step * s), way, piece)
        })
    }

    /// The material along a whole line, in order
    fn material(&self, p: Point, way: Point) -> Vec<Span> {
        let all = Span {
            from: f64::NEG_INFINITY,
            to: f64::INFINITY,
        };
        let mut out = Vec::new();
        if let Some(hits) = self.crossings_beside(p, way, all) {
            let (mut depth, mut start) = (0, 0.0);
            for h in hits {
                if depth <= 0 && depth + h.turn > 0 {
                    start = h.at;
                }
                if depth > 0 && depth + h.turn <= 0 {
                    out.push(Span {
                        from: start,
                        to: h.at,
                    });
                }
                depth += h.turn;
            }
            return joined(out, SPECK);
        }
        // a line that lies in a face all along. The places in between still tell what is there
        let mut stops: Vec<f64> = self
            .triangles
            .iter()
            .flat_map(|f| f.at.map(|q| (q - p).dot(way)))
            .collect();
        stops.sort_by(|a, b| upward(*a, *b));
        for s in stops.array_windows::<2>() {
            let [from, to] = *s;
            if to - from >= SPECK && self.turns(p.along(way, (to + from) / 2.0)) > 0 {
                out.push(Span { from, to });
            }
        }
        joined(out, SPECK)
    }
}

/// Spans in order, with those as one that are no farther apart than `gap`
fn joined(mut spans: Vec<Span>, gap: f64) -> Vec<Span> {
    spans.sort_by(|x, y| upward(x.from, y.from));
    let mut out: Vec<Span> = Vec::new();
    for s in spans {
        match out.last_mut() {
            Some(last) if s.from <= last.to + gap => last.to = last.to.max(s.to),
            _ => out.push(s),
        }
    }
    out.retain(|s| s.long() > SPECK);
    out
}

/// The air between and around the material
pub(super) fn air_of(material: &[Span]) -> Vec<Span> {
    let starts = std::iter::once(f64::NEG_INFINITY).chain(material.iter().map(|m| m.to));
    let ends = material.iter().map(|m| m.from).chain([f64::INFINITY]);
    starts
        .zip(ends)
        .map(|(from, to)| Span { from, to })
        .collect()
}

/// The nearest place on the surface, how far it is, and the way out of the face there
#[derive(Clone, Copy, Debug)]
pub(super) struct Nearest {
    pub at: Point,
    pub far: f64,
    pub out: Point,
}

/// The thinnest wall and where it is, and at how many places it was measured
pub(super) struct Thinnest {
    pub least: Option<(f64, Point)>,
    pub looked: u64,
}

/// How straight a line has to go through the far side of a wall. That is 45 degrees, with a little for rounding
const STRAIGHT: f64 = std::f64::consts::FRAC_1_SQRT_2 - 6.8e-6;

/// How many places of the surface are looked at for thin walls, beside some on every triangle
const WALL_PLACES: u32 = 30_000;

impl<'a> Shape<'a> {
    pub(super) fn new(solids: Vec<&'a Solid>) -> Self {
        let bounds = solids
            .iter()
            .fold(Bounds::NOTHING, |all, s| all.join(s.bounds()));
        Self { solids, bounds }
    }

    /// All triangles, in the order of the files
    pub(super) fn triangles(&self) -> impl Iterator<Item = &'a Triangle> {
        self.solids.iter().flat_map(|s| s.mesh.triangles())
    }

    /// The material along a whole line, in order
    pub(super) fn material(&self, p: Point, way: Point) -> Vec<Span> {
        if let [one] = self.solids.as_slice() {
            return one.tree.material(p, way);
        }
        joined(
            self.solids
                .iter()
                .flat_map(|s| s.tree.material(p, way))
                .collect(),
            JOINT,
        )
    }

    pub(super) fn holds(&self, p: Point) -> bool {
        // between two halves there is a joint without a width
        self.solids.iter().any(|s| s.tree.has_inside(p))
            || self.solids.len() > 1
                && self
                    .material(p, Point::new(0.31, 0.52, 0.79).across())
                    .iter()
                    .any(|x| x.has(0.0))
    }

    pub(super) fn nearest(&self, p: Point) -> Nearest {
        let mut found = Nearest {
            at: p,
            far: f64::INFINITY,
            out: axis(2),
        };
        // a box at just the best distance is still looked into
        let beyond = |far: f64| (far * far).next_up();
        for s in &self.solids {
            let mut best = beyond(found.far);
            s.tree.nearest_first(p, &mut best, |_, f, best| {
                let at = f.nearest(p);
                let far = (at - p).len();
                if far < found.far && f.cross().len() > 0.0 {
                    found = Nearest {
                        at,
                        far,
                        out: f.normal(),
                    };
                    *best = beyond(far);
                }
            });
        }
        found
    }

    /// The triangles that come closer to a place than `reach`
    pub(super) fn around(&self, p: Point, reach: f64) -> Vec<Triangle> {
        let mut out = Vec::new();
        for s in &self.solids {
            s.tree.search(
                |b| b.distance2(p) <= reach * reach,
                |_, f| {
                    if f.distance2(p) <= reach * reach {
                        out.push(*f);
                    }
                },
            );
        }
        out
    }

    /// How thick the wall below a place of the surface is, straight in, or nothing when it is thicker than `most`
    /// or its far side leans by more than 45 degrees
    fn wall_below(&self, p: Point, out: Point, most: f64) -> Option<f64> {
        // the line starts just outside, so that a wall thinner than any step inward is still met
        let lead = 1e-3;
        let piece = Span {
            from: 0.0,
            to: most + lead,
        };
        let mut hits = Vec::new();
        for s in &self.solids {
            hits.extend(s.tree.crossings_beside(p.along(out, lead), -out, piece)?);
        }
        in_order(&mut hits);
        let mut depth = 0;
        for h in hits {
            // beside an inner corner the start lies in the material next to it, which is left before the surface itself
            if h.turn < 0 && depth == 0 {
                continue;
            }
            depth += h.turn;
            if depth == 0 {
                return (h.slope >= STRAIGHT).then_some(h.at - lead);
            }
        }
        None
    }

    /// The thinnest wall, all over or in a box, when it is thinner than `most`
    pub(super) fn thinnest(&self, most: f64, within: Option<Bounds>) -> Thinnest {
        let whole: f64 = self.triangles().map(|t| t.cross().len()).sum();
        let count = f64::from(WALL_PLACES);
        let (mut before, mut done) = (0.0, 0_u32);
        let mut search = ThinSearch {
            shape: self,
            limit: most,
            found: Thinnest {
                least: None,
                looked: 0,
            },
            waiting: Vec::new(),
            room: LEAST_WAITING,
        };
        for t in self.triangles() {
            let (u, v) = t.sides();
            before += t.cross().len();
            let mut places = Vec::new();
            // places spread evenly over the whole surface, and some on every triangle, so that no small dent is missed
            while done < WALL_PLACES && (f64::from(done) + 0.5) / count * whole < before {
                let k = f64::from(done);
                let (r, q) = (
                    (k * 0.754_877_666_246_692_7 + 0.137) % 1.0,
                    (k * 0.569_840_290_998_053_2 + 0.291) % 1.0,
                );
                let (r, q) = if r + q > 1.0 {
                    (1.0 - r, 1.0 - q)
                } else {
                    (r, q)
                };
                places.push(t.at[0].along(u, r).along(v, q));
                done += 1;
            }
            let longest = t.longest();
            if t.cross().len() < 1e-4 * longest {
                continue;
            }
            let middle = t.at[0].along(u, 1.0 / 3.0).along(v, 1.0 / 3.0);
            places.push(middle);
            if longest > 1.0 {
                places.extend(t.at.map(|q| q.along(middle - q, 0.1)));
            }
            let out = t.normal();
            for p in places {
                if within.is_none_or(|b| b.holds(p)) {
                    search.add(p, out);
                }
            }
        }
        search.finish()
    }
}

/// How many places are measured at once at the least and at the most
const LEAST_WAITING: usize = 256;
const MOST_WAITING: usize = 1 << 15;

/// Measures walls one after another in many threads
///
/// A place is only asked for a wall that is thinner than all before it. A line that is shorter meets fewer edges that leave
/// it without an answer, so the limit of each place has to be the one that it has when they are measured in order
struct ThinSearch<'a, 'b> {
    shape: &'a Shape<'b>,
    limit: f64,
    found: Thinnest,
    waiting: Vec<(Point, Point)>,
    room: usize,
}

impl ThinSearch<'_, '_> {
    fn add(&mut self, p: Point, out: Point) {
        self.found.looked += 1;
        self.waiting.push((p, out));
        if self.waiting.len() >= self.room {
            self.measure();
        }
    }

    fn measure(&mut self) {
        let mut left = self.waiting.as_slice();
        while !left.is_empty() {
            let limit = self.limit;
            let thinner = |(i, &(p, out)): (usize, &(Point, Point))| {
                let wall = self.shape.wall_below(p, out, limit);
                wall.filter(|&x| x < limit)
                    .map(|x| (i, x, p.along(out, -x / 2.0)))
            };
            // all before the first one that is thinner were asked with their own limit, and those behind it are asked again
            let Some((i, x, at)) = left.par_iter().enumerate().find_map_first(thinner) else {
                break;
            };
            self.limit = x;
            self.found.least = Some((x, at));
            left = &left[i + 1..];
            self.room = LEAST_WAITING;
        }
        self.waiting.clear();
        self.room = (2 * self.room).min(MOST_WAITING);
    }

    fn finish(mut self) -> Thinnest {
        self.measure();
        self.found
    }
}
