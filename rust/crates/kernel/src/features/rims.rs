//! What the faces of a solid meet around them, and how far they reach along and around an axis

use std::cmp::Ordering;
use std::collections::HashSet;
use std::f64::consts::{PI, TAU};

use crate::ids::{Side, Table, Triangle};
use crate::plane::{Axis, Direction};
use crate::surface::Surface;
use crate::surface::beside::AxisView;
use crate::topology::{Edge, EdgeId, EdgeKind, Face, FaceId, Topology, VertexId, angle_between};
use crate::trig::{atan2, cos, sin};
use crate::vector::{V3, v3};

use super::NEAR;

/// Two surfaces that meet at less than this many degrees run into each other. The rounding of a file
/// tilts small ones
const SMOOTH: f64 = 2.5;

/// The same where only facets tell the direction
const SMOOTH_FACETS: f64 = 12.0;

/// The border of a face to one neighbor, as the surfaces of both see it
#[derive(Clone, Copy, Debug)]
pub(super) struct FaceRim {
    pub(super) edge: EdgeId,
    /// The face on the other side
    pub(super) other: FaceId,
    /// The angle between both surfaces, in degrees
    pub(super) turn: f64,
    /// Whether it sticks out
    pub(super) convex: bool,
    /// Whether one surface runs into the other
    pub(super) smooth: bool,
}

/// One of the two ends along an axis
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum End {
    Low,
    High,
}

impl End {
    /// 1 on the way along the axis, and -1 against it
    pub(super) fn sign(self) -> f64 {
        match self {
            Self::Low => -1.0,
            Self::High => 1.0,
        }
    }
}

/// How far something reaches along an axis, from its point
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Reach {
    pub(super) low: f64,
    pub(super) high: f64,
}

impl Reach {
    const NONE: Self = Self {
        low: f64::INFINITY,
        high: f64::NEG_INFINITY,
    };

    /// How far some places along a line reach
    pub(super) fn over(places: impl IntoIterator<Item = f64>) -> Self {
        places
            .into_iter()
            .fold(Self::NONE, |r, x| r.with(Self { low: x, high: x }))
    }

    /// Both together, with what lies between them
    pub(super) fn with(self, b: Self) -> Self {
        Self {
            low: self.low.min(b.low),
            high: self.high.max(b.high),
        }
    }

    pub(super) fn at(self, end: End) -> f64 {
        match end {
            End::Low => self.low,
            End::High => self.high,
        }
    }

    pub(super) fn size(self) -> f64 {
        self.high - self.low
    }

    pub(super) fn middle(self) -> f64 {
        (self.low + self.high) / 2.0
    }
}

/// One end of a row of upright walls
#[derive(Clone, Debug)]
pub(super) struct WallEnd {
    /// Where it is along the axis
    pub(super) place: f64,
    /// What the walls meet there
    pub(super) touching: Vec<FaceRim>,
}

/// Both ends of a row of upright walls
#[derive(Clone, Debug)]
pub(super) struct WallEnds {
    pub(super) low: WallEnd,
    pub(super) high: WallEnd,
}

impl WallEnds {
    pub(super) fn at(&self, end: End) -> &WallEnd {
        match end {
            End::Low => &self.low,
            End::High => &self.high,
        }
    }
}

/// A rim between both ends of a wall, and how far it reaches
struct Between {
    rim: FaceRim,
    reach: Reach,
}

/// The rims of every face of a solid
pub(super) struct Rims<'t, 's> {
    pub(super) t: &'t Topology<'s>,
    of: Table<FaceId, Vec<FaceRim>>,
}

impl Topology<'_> {
    fn side_length(&self, h: Side) -> f64 {
        let s = self.solid();
        (s.corner(h.after()) - s.corner(h)).len()
    }

    /// The angle in degrees between the faces beside a triangle side at a place, and whether the
    /// surfaces of both tell it
    fn turn_beside(&self, h: Side, p: V3) -> (f64, bool) {
        let s = self.solid();
        let [one, two] = [h, s.pair()[h]].map(|h| {
            let t = h.triangle();
            let known = self.faces()[self.face_of()[t]].surface().outward_beside(p);
            (known.map_or_else(|| s.normal(t), Direction::vector), known)
        });
        let turn = angle_between(one.0, two.0) * 180.0 / PI;
        (turn, one.1.is_some() && two.1.is_some())
    }

    /// How far some faces reach along an axis, from its point
    pub(super) fn reach_along(&self, faces: &[FaceId], axis: Axis) -> Reach {
        let (s, way) = (self.solid(), axis.direction.vector());
        let corners = faces
            .iter()
            .flat_map(|&f| self.faces()[f].triangles())
            .flat_map(|&t| s.triangle(t));
        Reach::over(corners.map(|p| (p - axis.through).dot(way)))
    }

    /// The corners of a triangle as seen from an axis, without the tip of a cone, which lies on no
    /// side of it
    fn seen_around(&self, t: Triangle, axis: Axis) -> impl Iterator<Item = AxisView> {
        let seen = self.solid().triangle(t).map(|p| axis.view(p));
        let far = seen[0].out.max(seen[1].out).max(seen[2].out);
        seen.into_iter().filter(move |a| a.out > 1e-3 * far)
    }

    /// The faces out of `faces` that hang together with the face `f` along the axis. A groove all
    /// around parts them
    pub(super) fn band_of(&self, f: FaceId, faces: &[FaceId], axis: Axis) -> Vec<FaceId> {
        let spans: Vec<Reach> = faces
            .iter()
            .map(|&g| self.reach_along(&[g], axis))
            .collect();
        let mut all = self.reach_along(&[f], axis);
        let mut grew = true;
        while grew {
            grew = false;
            for &span in &spans {
                let is_apart = span.low > all.high + NEAR || span.high < all.low - NEAR;
                if is_apart || span.low >= all.low && span.high <= all.high {
                    continue;
                }
                all = all.with(span);
                grew = true;
            }
        }
        let is_in = |r: &Reach| r.low >= all.low && r.high <= all.high;
        let held = faces.iter().zip(&spans).filter(|(_, r)| is_in(r));
        held.map(|(&f, _)| f).collect()
    }

    /// The angle around an axis that some faces cover, in degrees
    pub(super) fn covered_around(&self, faces: &[FaceId], axis: Axis) -> f64 {
        let spans = self.triangles_of(faces).map(|t| {
            let angles: Vec<f64> = self.seen_around(t, axis).map(|a| turned(axis, a)).collect();
            Arc::over(&angles)
        });
        covered_by(spans)
    }

    fn triangles_of(&self, faces: &[FaceId]) -> impl Iterator<Item = Triangle> {
        faces
            .iter()
            .flat_map(|&f| self.faces()[f].triangles())
            .copied()
    }

    /// The largest angle around an axis without any of some faces, in degrees, and the way to its
    /// middle
    pub(super) fn gap_around(&self, faces: &[FaceId], axis: Axis) -> (f64, Direction) {
        let mut angles: Vec<f64> = self
            .triangles_of(faces)
            .flat_map(|t| self.seen_around(t, axis))
            .map(|a| turned(axis, a))
            .collect();
        angles.sort_by(by_size);
        let last = angles[angles.len() - 1];
        let (mut most, mut from) = (angles[0] + TAU - last, last);
        for pair in angles.windows(2) {
            let gap = pair[1] - pair[0];
            if gap > most {
                (most, from) = (gap, pair[0]);
            }
        }
        let middle = from + most / 2.0;
        let (x, y) = axis.direction.sides();
        let way = Direction::of_unit(x * cos(middle) + y * sin(middle));
        (most * 180.0 / PI, way)
    }

    /// The angle across the tube of a ring that a face covers, in degrees
    pub(super) fn covered_across(&self, f: FaceId, axis: Axis, ring_radius: f64) -> f64 {
        let spans = self.faces()[f].triangles().iter().map(|&t| {
            let angles = self.solid().triangle(t).map(|p| {
                let a = axis.view(p);
                atan2(a.along, a.out - ring_radius)
            });
            Arc::over(&angles)
        });
        covered_by(spans)
    }

    /// Whether an edge runs along the axis
    fn is_side(e: &Edge, axis: Axis) -> bool {
        matches!(e.kind(), EdgeKind::Straight { along }
            if along.vector().dot(axis.direction.vector()).abs() > 0.99)
    }
}

pub(super) fn by_size(a: &f64, b: &f64) -> Ordering {
    a.partial_cmp(b).unwrap_or(Ordering::Equal)
}

/// By a number first, and by an id where that is equal
pub(super) fn by_key<I: Ord>(a: &(f64, I), b: &(f64, I)) -> Ordering {
    by_size(&a.0, &b.0).then_with(|| a.1.cmp(&b.1))
}

/// The angle around an axis where a place lies
pub(super) fn turned(axis: Axis, seen: AxisView) -> f64 {
    let (x, y) = axis.direction.sides();
    atan2(seen.way.dot(y), seen.way.dot(x))
}

/// Part of a turn, in radians
#[derive(Clone, Copy, Debug)]
pub(super) struct Arc {
    from: f64,
    pub(super) size: f64,
}

impl Arc {
    /// The shortest arc that holds all angles
    pub(super) fn over(angles: &[f64]) -> Self {
        let first = angles[0];
        let (mut low, mut high) = (0.0_f64, 0.0_f64);
        for a in angles {
            let d = a - first;
            let d = d - TAU * (d / TAU).round();
            low = low.min(d);
            high = high.max(d);
        }
        Self {
            from: first + low,
            size: high - low,
        }
    }
}

/// How many degrees of a turn some arcs cover together
fn covered_by(arcs: impl Iterator<Item = Arc>) -> f64 {
    let mut pieces: Vec<(f64, f64)> = Vec::new();
    for Arc { from, size } in arcs {
        let a = from - TAU * (from / TAU).floor();
        if a + size > TAU {
            pieces.push((a, TAU));
            pieces.push((0.0, a + size - TAU));
        } else {
            pieces.push((a, a + size));
        }
    }
    pieces.sort_by(|a, b| by_size(&a.0, &b.0));
    let (mut sum, mut end) = (0.0_f64, 0.0_f64);
    for (a, b) in pieces {
        sum += (b - a.max(end)).max(0.0);
        end = end.max(b);
    }
    sum * 180.0 / PI
}

impl<'t, 's> Rims<'t, 's> {
    pub(super) fn new(t: &'t Topology<'s>) -> Self {
        let mut of = Table::filled(t.faces().len(), Vec::new());
        for (edge, e) in t.edges().numbered() {
            let [a, b] = e.face_ids();
            if a == b {
                continue;
            }
            // the longest side tells the direction best
            let (mut h, mut most) = (e.sides()[0], 0.0);
            for &k in e.sides() {
                let n = t.side_length(k);
                if n > most {
                    (h, most) = (k, n);
                }
            }
            let (from, to) = (t.solid().corner(h), t.solid().corner(h.after()));
            let (turn, known) = t.turn_beside(h, (from + to) * 0.5);
            // the middle of a long side lies deep under a thin round, and its ends lie on it
            let ends = t.turn_beside(h, from).0.max(t.turn_beside(h, to).0);
            let turn = turn.min(ends);
            let smooth = turn < if known { SMOOTH } else { SMOOTH_FACETS };
            let convex = e.is_convex();
            for (f, other) in [(a, b), (b, a)] {
                of[f].push(FaceRim {
                    edge,
                    other,
                    turn,
                    convex,
                    smooth,
                });
            }
        }
        Self { t, of }
    }

    /// The rims of a face
    pub(super) fn of(&self, f: FaceId) -> &[FaceRim] {
        &self.of[f]
    }

    pub(super) fn face(&self, f: FaceId) -> &'t Face {
        &self.t.faces()[f]
    }

    pub(super) fn surface(&self, f: FaceId) -> Surface {
        self.face(f).surface()
    }

    pub(super) fn edge(&self, r: &FaceRim) -> &'t Edge {
        &self.t.edges()[r.edge]
    }

    pub(super) fn length(&self, r: &FaceRim) -> f64 {
        self.edge(r).length()
    }

    /// The length that sticks out less the length that fills a corner
    pub(super) fn balance<'r>(&self, rims: impl IntoIterator<Item = &'r FaceRim>) -> f64 {
        rims.into_iter().fold(0.0, |sum, r| {
            let length = self.length(r);
            sum + if r.convex { length } else { -length }
        })
    }

    /// How deep the facets of some cylinders lie under their surface, in mm
    fn sag_of(&self, walls: &[FaceId]) -> f64 {
        let mut most = 0.0_f64;
        for &f in walls {
            let surface = self.surface(f);
            if !matches!(surface, Surface::Cylinder { .. }) {
                continue;
            }
            for &t in self.face(f).triangles() {
                let [a, b, c] = self.t.solid().triangle(t);
                let gap = surface.round_gap((a + b + c) * (1.0 / 3.0));
                most = most.max(gap.map_or(0.0, |gap| gap.off.abs()));
            }
        }
        most
    }

    /// Whether a face is narrower than `wide` mm, so that it only fills the gap between facets
    fn is_ledge(&self, f: FaceId, wide: f64) -> bool {
        let surface = self.surface(f);
        if !(matches!(surface, Surface::Flat { .. }) || surface.is_free()) {
            return false;
        }
        let around = self.of(f).iter().fold(0.0, |sum, r| sum + self.length(r));
        2.0 * self.face(f).area() < wide * around
    }

    /// Whether more of the rim at an end fills a corner than sticks out
    pub(super) fn is_closed(&self, end: &WallEnd) -> bool {
        self.balance(&end.touching) < 0.0
    }

    /// The neighbor with the longest rim, past the ledges that lie between two round faces with
    /// other facets
    pub(super) fn longest(&self, end: &WallEnd, walls: &[FaceId]) -> Option<FaceRim> {
        let wide = 0.02 + 1.6 * self.sag_of(walls);
        let mut best: Option<FaceRim> = None;
        let mut offer = |r: &FaceRim| {
            if best.is_none_or(|b| self.length(r) > self.length(&b)) {
                best = Some(*r);
            }
        };
        for r in &end.touching {
            if !self.is_ledge(r.other, wide) {
                offer(r);
                continue;
            }
            for next in self.of(r.other) {
                if !walls.contains(&next.other) && !self.is_ledge(next.other, wide) {
                    offer(next);
                }
            }
        }
        best
    }

    /// What the walls meet at their lower and upper end along the axis
    pub(super) fn wall_ends(&self, walls: &[FaceId], axis: Axis) -> WallEnds {
        let whole = self.t.reach_along(walls, axis);
        let near = 0.05 * whole.size() + 1e-3;
        let along = |p: V3| (p - axis.through).dot(axis.direction.vector());
        let mut ends = EndsFound::new(whole);
        // the rims between both ends, which belong to one when they hang together with its rim
        let mut between: Vec<Between> = Vec::new();
        for r in walls.iter().flat_map(|&f| self.of(f)) {
            if walls.contains(&r.other) {
                continue;
            }
            let e = self.edge(r);
            let reach = Reach::over(e.points().iter().map(|&p| along(p)));
            let (mut down, mut up) = (reach.low - whole.low < near, whole.high - reach.high < near);
            // across a thin plate that leans, the rims of both ends go over nearly the whole height
            if down && up && e.is_closed() {
                down = reach.low - whole.low < whole.high - reach.high;
                up = whole.high - reach.high < reach.low - whole.low;
            }
            let found = Between { rim: *r, reach };
            match (down, up) {
                (true, false) => ends.take(End::Low, &found, e, axis),
                (false, true) => ends.take(End::High, &found, e, axis),
                _ => between.push(found),
            }
        }
        let mut grew = true;
        while grew {
            grew = false;
            let mut rest = Vec::new();
            for found in between {
                let e = self.edge(&found.rim);
                // a closed rim in the middle is another hole through the wall
                let Some(tips) = e.end_ids() else { continue };
                let [down, up] =
                    [&ends.low, &ends.high].map(|end| tips.iter().any(|v| end.tips.contains(v)));
                if down == up {
                    rest.push(found);
                    continue;
                }
                grew = true;
                ends.take(if down { End::Low } else { End::High }, &found, e, axis);
            }
            between = rest;
        }
        let level = |found: EndFound| {
            let mut end = WallEnd {
                place: found.outer,
                touching: found.touching,
            };
            end.place = self.level(&end, walls, axis, found.inner);
            end
        };
        WallEnds {
            low: level(ends.low),
            high: level(ends.high),
        }
    }

    /// The place of an end along the axis, for a rim that goes from its outermost point to `inner`
    ///
    /// A floor counts where it is deepest. An open end counts where most of its rim is, or in the
    /// middle on a slope
    fn level(&self, end: &WallEnd, walls: &[FaceId], axis: Axis, inner: f64) -> f64 {
        if self.is_closed(end) {
            return end.place;
        }
        let Some(r) = self.longest(end, walls) else {
            return end.place;
        };
        let way = axis.direction.vector();
        let mut places = self
            .edge(&r)
            .points()
            .iter()
            .map(|&p| (p - axis.through).dot(way));
        let first = places.next().expect("an edge has a point");
        if places.all(|x| (x - first).abs() < 1e-3) {
            first
        } else {
            (end.place + inner) / 2.0
        }
    }

    /// The outward and inward ends of a cone: the radius and the place along its axis
    pub(super) fn cone_ends(&self, f: FaceId, axis: Axis) -> ConeEnds {
        let mut small = AcrossAxis {
            out: f64::INFINITY,
            along: 0.0,
        };
        let mut large = AcrossAxis {
            out: 0.0,
            along: 0.0,
        };
        for &p in self.of(f).iter().flat_map(|r| self.edge(r).points()) {
            let AxisView { out, along, .. } = axis.view(p);
            if out < small.out {
                small = AcrossAxis { out, along };
            }
            if out > large.out {
                large = AcrossAxis { out, along };
            }
        }
        // a whole cone has no rim at its tip
        let tip = self.t.reach_along(&[f], axis).low;
        if tip < 1e-3 && small.along > 1e-3 {
            small = AcrossAxis {
                out: 0.0,
                along: 0.0,
            };
        }
        ConeEnds { small, large }
    }

    /// Whether the surface of one of some faces goes on in another one
    pub(super) fn has_flush(&self, others: &[FaceId], f: FaceId) -> bool {
        others
            .iter()
            .any(|&o| o == f || self.surface(o).is_flush_with(self.surface(f)))
    }
}

/// A place by its distance from an axis and its way along it
#[derive(Clone, Copy, Debug)]
pub(super) struct AcrossAxis {
    pub(super) out: f64,
    pub(super) along: f64,
}

/// Both ends of the side of a cone
#[derive(Clone, Copy, Debug)]
pub(super) struct ConeEnds {
    pub(super) small: AcrossAxis,
    pub(super) large: AcrossAxis,
}

/// One end of some walls while its rims are gathered
struct EndFound {
    outer: f64,
    /// How far its rim goes toward the other end
    inner: f64,
    touching: Vec<FaceRim>,
    tips: HashSet<VertexId>,
}

struct EndsFound {
    low: EndFound,
    high: EndFound,
}

impl EndsFound {
    fn new(whole: Reach) -> Self {
        let end = |place: f64| EndFound {
            outer: place,
            inner: place,
            touching: Vec::new(),
            tips: HashSet::new(),
        };
        Self {
            low: end(whole.low),
            high: end(whole.high),
        }
    }

    fn take(&mut self, at: End, found: &Between, e: &Edge, axis: Axis) {
        let end = match at {
            End::Low => &mut self.low,
            End::High => &mut self.high,
        };
        end.tips.extend(e.end_ids().into_iter().flatten());
        // a side along the axis belongs to no end, but where a plate has a step it leads to the rest
        // of the rim
        if Topology::is_side(e, axis) {
            return;
        }
        end.inner = match at {
            End::Low => end.inner.max(found.reach.high),
            End::High => end.inner.min(found.reach.low),
        };
        end.touching.push(found.rim);
    }
}

impl Axis {
    /// Whether two axes are one line, as far as surfaces from a file can tell
    pub(super) fn is_same_line(self, b: Self, radius: f64) -> bool {
        let near = (0.01 * radius).max(0.01);
        let turn = self.direction.vector().cross(b.direction.vector()).len();
        turn <= 0.01 && (self.leveled(b.through) - self.through).len() <= near
    }

    /// The same line from its point at the level of the origin, with the direction that is the same
    /// for both ways to say it
    pub(super) fn at_origin_level(self) -> Self {
        let direction = self.direction.upward();
        let way = direction.vector();
        Self {
            through: self.through - way * self.through.dot(way),
            direction,
        }
    }

    /// The place on it so far from its point
    pub(super) fn at(self, along: f64) -> V3 {
        self.through + self.direction.vector() * along
    }
}

/// A line through the origin, to measure along a direction
pub(super) fn from_zero(direction: Direction) -> Axis {
    Axis {
        through: v3(0.0, 0.0, 0.0),
        direction,
    }
}
