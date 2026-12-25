//! How wide the strokes of a drawing are, and the gaps around them

use std::f64::consts::PI;
use std::ops::{ControlFlow, Deref};

use super::Drawing;
use crate::bounds::Bounds2;
use crate::budget::{Limit, step};
use crate::error::{
    ShapeError,
    ShapeErrorKind::{Nothing, TooFine},
};
use crate::ids::{Id, Table};
use crate::region::{encloses, segment_gap};
use crate::tolerance::{JOIN, SPECK, Tolerance};
use crate::tree::rank_of;
use crate::vector::{V2, v2};

/// A circle that shows how much room there is at a place of a drawing
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WidthAt {
    /// The diameter in mm
    pub width: f64,
    /// The center
    pub at: V2,
}

/// The widths of the strokes of a drawing and of the gaps around them
///
/// Every width is the diameter of a circle that fits between the edges there
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawingWidths {
    /// The narrowest circle that touches two edges of a stroke which face each other. An area
    /// without such edges, such as a triangle, counts with the largest circle that fits into it
    pub thinnest_stroke: WidthAt,
    /// The largest circle that fits into the drawing. Where strokes join, it is wider than each of
    /// them
    pub widest_stroke: WidthAt,
    /// Like the thinnest stroke, but between areas, between parts of one area and in holes
    pub narrowest_gap: Option<WidthAt>,
    /// The hole that fills up first: the one whose largest circle is the smallest
    pub smallest_opening: Option<WidthAt>,
}

/// Edges face each other when they are parallel within 15 degrees
const FACING: f64 = 0.965_925_826_289_068_3;

/// Edges at both sides of a room lean by 25 degrees at most
const ACROSS: f64 = 0.906_307_787_036_649_9;

/// A place closer to an edge than this is on it, in mm. A section can join points that are closer
const ON_EDGE: f64 = 1e-4;

/// Most edges of a drawing that is measured
const MOST_EDGES: usize = 100_000;

/// The largest circle is first looked for at about this many edges
const FIRST_EDGES: usize = 400;

/// What a circle lies in
#[derive(Clone, Copy, PartialEq, Eq)]
enum Room {
    /// The material of a stroke
    Ink,
    /// The space beside strokes
    Gap,
}

impl Room {
    /// 1 to the left of an edge, where its ink is, and -1 to the right
    fn side(self) -> f64 {
        match self {
            Self::Ink => 1.0,
            Self::Gap => -1.0,
        }
    }
}

crate::ids::id! {
    /// One closed line of a drawing. The first one of an area is its outline
    Ring
}

crate::ids::id! {
    /// A corner of a closed line, and the edge that starts there
    Step
}

/// A straight piece of an edge, with the ink on its left
#[derive(Clone, Copy)]
struct WidthEdge {
    ring: Ring,
    step: Step,
    a: V2,
    b: V2,
    along: V2,
    length: f64,
    left: V2,
    before: V2,
    /// How the line bends at its start
    turn: f64,
}

/// A place on an edge, as a share of its length
#[derive(Clone, Copy)]
struct Spot {
    edge: WidthEdge,
    share: f64,
}

/// The largest circle that was found, and how much wider the right one can be
#[derive(Clone, Copy)]
struct Widest {
    circle: WidthAt,
    error: f64,
}

/// Edges with the closed lines that they come from
#[derive(Default)]
struct WidthEdges {
    edges: Vec<WidthEdge>,
    rings: Table<Ring, Table<Step, V2>>,
}

/// The same with the edges from left to right, so that most pairs are soon known to be too far
/// apart
struct SortedEdges(WidthEdges);

impl Deref for SortedEdges {
    type Target = WidthEdges;
    fn deref(&self) -> &WidthEdges {
        &self.0
    }
}

impl Drawing {
    /// Measures the thinnest and the widest stroke, the narrowest gap and the smallest hole, and
    /// tells where they are
    ///
    /// Curves are measured as they print, as short lines within the tolerance. The largest circles
    /// are found to a thousandth of the size of an area, and the narrow ones to a thousandth of
    /// their width. A stroke that ends in a point counts until the point has made it 5 % thinner.
    /// Fails with `TooFine` for more than 100,000 lines
    pub fn widths(&self, tolerance: Tolerance) -> Result<DrawingWidths, ShapeError> {
        let (all, areas) = self.width_edges(tolerance)?;
        let mut thinnest: Option<WidthAt> = None;
        let mut widest: Option<WidthAt> = None;
        for own in &areas {
            let room = own.widest_circle(Room::Ink)?;
            let below = thinnest.map_or(f64::INFINITY, |t| t.width);
            thinnest = own.thinner_stroke(room, below)?.or(thinnest);
            widest = Some(match widest {
                Some(w) if w.width >= room.circle.width => w,
                _ => room.circle,
            });
        }
        let mut smallest: Option<WidthAt> = None;
        for hole in areas.iter().flat_map(|a| a.rings.iter().skip(1)) {
            let mut own = WidthEdges::default();
            own.add(hole.as_slice());
            step(all.edges.len())?;
            for other in &areas {
                let outline = other.outline();
                if encloses(hole.as_slice(), outline[0]) {
                    own.add(outline);
                }
            }
            let room = own.widest_circle(Room::Gap)?.circle;
            smallest = Some(match smallest {
                Some(s) if s.width <= room.width => s,
                _ => room,
            });
        }
        let (Some(least), Some(most)) = (thinnest, widest) else {
            return Err(Nothing.into());
        };
        let mut gap = smallest;
        let bounds = self.bounds();
        // a circle between two edges that lean a little is wider than the way between the places
        // where it touches
        let reach = 1.02 * (bounds.high() - bounds.low()).len();
        let mut limit = least.width.max(SPECK);
        loop {
            let below = limit.min(gap.map_or(limit, |g| g.width));
            gap = all.narrowest_facing(Room::Gap, below)?.or(gap);
            if gap.is_some_and(|g| g.width <= limit) || limit > reach {
                break;
            }
            limit *= 4.0;
        }
        Ok(DrawingWidths {
            thinnest_stroke: least,
            widest_stroke: most,
            narrowest_gap: gap,
            smallest_opening: smallest,
        })
    }

    /// The thinnest stroke of those below a width, measured as `widths` does it. None when every
    /// stroke is at least that wide
    ///
    /// It is much faster than `widths` for a drawing with many holes, as it looks at nothing else
    pub fn stroke_below(
        &self,
        width: f64,
        tolerance: Tolerance,
    ) -> Result<Option<WidthAt>, ShapeError> {
        self.stroke_where(width, |_| true, tolerance)
    }

    /// Like `stroke_below`, but only strokes count that `counts` accepts, so another one cannot
    /// hide them
    ///
    /// It is only asked about strokes thinner than the best so far, once for each pair of straight
    /// edges along them
    pub fn stroke_where(
        &self,
        width: f64,
        mut counts: impl FnMut(WidthAt) -> bool,
        tolerance: Tolerance,
    ) -> Result<Option<WidthAt>, ShapeError> {
        let mut best: Option<WidthAt> = None;
        for own in self.width_edges(tolerance)?.1 {
            let below = best.map_or(width, |b| b.width);
            let found = if own.has_room(below) {
                own.narrowest_where(Room::Ink, below, &mut counts)?
            } else {
                let Widest { circle, error } = own.widest_circle(Room::Ink)?;
                let facing = own.narrowest_where(Room::Ink, below, &mut counts)?;
                // without edges that face each other the circle counts, and those are known better
                // than it
                let is_alone = facing.is_none()
                    && circle.width < below
                    && own
                        .narrowest_facing(Room::Ink, circle.width + error)?
                        .is_none();
                if is_alone && counts(circle) {
                    Some(circle)
                } else {
                    facing
                }
            };
            best = found.or(best);
        }
        Ok(best)
    }

    /// Like `stroke_where`, but only for the stroke between two pieces of its edges, of which each is given
    /// by its ends. Both ends of a corner are one place. Much faster, as it looks at nothing else
    pub fn stroke_between(
        &self,
        sides: [[V2; 2]; 2],
        width: f64,
        mut counts: impl FnMut(WidthAt) -> bool,
        tolerance: Tolerance,
    ) -> Result<Option<WidthAt>, ShapeError> {
        let mut best: Option<WidthAt> = None;
        for own in self.width_edges(tolerance)?.1 {
            let [first, second] = sides.map(|side| own.edges_along(side));
            for e in &first {
                for f in second.iter().filter(|f| !f.is(e)) {
                    let below = best.map_or(width, |b| b.width);
                    best = own
                        .thinner_between(e, f, Room::Ink, below, &mut counts)?
                        .or(best);
                }
            }
        }
        Ok(best)
    }

    /// All edges, and those of each area
    fn width_edges(
        &self,
        tolerance: Tolerance,
    ) -> Result<(SortedEdges, Vec<SortedEdges>), ShapeError> {
        let mut all = WidthEdges::default();
        let mut areas = Vec::with_capacity(self.profiles.len());
        for p in &self.profiles {
            let mut own = WidthEdges::default();
            for l in p.region(tolerance)?.loops() {
                if all.edges.len() + l.len() > MOST_EDGES {
                    return Err(TooFine.into());
                }
                all.add(l);
                own.add(l);
            }
            areas.push(own.sorted());
        }
        Ok((all.sorted(), areas))
    }
}

impl WidthEdge {
    fn is(&self, other: &Self) -> bool {
        self.ring == other.ring && self.step == other.step
    }

    /// Whether it comes into a circle by more than a thousandth of its size
    fn blocks(&self, c: WidthAt) -> bool {
        segment_gap(c.at, self.a, self.b) < 0.499 * c.width
    }

    fn left_end(&self) -> f64 {
        self.a.x.min(self.b.x)
    }

    /// The circle that touches the line of `f` and touches this edge at a share of its length, and
    /// the share of `f` where they touch
    fn circle_to(&self, f: &Self, room: Room, t: f64) -> (WidthAt, f64) {
        let side = room.side();
        let p = self.a + (self.b - self.a) * t;
        let r = side * (p - f.a).dot(f.left) / (1.0 - self.left.dot(f.left));
        let at = p + self.left * (side * r);
        let share = (at - f.left * (side * r) - f.a).dot(f.along) / f.length;
        (WidthAt { width: 2.0 * r, at }, share)
    }
}

impl WidthEdges {
    fn add(&mut self, points: &[V2]) {
        let ring = self.rings.push(Table::from(points.to_vec()));
        self.edges.extend(
            (0..points.len())
                .map(|i| edge_of(&self.rings[ring], ring, Step::new(i)))
                .collect::<Vec<_>>(),
        );
    }

    fn sorted(mut self) -> SortedEdges {
        self.edges.sort_by_key(|e| rank_of(e.left_end()));
        SortedEdges(self)
    }

    /// The points of the first line
    fn outline(&self) -> &[V2] {
        self.rings[Ring::new(0)].as_slice()
    }

    fn edge(&self, ring: Ring, step: usize) -> WidthEdge {
        let points = &self.rings[ring];
        edge_of(points, ring, Step::new(step % points.len()))
    }

    fn after(&self, e: &WidthEdge) -> WidthEdge {
        self.edge(e.ring, e.step.row() + 1)
    }

    fn before(&self, e: &WidthEdge) -> WidthEdge {
        self.edge(e.ring, e.step.row() + self.rings[e.ring].len() - 1)
    }

    /// Whether the ink of one area is too much for one whose largest circle has this width, which
    /// is known without a search
    ///
    /// Everything lies within the radius of that circle from an edge. A band along the edges holds
    /// no more than their length times its width, and a little more around each hole after the
    /// first
    fn has_room(&self, width: f64) -> bool {
        let (mut area, mut around) = (0.0, 0.0);
        for e in &self.edges {
            area += 0.5 * e.a.cross(e.b);
            around += e.length;
        }
        let r = 0.5 * width;
        let more_holes = self.rings.len().saturating_sub(2) as f64;
        area > r * around + PI * more_holes * r * r
    }

    /// The distance from a point to the nearest edge, negative outside of the first line or inside
    /// of another
    fn room_at(&self, p: V2) -> Result<f64, Limit> {
        step(2 * self.edges.len())?;
        let near = self
            .edges
            .iter()
            .fold(f64::INFINITY, |near, e| near.min(segment_gap(p, e.a, e.b)));
        let is_in = |(i, ring): (usize, &Table<Step, V2>)| encloses(ring.as_slice(), p) == (i == 0);
        Ok(if self.rings.iter().enumerate().all(is_in) {
            near
        } else {
            -near
        })
    }

    /// The largest circle on one side of an edge that touches it in its middle. None if no edge is
    /// on that side
    fn circle_on(&self, e: &WidthEdge, room: Room) -> Result<Option<WidthAt>, Limit> {
        step(self.edges.len())?;
        let side = room.side();
        let p = (e.a + e.b) * 0.5;
        let up = e.left * side;
        let mut r = f64::INFINITY;
        for f in self.edges.iter().filter(|f| !f.is(e)) {
            let way = f.a - p;
            if way.dot(up) > JOIN {
                r = r.min(way.dot(way) / (2.0 * way.dot(up)));
            }
            let gap = -side * way.dot(f.left);
            if gap <= JOIN {
                continue;
            }
            let own = gap / (1.0 - e.left.dot(f.left));
            let foot = (p + up * own - f.a).dot(f.along);
            if foot > 0.0 && foot < f.length {
                r = r.min(own);
            }
        }
        Ok((r < f64::INFINITY).then(|| WidthAt {
            width: 2.0 * r,
            at: p + up * r,
        }))
    }

    /// The largest circle inside of the first line and outside of the others
    fn widest_circle(&self, room: Room) -> Result<Widest, Limit> {
        let outline = self.outline();
        let bounds = outline
            .iter()
            .fold(Bounds2::around(outline[0]), |b, &p| b.with(p));
        let short = bounds.width().min(bounds.height());
        let long = bounds.width().max(bounds.height());
        let error = (0.001 * short).max(0.0002 * long);
        // circles that touch an edge find the width of thin walls, which the squares below would
        // miss
        let mut best = WidthAt {
            width: 0.0,
            at: outline[0],
        };
        let every = self.edges.len() / FIRST_EDGES + 1;
        for e in self.edges.iter().step_by(every) {
            if let Some(c) = self.circle_on(e, room)?
                && c.width > best.width
            {
                best = c;
            }
        }
        let size = short.max(0.001 * long);
        let mut half = 0.5 * size;
        let count = |length: f64| (length / size).ceil() as usize;
        let middle = |i: usize| size * (i as f64 + 0.5);
        let mut open: Vec<V2> = (0..count(bounds.width()))
            .flat_map(|i| (0..count(bounds.height())).map(move |j| (i, j)))
            .map(|(i, j)| bounds.low() + v2(middle(i), middle(j)))
            .collect();
        // squares that can still hold a better center fall into four smaller ones
        while !open.is_empty() {
            let kept = open
                .iter()
                .map(|&c| Ok((c, self.room_at(c)?)))
                .collect::<Result<Vec<(V2, f64)>, Limit>>()?;
            for &(at, r) in &kept {
                if 2.0 * r > best.width {
                    best = WidthAt { width: 2.0 * r, at };
                }
            }
            open.clear();
            for (c, r) in kept {
                if 2.0 * (r + half * 2f64.sqrt()) <= best.width + error {
                    continue;
                }
                let corners = [(-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)];
                open.extend(corners.map(|(x, y)| c + v2(x * half, y * half)));
            }
            half *= 0.5;
        }
        Ok(Widest {
            circle: best,
            error,
        })
    }

    /// Whether two places on one line lie at both sides of its tip, so that the room between them
    /// closes to a point
    ///
    /// Such a room is half as wide after half of the way to the point, and half as wide again as
    /// far away from it
    fn is_tip(&self, one: Spot, other: Spot, room: Room, width: f64) -> Result<bool, Limit> {
        if one.edge.ring != other.edge.ring {
            return Ok(false);
        }
        for (from, to) in [(one, other), (other, one)] {
            // around the line, and four times across it
            step(5 * self.edges.len())?;
            // the way around the end of the room, from one place to the other
            let mut way = -from.share * from.edge.length + to.share * to.edge.length;
            let mut i = from.edge;
            while i.step != to.edge.step {
                way += i.length;
                i = self.after(&i);
            }
            let far = 0.25 * way;
            let across = |spot: Spot, by: f64| self.across_from(self.place(spot, by), room);
            let closes = |x: Option<f64>| x.is_some_and(|c| c <= 0.8 * width);
            let opens = |x: Option<f64>| x.is_none_or(|c| c >= 1.05 * width);
            if closes(across(from, far))
                && closes(across(to, -far))
                && opens(across(from, -far))
                && opens(across(to, far))
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// How far it is straight across the room from a place of an edge. None if the edge there does
    /// not face it, as from the blunt end of a stroke
    fn across_from(&self, Spot { edge: e, share }: Spot, room: Room) -> Option<f64> {
        let p = e.a + (e.b - e.a) * share;
        let up = e.left * room.side();
        let (mut best, mut lean) = (f64::INFINITY, 0.0);
        for f in &self.edges {
            let (from, to) = ((f.a - p).dot(e.along), (f.b - p).dot(e.along));
            if (from > 0.0) == (to > 0.0) {
                continue;
            }
            let far = (f.a + (f.b - f.a) * (from / (from - to)) - p).dot(up);
            if far > JOIN && far < best {
                best = far;
                lean = -e.left.dot(f.left);
            }
        }
        (lean >= ACROSS).then_some(best)
    }

    /// The place that lies a distance farther along a line, or back for one below 0
    fn place(&self, from: Spot, distance: f64) -> Spot {
        let mut e = from.edge;
        let mut at = from.share * from.edge.length + distance;
        while at > e.length {
            at -= e.length;
            e = self.after(&e);
        }
        while at < 0.0 {
            e = self.before(&e);
            at += e.length;
        }
        Spot {
            edge: e,
            share: at / e.length,
        }
    }
}

impl SortedEdges {
    /// The thinnest stroke of one area, if it is below a width. `room` is the largest circle in it
    fn thinner_stroke(&self, room: Widest, below: f64) -> Result<Option<WidthAt>, Limit> {
        let Widest { circle, error } = room;
        if circle.width >= below {
            return self.narrowest_facing(Room::Ink, below);
        }
        // edges that face each other are known better than the circle. No stroke is wider than it
        let facing = self.narrowest_facing(Room::Ink, circle.width + error)?;
        Ok(Some(facing.unwrap_or(circle)).filter(|stroke| stroke.width < below))
    }

    /// The narrowest circle below a width that touches two edges which face each other
    fn narrowest_facing(&self, room: Room, below: f64) -> Result<Option<WidthAt>, Limit> {
        self.narrowest_where(room, below, &mut |_| true)
    }

    fn narrowest_where(
        &self,
        room: Room,
        below: f64,
        counts: &mut impl FnMut(WidthAt) -> bool,
    ) -> Result<Option<WidthAt>, Limit> {
        let mut best = None;
        let mut limit = below;
        for (i, e) in self.edges.iter().enumerate() {
            let (right, low, high) = (e.a.x.max(e.b.x), e.a.y.min(e.b.y), e.a.y.max(e.b.y));
            for f in &self.edges[i + 1..] {
                step(1)?;
                if f.left_end() > right + limit {
                    break;
                }
                if f.a.y.min(f.b.y) > high + limit || f.a.y.max(f.b.y) < low - limit {
                    continue;
                }
                if let Some(c) = self.thinner_between(e, f, room, limit, counts)? {
                    limit = c.width;
                    best = Some(c);
                }
            }
        }
        Ok(best)
    }

    /// The narrowest free circle below a width that touches both edges
    fn thinner_between(
        &self,
        e: &WidthEdge,
        f: &WidthEdge,
        room: Room,
        below: f64,
        counts: &mut impl FnMut(WidthAt) -> bool,
    ) -> Result<Option<WidthAt>, Limit> {
        let found = [
            self.facing_circle(e, f, room, below)?,
            self.corner_circle(e, f, room, below)?,
            self.corner_circle(f, e, room, below)?,
        ];
        let mut best: Option<WidthAt> = None;
        for c in found.into_iter().flatten() {
            if c.width < best.map_or(below, |b| b.width) && counts(c) {
                best = Some(c);
            }
        }
        Ok(best)
    }

    /// The edges that a piece of one is a part of
    fn edges_along(&self, piece: [V2; 2]) -> Vec<WidthEdge> {
        let holds = |e: &&WidthEdge| {
            let is_on = |&p: &V2| segment_gap(p, e.a, e.b) <= ON_EDGE;
            piece.iter().all(is_on)
        };
        self.edges.iter().filter(holds).copied().collect()
    }

    /// An edge that comes into a circle
    fn in_the_way(&self, c: WidthAt) -> Result<Option<&WidthEdge>, Limit> {
        step(self.edges.len())?;
        let r = 0.499 * c.width;
        let found = self.edges.iter().try_for_each(|e| {
            if e.left_end() > c.at.x + r {
                return ControlFlow::Break(None);
            }
            if e.a.x.max(e.b.x) >= c.at.x - r && e.blocks(c) {
                return ControlFlow::Break(Some(e));
            }
            ControlFlow::Continue(())
        });
        Ok(found.break_value().flatten())
    }

    /// The narrowest free circle that touches both edges between their ends
    fn facing_circle(
        &self,
        e: &WidthEdge,
        f: &WidthEdge,
        room: Room,
        limit: f64,
    ) -> Result<Option<WidthAt>, Limit> {
        if e.left.dot(f.left) > -FACING {
            return Ok(None);
        }
        let circle = |t: f64| e.circle_to(f, room, t).0;
        // both change evenly along the edge
        let (first, last) = (e.circle_to(f, room, 0.0), e.circle_to(f, room, 1.0));
        let (mut from, mut to) = (0f64, 1f64);
        for (a, b) in [
            (first.1, last.1),
            (1.0 - first.1, 1.0 - last.1),
            (first.0.width, last.0.width),
        ] {
            if a < 0.0 && b < 0.0 {
                return Ok(None);
            }
            if a < 0.0 {
                from = from.max(a / (a - b));
            }
            if b < 0.0 {
                to = to.min(a / (a - b));
            }
        }
        if from > to {
            return Ok(None);
        }
        let (narrow, wide) = if circle(from).width <= circle(to).width {
            (from, to)
        } else {
            (to, from)
        };
        let (least, most) = (circle(narrow).width, circle(wide).width);
        if most <= SPECK || least >= limit {
            return Ok(None);
        }
        let mut good = if least > SPECK {
            narrow
        } else {
            narrow + (wide - narrow) * (2.0 * SPECK - least).min(most - least) / (most - least)
        };
        loop {
            let (c, share) = e.circle_to(f, room, good);
            if c.width >= limit {
                return Ok(None);
            }
            let Some(edge) = self.in_the_way(c)? else {
                let one = Spot {
                    edge: *e,
                    share: good,
                };
                let is_tip = self.is_tip(one, Spot { edge: *f, share }, room, c.width)?;
                return Ok((!is_tip).then_some(c));
            };
            // the circles between two lines grow evenly, so an edge is in the way along one stretch
            // only. The search goes on where that stretch ends
            if edge.blocks(circle(wide)) {
                return Ok(None);
            }
            let (mut bad, mut clear) = (good, wide);
            for _ in 0..40 {
                let t = 0.5 * (bad + clear);
                if edge.blocks(circle(t)) {
                    bad = t;
                } else {
                    clear = t;
                }
            }
            good = clear;
        }
    }

    /// The circle between the start of an edge, where it is a corner that points into the room, and
    /// the nearest place of another edge
    fn corner_circle(
        &self,
        e: &WidthEdge,
        f: &WidthEdge,
        room: Room,
        limit: f64,
    ) -> Result<Option<WidthAt>, Limit> {
        if room.side() * e.turn >= 0.0 {
            return Ok(None);
        }
        let t = ((e.a - f.a).dot(f.along) / f.length).clamp(0.0, 1.0);
        let way = f.a + (f.b - f.a) * t - e.a;
        let width = way.len();
        let is_near = width > SPECK && width < limit;
        if !is_near || room.side() * way.dot(e.left + e.before) <= 0.0 {
            return Ok(None);
        }
        let c = WidthAt {
            width,
            at: e.a + way * 0.5,
        };
        let (corner, foot) = (
            Spot {
                edge: *e,
                share: 0.0,
            },
            Spot { edge: *f, share: t },
        );
        let is_free = self.in_the_way(c)?.is_none() && !self.is_tip(corner, foot, room, width)?;
        Ok(is_free.then_some(c))
    }
}

fn edge_of(points: &Table<Step, V2>, ring: Ring, step: Step) -> WidthEdge {
    let n = points.len();
    let at = |i: usize| points[Step::new(i % n)];
    let i = step.row();
    let (p, a, b) = (at(i + n - 1), at(i), at(i + 1));
    let length = (b - a).len();
    let before = (a - p) * (1.0 / (a - p).len());
    let along = (b - a) * (1.0 / length);
    WidthEdge {
        ring,
        step,
        a,
        b,
        along,
        length,
        left: along.left(),
        before: before.left(),
        turn: before.cross(along),
    }
}
