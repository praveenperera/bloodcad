//! The edges of the result, and the triangles that fill what is left of each input triangle

use std::cmp::Ordering;

use super::cross::Hit;
use super::cutout::{Borrowed, Cutout, NearPoint, NearSide, NearTriangle};
use super::which::Which;
use crate::bounds::Bounds;
use crate::clip::{Clipper, EdgeSide, SCANNED, Seam, Weave};
use crate::error::{ShapeError, ShapeErrorKind::Tangled};
use crate::ids::{Id, PointId, Side, Table, id};
use crate::solid::Solid;
use crate::vector::V3;

id! {
    /// The triangle that a piece of the result comes from: those near the other solid, first of the
    /// first solid and then of the second, and one number behind them for all that was left out
    Source
}

/// Which numbers the triangles of both cutouts have as a [`Source`]
#[derive(Clone, Copy, Debug)]
pub(super) struct Sources {
    first: usize,
    second: usize,
}

impl Sources {
    pub(super) fn new(first: &Cutout, second: &Cutout) -> Self {
        Self {
            first: first.triangles.len(),
            second: second.triangles.len(),
        }
    }

    pub(super) fn of(self, which: Which, t: NearTriangle) -> Source {
        Source::new(match which {
            Which::First => t.row(),
            Which::Second => self.first + t.row(),
        })
    }

    /// Stands for the triangles that a cutout left out
    pub(super) fn outside(self) -> Source {
        Source::new(self.first + self.second)
    }
}

/// One edge of the result with the triangles on its left and right
#[derive(Clone, Copy, Debug)]
pub(super) struct Edge {
    from: PointId,
    to: PointId,
    left: Source,
    right: Source,
}

/// A stop on a line where material starts or ends
#[derive(Clone, Copy, Debug)]
struct Stop {
    place: f64,
    vertex: PointId,
    starts: bool,
}

/// The order of two places. Neither is ever no number
fn by_place(a: f64, b: f64) -> Ordering {
    a.partial_cmp(&b).unwrap_or(Ordering::Equal)
}

/// Joins the n-th start with the n-th end along a line
fn pair_stops(stops: &mut [Stop], left: Source, right: Source, edges: &mut Vec<Edge>) {
    stops.sort_by(|a, b| {
        b.starts
            .cmp(&a.starts)
            .then(by_place(a.place, b.place))
            .then(a.vertex.cmp(&b.vertex))
    });
    let (starts, ends) = stops.split_at(stops.len() / 2);
    edges.extend(starts.iter().zip(ends).map(|(a, b)| Edge {
        from: a.vertex,
        to: b.vertex,
        left,
        right,
    }));
}

/// Which points of an input survive, and how often. A negative count faces the other way
pub(super) struct Kept {
    pub(super) times: Table<NearPoint, i32>,
    /// The number of the first copy
    first: Table<NearPoint, PointId>,
}

impl Kept {
    /// Adds the copies to the points of the result, as they are and with the hair
    pub(super) fn new(
        times: Table<NearPoint, i32>,
        (at, nudged): (&Table<NearPoint, V3>, &Table<NearPoint, V3>),
        points: &mut ResultPoints,
    ) -> Self {
        let first = times
            .numbered()
            .map(|(v, &n)| points.add(at[v], nudged[v], n))
            .collect();
        Self { times, first }
    }

    /// The copies of a point
    fn copies(&self, v: NearPoint) -> impl Iterator<Item = PointId> + use<> {
        copies(self.first[v], self.times[v])
    }
}

/// The numbers of so many points from the first one on, whichever way they face
fn copies(first: PointId, times: i32) -> impl Iterator<Item = PointId> + use<> {
    let row = first.row();
    (row..row + times.unsigned_abs() as usize).map(PointId::new)
}

/// The points of the result
#[derive(Default)]
pub(super) struct ResultPoints {
    pub(super) at: Table<PointId, V3>,
    /// The same points with the hair, where the outlines of all faces are free of crossings and
    /// contacts
    pub(super) nudged: Table<PointId, V3>,
}

impl ResultPoints {
    /// Adds a point as often as `times` says, and gives the number of the first one
    fn add(&mut self, at: V3, nudged: V3, times: i32) -> PointId {
        let first = PointId::new(self.at.len());
        for _ in 0..times.unsigned_abs() {
            self.at.push(at);
            self.nudged.push(nudged);
        }
        first
    }

    /// Adds the points of crossings, and gives the number of the first one of each
    pub(super) fn add_hits(&mut self, hits: &[Hit]) -> Vec<PointId> {
        hits.iter()
            .map(|h| self.add(h.at, h.nudged, h.change))
            .collect()
    }
}

/// A stop on the line where a triangle of the first solid meets one of the second
#[derive(Clone, Copy, Debug)]
struct Trace {
    first: NearTriangle,
    second: NearTriangle,
    vertex: PointId,
    starts: bool,
}

/// A side of a triangle that was left out, where the surface goes on from a cut one
#[derive(Clone, Copy, Debug)]
pub(super) struct Rim {
    /// The side of the edge that belongs to it
    pub(super) edge: EdgeSide,
    pub(super) of: Which,
    pub(super) side: Side,
}

/// The edges between the triangles so far, with the ends of those between two solids and the sides
/// that copies take
#[derive(Default)]
pub(super) struct Edges {
    pub(super) all: Vec<Edge>,
    traces: Vec<Trace>,
    pub(super) rims: Vec<Rim>,
}

/// What cutting the edges of one solid needs to know
pub(super) struct Cutting<'a> {
    pub(super) which: Which,
    pub(super) near: &'a Cutout,
    pub(super) whole: &'a Solid,
    /// The points of the cutout with the hair
    pub(super) at: &'a Table<NearPoint, V3>,
    pub(super) kept: &'a Kept,
    pub(super) hits: &'a [Hit],
    /// The number of the first point of each hit
    pub(super) hit_points: &'a [PointId],
    /// How often a point counts for each time that the other solid surrounds it
    pub(super) sign: i32,
    pub(super) sources: Sources,
    pub(super) points: &'a ResultPoints,
}

impl Cutting<'_> {
    /// Splits the edges of the solid at the crossings and keeps the parts that survive
    ///
    /// They come in the order that the edges have in the whole solid, as this decides where the
    /// clipper starts
    pub(super) fn run(&self, edges: &mut Edges) {
        let near = self.near;
        let mut hits = self.hits.iter().zip(self.hit_points).peekable();
        let mut borrowed = near.borrowed(self.whole).into_iter().peekable();
        let mut stops = Vec::new();
        for h in near.corners.ids() {
            let here = near.side_in_whole(h);
            while let Some(b) = borrowed.next_if(|b| b.there < here) {
                self.borrow(b, edges);
            }
            if !near.leads(h) {
                continue;
            }
            let (from, to) = (near.corners[h], near.corners[h.after()]);
            let left = self.sources.of(self.which, h.triangle());
            if hits.peek().is_none_or(|(hit, _)| hit.edge != h) {
                self.keep_whole(h, edges);
                continue;
            }
            let across = near.pair[h]
                .expect("no crossing comes near a rim")
                .triangle();
            let right = self.sources.of(self.which, across);
            stops.clear();
            let line = self.at[to] - self.at[from];
            for (v, starts) in [(from, true), (to, false)] {
                let place = line.dot(self.at[v]);
                let starts = starts == (self.kept.times[v] > 0);
                stops.extend(self.kept.copies(v).map(|vertex| Stop {
                    place,
                    vertex,
                    starts,
                }));
            }
            while let Some((hit, &first)) = hits.next_if(|(hit, _)| hit.edge == h) {
                let change = self.sign * hit.change;
                for vertex in copies(first, change) {
                    let starts = change < 0;
                    stops.push(Stop {
                        place: line.dot(self.points.nudged[vertex]),
                        vertex,
                        starts,
                    });
                    // where the edge ends, its left triangle goes on along the line between the two
                    // solids
                    edges.traces.extend(self.traces(
                        [h.triangle(), across],
                        hit.face,
                        vertex,
                        starts,
                    ));
                }
            }
            pair_stops(&mut stops, left, right, &mut edges.all);
        }
        for b in borrowed {
            self.borrow(b, edges);
        }
    }

    /// The lines between two solids that start or end where an edge between two triangles of this
    /// one passes through `face`
    fn traces(
        &self,
        [own, across]: [NearTriangle; 2],
        face: NearTriangle,
        vertex: PointId,
        starts: bool,
    ) -> [Trace; 2] {
        let trace = |first, second, starts| Trace {
            first,
            second,
            vertex,
            starts,
        };
        match self.which {
            Which::First => [trace(own, face, !starts), trace(across, face, starts)],
            Which::Second => [trace(face, own, starts), trace(face, across, !starts)],
        }
    }

    /// Adds an edge that nothing crosses
    fn keep_whole(&self, h: NearSide, edges: &mut Edges) {
        let near = self.near;
        let (from, to) = (near.corners[h], near.corners[h.after()]);
        let left = self.sources.of(self.which, h.triangle());
        let right = near.pair[h].map_or(self.sources.outside(), |g| {
            self.sources.of(self.which, g.triangle())
        });
        let times = self.kept.times[from];
        for (a, b) in copies(self.kept.first[from], times).zip(copies(self.kept.first[to], times)) {
            if near.pair[h].is_none() {
                edges.rims.push(Rim {
                    edge: EdgeSide::new(edges.all.len(), true),
                    of: self.which,
                    side: self.whole.pair()[near.side_in_whole(h)],
                });
            }
            let (from, to) = if times > 0 { (a, b) } else { (b, a) };
            edges.all.push(Edge {
                from,
                to,
                left,
                right,
            });
        }
    }

    /// Adds an edge that a left-out triangle stands for. No crossing comes near one
    fn borrow(&self, b: Borrowed, edges: &mut Edges) {
        let near = self.near;
        let (from, to) = (near.corners[b.here.after()], near.corners[b.here]);
        if self.kept.times[from] == 0 {
            return;
        }
        edges.rims.push(Rim {
            edge: EdgeSide::new(edges.all.len(), false),
            of: self.which,
            side: b.there,
        });
        edges.all.push(Edge {
            from: self.kept.first[from],
            to: self.kept.first[to],
            left: self.sources.outside(),
            right: self.sources.of(self.which, b.here.triangle()),
        });
    }
}

impl Edges {
    /// Turns the stops between pairs of triangles into edges
    pub(super) fn trace(&mut self, sources: Sources, points: &ResultPoints) {
        self.traces.sort_by_key(|t| (t.first, t.second, t.vertex));
        let mut stops = Vec::new();
        for line in self
            .traces
            .chunk_by(|a, b| (a.first, a.second) == (b.first, b.second))
        {
            // the longest direction orders the stops with the least rounding
            let at = |t: &Trace| points.nudged[t.vertex];
            let d = line.iter().fold(Bounds::NONE, |b, t| b.with(at(t))).size();
            let along = |p: V3| {
                if d.x >= d.y && d.x >= d.z {
                    p.x
                } else if d.y >= d.z {
                    p.y
                } else {
                    p.z
                }
            };
            stops.clear();
            stops.extend(line.iter().map(|t| Stop {
                place: along(at(t)),
                vertex: t.vertex,
                starts: t.starts,
            }));
            pair_stops(
                &mut stops,
                sources.of(Which::First, line[0].first),
                sources.of(Which::Second, line[0].second),
                &mut self.all,
            );
        }
    }
}

/// Faces with more sides than this look for the next one in a sorted list
const FEW_SIDES: usize = 16;

/// The sides of the edges around each input triangle. The front of an edge runs along it with its
/// left triangle, and the back the other way with the right one
pub(super) struct Rings<'a> {
    edges: &'a [Edge],
    first: Table<Source, u32>,
    sides: Vec<EdgeSide>,
}

impl<'a> Rings<'a> {
    pub(super) fn new(edges: &'a [Edge], sources: Sources) -> Self {
        let count = sources.outside().row() + 1;
        let mut first: Table<Source, u32> = Table::filled(count + 1, 0);
        let behind = |s: Source| Source::new(s.row() + 1);
        for e in edges {
            first[behind(e.left)] += 1;
            first[behind(e.right)] += 1;
        }
        for s in (0..count).map(Source::new) {
            let before = first[s];
            first[behind(s)] += before;
        }
        let mut next = first.clone();
        let mut sides = vec![EdgeSide::new(0, false); 2 * edges.len()];
        for (i, e) in edges.iter().enumerate() {
            for (source, back) in [(e.left, false), (e.right, true)] {
                sides[next[source] as usize] = EdgeSide::new(i, back);
                next[source] += 1;
            }
        }
        Self {
            edges,
            first,
            sides,
        }
    }

    /// The point where a side starts
    fn start(&self, side: EdgeSide) -> PointId {
        let e = &self.edges[side.edge()];
        if side.is_back() { e.to } else { e.from }
    }

    /// Cuts what is left of one input triangle into triangles
    ///
    /// The sides close to loops, as the answers about crossings belong to one pair of solids. Should
    /// they ever contradict each other, this refuses the pair, and another hair is tried
    pub(super) fn fill(
        &self,
        source: Source,
        points: &Table<PointId, V3>,
        normal: V3,
        clipper: &mut Clipper,
        weave: &mut Weave,
    ) -> Result<(), ShapeError> {
        let end = Source::new(source.row() + 1);
        let sides = &self.sides[self.first[source] as usize..self.first[end] as usize];
        let n = sides.len();
        if n == 0 {
            return Ok(());
        }
        clipper.clear();
        // each point starts one side of a face and ends one, so points alone link the sides
        let mut starts = Vec::new();
        if n > FEW_SIDES {
            starts.extend(sides.iter().enumerate().map(|(i, &s)| (self.start(s), i)));
            starts.sort_unstable();
        }
        let mut follower = Vec::with_capacity(n);
        for &side in sides {
            let (from, to) = (self.start(side), self.start(side.across()));
            let next = if n > FEW_SIDES {
                let at = starts.partition_point(|&(p, _)| p < to);
                starts.get(at).filter(|&&(p, _)| p == to).map(|&(_, i)| i)
            } else {
                sides.iter().rposition(|&s| self.start(s) == to)
            };
            let next = next.ok_or_else(|| Tangled.at(points[to]))?;
            follower.push(next);
            let at = points[from].without_axis_of(normal);
            clipper.add(at, from, Seam::Edge(side.across()), next);
        }
        clipper.close_loops(&follower, |_| true);
        clipper.clip(weave, SCANNED)?;
        Ok(())
    }
}

#[cfg(test)]
mod balance;
#[cfg(test)]
mod tests;
