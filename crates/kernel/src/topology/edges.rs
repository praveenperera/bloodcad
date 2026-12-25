//! The borders between faces, from corner to corner

use std::collections::HashMap;
use std::f64::consts::PI;
use std::fmt;

use super::faces::{FACE_FLAT, FaceGroup};
use super::short::{Short, ShortPlace};
use super::{EdgeId, FaceId, Grouping, VertexId, angle_between};
use crate::chosen::ChosenEdges;
use crate::ids::{PointId, Side, Table, Triangle};
use crate::inspect_error::{
    InspectError,
    InspectErrorKind::{BadNumber, NoLength},
};
use crate::moments::Moments;
use crate::plane::Direction;
use crate::solid::Solid;
use crate::vector::{ORIGIN, V3, v3};

/// A border may turn by this much between two mesh edges and still be one edge, in degrees
const EDGE_TURN: f64 = 30.0;

/// Fewer points than this prove no circle, as three always lie on one
const ROUND_POINTS: usize = 5;

/// What an edge looks like
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EdgeKind {
    /// All its points lie on one line
    Straight {
        /// The way that the edge runs
        along: Direction,
    },
    /// Part of a circle, or a whole one
    Round {
        /// The middle of the circle
        center: V3,
        /// The edge runs counterclockwise around it, seen from its tip
        axis: Direction,
        /// The distance of its points from the center
        radius: f64,
        /// Whether it goes all the way around
        whole: bool,
    },
    /// Any other curve
    Curved,
}

/// One edge of a solid: the border between two faces, from corner to corner
///
/// A border that closes without a corner, such as the rim of a cylinder, is one edge too
#[derive(Clone, Debug, PartialEq)]
pub struct Edge {
    of: Grouping,
    id: EdgeId,
    /// Mesh sides along the edge, with the first face on their left
    sides: Vec<Side>,
    /// The same mesh edges, each by its leading side
    leaders: Vec<Side>,
    path: Vec<V3>,
    kind: EdgeKind,
    length: f64,
    angle: f64,
    /// The lower number first
    faces: [FaceId; 2],
    ends: Option<[VertexId; 2]>,
    is_reversed: bool,
}

/// A point where three or more edges meet, or where an edge turns sharply
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    of: Grouping,
    id: VertexId,
    at: V3,
    point: PointId,
}

impl Vertex {
    pub(super) fn new(s: &Solid, of: Grouping, id: VertexId, point: PointId) -> Self {
        Self {
            of,
            id,
            at: s.points()[point],
            point,
        }
    }

    pub(super) fn grouping(&self) -> Grouping {
        self.of
    }

    /// Its number in the topology it came from
    pub fn id(&self) -> VertexId {
        self.id
    }

    /// Whether two values are the same corner of equal solids that fall into the same faces
    pub fn is_same(&self, other: &Self) -> bool {
        self.of == other.of && self.id == other.id
    }

    /// The place of the corner
    pub fn at(&self) -> V3 {
        self.at
    }

    /// The point of the solid that it is
    pub fn point(&self) -> PointId {
        self.point
    }
}

impl fmt::Display for Vertex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "corner at {}", ShortPlace(self.at))
    }
}

/// What it is and where, since a curve can have thousands of points
impl fmt::Display for Edge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            EdgeKind::Straight { .. } => f.write_str("straight edge"),
            EdgeKind::Round { radius, .. } => {
                write!(f, "round edge with a radius of {} mm", Short(radius))
            }
            EdgeKind::Curved => f.write_str("curved edge"),
        }?;
        let (length, degrees) = (Short(self.length), Short(self.angle));
        let (a, b) = (ShortPlace(self.start()), ShortPlace(self.end()));
        write!(
            f,
            ", {length} mm from {a} to {b}, {degrees} degrees through the material"
        )
    }
}

impl Edge {
    /// Measures an edge that was traced
    pub(super) fn new(
        s: &Solid,
        of: Grouping,
        id: EdgeId,
        traced: &TracedEdge,
        face_of: &Table<Triangle, FaceId>,
    ) -> Self {
        let TracedEdge { sides, ends } = traced;
        let along = |h: Side| s.corner(h.after()) - s.corner(h);
        let (first, last) = (sides[0], sides[sides.len() - 1]);
        let mut path: Vec<V3> = sides.iter().map(|&h| s.corner(h)).collect();
        if ends.is_some() {
            path.push(s.corner(last.after()));
        }
        let mut length = 0.0;
        let mut longest = first;
        for &h in sides {
            let n = along(h).len();
            length += n;
            if n > along(longest).len() {
                longest = h;
            }
        }
        Self {
            of,
            id,
            kind: kind_of(&path, ends.is_none()),
            sides: sides.clone(),
            leaders: sides.iter().map(|&h| s.leader(h)).collect(),
            path,
            length,
            angle: s.angle_at(longest),
            faces: [
                face_of[first.triangle()],
                face_of[s.pair()[first].triangle()],
            ],
            ends: *ends,
            is_reversed: false,
        }
    }

    pub(super) fn grouping(&self) -> Grouping {
        self.of
    }

    /// Its number in the topology it came from
    pub fn id(&self) -> EdgeId {
        self.id
    }

    /// The faces on both sides, the lower number first
    pub fn face_ids(&self) -> [FaceId; 2] {
        self.faces
    }

    /// The face on the other side of the one with this number
    pub(crate) fn beyond(&self, f: FaceId) -> FaceId {
        let [a, b] = self.faces;
        if a == f { b } else { a }
    }

    /// The corners at its start and end, or `None` when it closes without a corner
    pub fn end_ids(&self) -> Option<[VertexId; 2]> {
        self.ends
    }

    /// The mesh sides along it, with the face of the lower number on their left
    pub(crate) fn sides(&self) -> &[Side] {
        &self.sides
    }

    /// The leading side of each mesh edge along it, as selections hold them
    pub(super) fn leaders(&self) -> &[Side] {
        &self.leaders
    }

    /// Whether two values are the same edge of equal solids that fall into the same faces
    pub fn is_same(&self, other: &Self) -> bool {
        self.of == other.of && self.id == other.id
    }

    /// What the edge looks like
    pub fn kind(&self) -> EdgeKind {
        self.kind
    }

    /// Length in mm, along the facets
    pub fn length(&self) -> f64 {
        self.length
    }

    /// The angle through the material between both faces, in degrees and measured at the longest
    /// piece
    ///
    /// It is 90 at the edge of a box and 270 at an inner corner
    pub fn angle(&self) -> f64 {
        self.angle
    }

    /// Whether the edge sticks out, as on a box
    pub fn is_convex(&self) -> bool {
        self.angle < 180.0
    }

    /// Whether the edge has no ends
    pub fn is_closed(&self) -> bool {
        self.ends.is_none()
    }

    /// The points along the edge. A closed edge does not repeat its first point
    pub fn points(&self) -> &[V3] {
        &self.path
    }

    /// The point where the edge starts. A closed edge starts and ends in one point
    pub fn start(&self) -> V3 {
        self.path[0]
    }

    /// The point where the edge ends
    pub fn end(&self) -> V3 {
        if self.is_closed() {
            self.path[0]
        } else {
            self.path[self.path.len() - 1]
        }
    }

    /// The same edge walked the other way
    #[must_use]
    pub fn reversed(&self) -> Self {
        let kind = match self.kind {
            EdgeKind::Straight { along } => EdgeKind::Straight {
                along: along.reversed(),
            },
            EdgeKind::Round {
                center,
                axis,
                radius,
                whole,
            } => EdgeKind::Round {
                center,
                axis: axis.reversed(),
                radius,
                whole,
            },
            EdgeKind::Curved => EdgeKind::Curved,
        };
        Self {
            path: self.path.iter().rev().copied().collect(),
            kind,
            ends: self.ends.map(|[a, b]| [b, a]),
            is_reversed: !self.is_reversed,
            ..self.clone()
        }
    }

    /// Whether the edge runs against the way it was found
    pub fn is_reversed(&self) -> bool {
        self.is_reversed
    }

    /// The edge as a selection for operations such as rounding
    pub fn chosen(&self) -> ChosenEdges {
        ChosenEdges::new(self.of.solid, self.leaders.clone()).expect("an edge has a side")
    }

    /// The balance point of the edge as a thin wire
    pub fn center(&self) -> V3 {
        let first = self.path[0];
        // cut off decimals can put both ends of a short edge at one place
        if self.length == 0.0 {
            return first;
        }
        let sum = self.pieces().fold(ORIGIN, |sum, [a, b]| {
            let d = b - a;
            sum + (a - first + d * 0.5) * d.len()
        });
        first + sum * (1.0 / self.length)
    }

    /// The place at `part` of the way along the edge, from 0 to 1
    pub fn point_at(&self, part: f64) -> Result<V3, InspectError> {
        let (i, rest) = self.piece_at(part)?;
        Ok(self.path[i] + self.piece(i).unit() * rest)
    }

    /// The direction of travel at `part` of the way along the edge
    ///
    /// Inside a facet it is the direction of the facet, and at a point between two facets the mean
    /// of both. Where the edge turns right back, it is the way on from there. Fails with `NoLength`
    /// for an edge whose ends the cut off decimals of a file put at one place
    pub fn tangent_at(&self, part: f64) -> Result<Direction, InspectError> {
        let (i, rest) = self.piece_at(part)?;
        let n = self.piece_count();
        let here = self.piece(i);
        let slack = 1e-9 * self.length;
        let other = if rest <= slack && (i > 0 || self.is_closed()) {
            self.piece((i + n - 1) % n)
        } else if rest >= here.len() - slack && (i + 1 < n || self.is_closed()) {
            self.piece((i + 1) % n)
        } else {
            here
        };
        // a file with few decimals can leave a piece without a length
        [here.unit() + other.unit(), here, other]
            .into_iter()
            .map(V3::unit)
            .find(|way| way.len() > 0.0)
            .map(Direction::of_unit)
            .ok_or_else(|| NoLength.at(self.path[i]))
    }

    fn piece_count(&self) -> usize {
        self.path.len() - usize::from(!self.is_closed())
    }

    fn piece(&self, i: usize) -> V3 {
        self.path[(i + 1) % self.path.len()] - self.path[i]
    }

    /// The straight pieces in order, each with both ends
    pub(crate) fn pieces(&self) -> impl Iterator<Item = [V3; 2]> {
        let next = |i: usize| self.path[(i + 1) % self.path.len()];
        (0..self.piece_count()).map(move |i| [self.path[i], next(i)])
    }

    /// The piece at a part of the length, and how far into it that is
    fn piece_at(&self, part: f64) -> Result<(usize, f64), InspectError> {
        if !(0.0..=1.0).contains(&part) {
            return Err(BadNumber.into());
        }
        let mut left = part * self.length;
        let last = self.piece_count() - 1;
        for i in 0..last {
            let n = self.piece(i).len();
            if left < n {
                return Ok((i, left));
            }
            left -= n;
        }
        Ok((last, left.min(self.piece(last).len())))
    }
}

/// An edge as a row of mesh sides, before anything about it is measured
pub(super) struct TracedEdge {
    /// At least one
    pub(super) sides: Vec<Side>,
    pub(super) ends: Option<[VertexId; 2]>,
}

/// All edges of a solid, and the points where they end
pub(super) struct Traced {
    pub(super) edges: Table<EdgeId, TracedEdge>,
    pub(super) tips: Table<VertexId, PointId>,
    /// Which mesh sides have another face on their other side
    pub(super) on: Table<Side, bool>,
}

/// Mesh sides that lie on the border between two faces
pub(super) struct Borders<'a> {
    solid: &'a Solid,
    faces: &'a Table<FaceId, FaceGroup>,
    face_of: &'a Table<Triangle, FaceId>,
    on: Table<Side, bool>,
    /// How many borders meet at each point
    at_point: Table<PointId, u32>,
}

/// Which mesh sides have another face on their other side
pub(super) fn border_sides(s: &Solid, face_of: &Table<Triangle, FaceId>) -> Table<Side, bool> {
    s.pair()
        .numbered()
        .map(|(h, &other)| face_of[h.triangle()] != face_of[other.triangle()])
        .collect()
}

/// The next side along the border of the face on the left of `h`
pub(super) fn next_along(s: &Solid, on: &Table<Side, bool>, h: Side) -> Side {
    let mut k = h.after();
    while !on[k] {
        k = s.pair()[k].after();
    }
    k
}

impl<'a> Borders<'a> {
    pub(super) fn new(
        solid: &'a Solid,
        faces: &'a Table<FaceId, FaceGroup>,
        face_of: &'a Table<Triangle, FaceId>,
    ) -> Self {
        let on = border_sides(solid, face_of);
        let mut at_point = Table::filled(solid.points().len(), 0);
        for (h, _) in on.numbered().filter(|&(_, &is_on)| is_on) {
            at_point[solid.corners()[h]] += 1;
        }
        Self {
            solid,
            faces,
            face_of,
            on,
            at_point,
        }
    }

    fn face_left_of(&self, h: Side) -> FaceId {
        self.face_of[h.triangle()]
    }

    fn face_right_of(&self, h: Side) -> FaceId {
        self.face_of[self.solid.pair()[h].triangle()]
    }

    fn next(&self, h: Side) -> Side {
        next_along(self.solid, &self.on, h)
    }

    /// Whether an edge ends where side `h` hands over to `next`
    fn ends_between(&self, h: Side, next: Side) -> bool {
        let s = self.solid;
        if self.at_point[s.corners()[next]] != 2 {
            return true;
        }
        // two known surfaces that cross at an angle share a line without a corner, however coarse
        // its pieces are
        let at = s.corner(next);
        let outward = |f: FaceId| self.faces[f].known_outward(at);
        let both = outward(self.face_left_of(next)).zip(outward(self.face_right_of(next)));
        if both.is_some_and(|(n, m)| n.cross(m).len() > 1e-3) {
            return false;
        }
        let along = |h: Side| s.corner(h.after()) - s.corner(h);
        angle_between(along(h), along(next)) > EDGE_TURN * PI / 180.0
    }

    /// Collects the edges and corners between the faces
    pub(super) fn trace(self) -> Traced {
        let s = self.solid;
        let mut edges = Table::new();
        let mut tips: Table<VertexId, PointId> = Table::new();
        let mut vertex_of: HashMap<PointId, VertexId> = HashMap::new();
        let mut seen: Table<Side, bool> = Table::filled(s.corners().len(), false);
        // edges with ends first, so that what is left has none
        for wants_closed in [false, true] {
            for h in s.corners().ids() {
                // both sides name the same edge, and the lower face leads
                if !self.on[h] || seen[h] || self.face_left_of(h) > self.face_right_of(h) {
                    continue;
                }
                if !wants_closed {
                    let from = s.pair()[self.next(s.pair()[h])];
                    // `from` arrives at the start of `h` when only these two meet there
                    if self.at_point[s.corners()[h]] == 2 && !self.ends_between(from, h) {
                        continue;
                    }
                }
                let mut sides = vec![h];
                seen[h] = true;
                let mut last = h;
                loop {
                    let next = self.next(last);
                    if self.ends_between(last, next) || next == h {
                        break;
                    }
                    sides.push(next);
                    seen[next] = true;
                    last = next;
                }
                let ends = (!wants_closed).then(|| {
                    [s.corners()[h], s.corners()[last.after()]]
                        .map(|p| *vertex_of.entry(p).or_insert_with(|| tips.push(p)))
                });
                edges.push(TracedEdge { sides, ends });
            }
        }
        Traced {
            edges,
            tips,
            on: self.on,
        }
    }
}

impl Solid {
    /// The angle through the material at a mesh side, in degrees
    pub(crate) fn angle_at(&self, h: Side) -> f64 {
        let n = self.normal(h.triangle());
        let m = self.normal(self.pair()[h].triangle());
        let turn = angle_between(n, m) * 180.0 / PI;
        if n.cross(m).dot(self.corner(h.after()) - self.corner(h)) >= 0.0 {
            180.0 - turn
        } else {
            180.0 + turn
        }
    }
}

/// What the points along an edge show
pub(crate) fn kind_of(path: &[V3], is_closed: bool) -> EdgeKind {
    let from = path[0];
    let line = path[path.len() - 1] - from;
    if !is_closed && line.len() > 0.0 {
        let along = line.unit();
        if path
            .iter()
            .all(|&p| (p - from).cross(along).len() <= FACE_FLAT)
        {
            return EdgeKind::Straight {
                along: Direction::of_unit(along),
            };
        }
    }
    circle_through(path, is_closed).unwrap_or(EdgeKind::Curved)
}

/// The circle that all points of a path lie on, if they prove one
fn circle_through(path: &[V3], is_closed: bool) -> Option<EdgeKind> {
    if path.len() < ROUND_POINTS {
        return None;
    }
    let from = path[0];
    let count = path.len() as f64;
    let next = |i: usize| path[(i + 1) % path.len()];
    let mean = path
        .iter()
        .fold(ORIGIN, |mean, &p| mean + (p - from) * (1.0 / count));
    let own = |p: V3| p - from - mean;
    let mut spread = Moments::default();
    for &p in path {
        spread.add(own(p), 1.0);
    }
    let [u, v, w] = spread.main_axes().map(|a| a.axis);
    let turned = (0..path.len()).fold(ORIGIN, |sum, i| sum + own(path[i]).cross(own(next(i))));
    let axis = if turned.dot(w) < 0.0 { w * -1.0 } else { w };
    let square = path.iter().fold(0.0, |sum, &p| {
        let d = own(p);
        sum + d.dot(d) / count
    });
    let mut fit = Moments::default();
    let mut right = ORIGIN;
    for &p in path {
        let d = own(p);
        let flat = v3(d.dot(u), d.dot(v), 0.0);
        fit.add(flat, 2.0);
        right = right + flat * (d.dot(d) - square);
    }
    fit.zz = 1.0;
    let c = fit.solve(right)?;
    let center = from + mean + u * c.x + v * c.y;
    let (mut low, mut high, mut widest) = (f64::INFINITY, 0f64, 0f64);
    for (i, &p) in path.iter().enumerate() {
        let d = p - center;
        if d.dot(axis).abs() > FACE_FLAT {
            return None;
        }
        low = low.min(d.len());
        high = high.max(d.len());
        if i + 1 < path.len() || is_closed {
            widest = widest.max((next(i) - p).len());
        }
    }
    // a cut through a facet leaves points between the arc and its chord
    let sag = widest * widest / (8.0 * high);
    (high - low <= 1.1 * sag + FACE_FLAT).then_some(EdgeKind::Round {
        center,
        axis: Direction::of_unit(axis),
        radius: high,
        whole: is_closed,
    })
}
