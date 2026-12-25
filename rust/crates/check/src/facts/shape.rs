//! Lines through one mesh, or through several that are measured as if they were one part

use std::cmp::Ordering;
use std::ops::ControlFlow;

use crate::mesh::Triangle;
use crate::overlap::Solid;
use crate::point::{Bounds, Point, axis};
use crate::tree::{Passage, Tree};
use crate::trig::sin_cos;

/// Material that is thinner than this, or air, comes from rounding
pub(super) const SPECK: f64 = 1e-4;

/// Halves that lie on each other are not farther apart than this, in mm
pub(super) const JOINT: f64 = 1e-3;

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
                Passage::Through { far, turn, .. } => {
                    if !(far < piece.from || far > piece.to) {
                        out.push(Crossing { at: far, turn });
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
}
