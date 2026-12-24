//! The sections along a chain, from one end to the other

use crate::edge::cut::{EdgeCut, with_ridges_in_order};
use crate::edge::error::Flaw;
use crate::edge::remake::{Hung, Remake};
use crate::edge::roll::{BallRoom, BallSlack};
use crate::edge::tool::{EdgeTool, TubeEnd};
use crate::edge::walk::midway;
use crate::edge::ways::{Line, STEADY, StepEnd};
use crate::edge::work::{ChainWork, EdgeChain, EdgeShape, OnSide, Passing};
use crate::gap::segment_gap2;
use crate::surface::Surface;
use crate::tolerance::{SPECK, Tolerance};
use crate::topology::angle_between;
use crate::vector::V3;

/// The tool goes no further than twice this beyond the ridges between facets, in mm. A coarse
/// tolerance would otherwise take it into the next wall
const FACET_RIDGE: f64 = 0.02;

/// The sections along a chain
///
/// A ball touches both faces in the plane square to its own path, which on curved faces is not the
/// plane square to the edge. So the sections turn until they are square to the path of the ball. A
/// seam that a Boolean left has tiny pieces that point here and there. Sections at all of its
/// corners would run into each other, so those that are in the way are left out while the edge
/// stays in place
pub(super) struct EdgeRow<'a> {
    work: &'a ChainWork<'a>,
    chain: &'a EdgeChain,
    pub(super) points: Vec<V3>,
    /// The corners that have a section, as places in `points`
    pub(super) places: Vec<usize>,
    cuts: Vec<Result<EdgeCut, Flaw>>,
}

/// Finished sections at the places of a row, and more of them between those
struct Spread {
    cuts: Vec<EdgeCut>,
    /// Those behind each place
    between: Vec<Vec<EdgeCut>>,
    /// How far the outside of the tool goes up at each place
    extra: Vec<f64>,
    /// The same behind it
    rises: Vec<f64>,
}

/// A section part of the way between two places, and its share of the whole chain
struct Shared {
    share: f64,
    cut: EdgeCut,
}

/// The sections where the patches at both ends of a chain begin, seen away from their corners
pub(super) struct PatchCuts {
    pub(super) first: Option<EdgeCut>,
    pub(super) last: Option<EdgeCut>,
}

impl<'a> EdgeRow<'a> {
    pub(super) fn of(
        work: &'a ChainWork<'a>,
        chain: &'a EdgeChain,
        patches: &PatchCuts,
    ) -> Result<Self, Flaw> {
        let s = work.solid;
        let n = chain.sides.len();
        let mut points: Vec<V3> = chain.sides.iter().map(|&h| s.corner(h)).collect();
        if !chain.is_closed {
            points.push(s.corner(chain.last().after()));
        }
        // a patch takes up part of the edge
        let is_before = |p: V3, e: &EdgeCut| (p - e.at).dot(e.along) < SPECK;
        let mut low = 1;
        let mut high = n;
        if let Some(e) = &patches.first {
            while low < n && is_before(points[low], e) {
                low += 1;
            }
        }
        if let Some(e) = &patches.last {
            while high > 1 && is_before(points[high - 1], e) {
                high -= 1;
            }
        }
        let places: Vec<usize> = (0..points.len())
            .filter(|&i| chain.is_closed || i == 0 || i == n || i >= low && i < high)
            .collect();
        if let (&[_, _], Some(a), Some(b)) = (&places[..], &patches.first, &patches.last)
            && is_before(b.at, a)
        {
            return Err(Flaw::TooLarge);
        }
        let mut row = Self {
            work,
            chain,
            points,
            places,
            cuts: Vec::new(),
        };
        row.turn_to_the_ball(patches);
        // beside a narrow corner a face ends before the contact, so the sections begin farther away
        if chain.high.is_some() {
            while row.places.len() > 2 && row.cuts[row.places.len() - 1].is_err() {
                row.drop_place(row.places.len() - 1);
            }
        }
        if chain.low.is_some() {
            while row.places.len() > 2 && row.cuts[0].is_err() {
                row.drop_place(0);
            }
        }
        Ok(row)
    }

    fn drop_place(&mut self, k: usize) {
        self.places.remove(k);
        let _ = self.cuts.remove(k);
    }

    /// Makes the sections first square to the edge, and then twice square to the path of the ball
    /// that this gives
    fn turn_to_the_ball(&mut self, patches: &PatchCuts) {
        let (c, n) = (self.chain, self.chain.sides.len());
        let is_sharp: Vec<bool> = (0..self.places.len()).map(|k| self.is_sharp(k)).collect();
        let line = Line {
            is_sharp: &is_sharp,
            is_closed: c.is_closed,
        };
        let edge: Vec<V3> = self.places.iter().map(|&i| self.points[i]).collect();
        // a ball swings its contacts as far as its radius, so a wide one needs a steadier direction
        let mut reach = STEADY * self.work.tolerance.chord;
        // a radius that changes moves the ball away from the edge, but does not turn the sections
        let steady = self.work.with_even_radius();
        let square = line.edge_ways(&edge, reach);
        let mut ways = square.clone();
        if let Some(r) = steady.shape.even_radius() {
            reach = reach.max(0.5 * r);
        }
        let last = self.places.len() - 1;
        let turns = if self.work.shape.is_round() { 3 } else { 1 };
        for turn in 0..turns {
            if turn > 0 {
                let path: Vec<Option<V3>> = self
                    .cuts
                    .iter()
                    .map(|cut| cut.as_ref().ok().map(EdgeCut::middle))
                    .collect();
                ways = line.ball_ways(&path, &edge, &square, reach);
            }
            // at a miter the edge goes on, so its direction there is known
            if let Some(e) = &c.low {
                ways[0] = e.on.along * -1.0;
            }
            if let Some(e) = &c.high {
                ways[last] = e.on.along;
            }
            let own = if turn == 2 { self.work } else { &steady };
            let cut = |(k, &at): (usize, &usize)| {
                let patch = if k == 0 {
                    patches.first
                } else if k == last {
                    patches.last.map(|e| e.reversed())
                } else {
                    None
                };
                if let Some(e) = patch {
                    Ok(e)
                } else if is_sharp[k] {
                    own.cut_in_corner(c, at)
                } else if ways[k].len() == 0.0 {
                    Err(Flaw::BadEdge)
                } else if c.is_closed || at > 0 && at < n {
                    own.cut_at(c, at, ways[k])
                } else {
                    own.cut_at_end(c, k > 0, ways[k])
                }
            };
            self.cuts = self.places.iter().enumerate().map(cut).collect();
        }
    }

    /// The length of the edge from one of its points to a later one
    pub(super) fn way(&self, from: usize, to: usize) -> f64 {
        self.points[from..=to]
            .windows(2)
            .fold(0.0, |sum, w| sum + (w[1] - w[0]).len())
    }

    /// The place in `places` that is `by` steps on, around the ring of a closed chain
    fn on(&self, k: usize, by: usize) -> usize {
        (k + by) % self.places.len()
    }

    fn at(&self, k: usize) -> V3 {
        self.points[self.places[k]]
    }

    /// The points between two places
    fn points_between(&self, a: usize, b: usize) -> impl Iterator<Item = V3> {
        let n = self.points.len();
        let (from, to) = (self.places[a], self.places[b]);
        std::iter::successors(Some((from + 1) % n), move |i| Some((i + 1) % n))
            .take_while(move |&i| i != to)
            .map(|i| self.points[i])
    }

    /// How far the edge leaves the straight line between two places
    fn off(&self, a: usize, b: usize) -> f64 {
        let line = [self.at(a), self.at(b)];
        self.points_between(a, b)
            .map(|p| segment_gap2([p, p], line))
            .fold(0.0, f64::max)
            .sqrt()
    }

    /// Whether the edge turns sharply at a place
    fn is_sharp(&self, k: usize) -> bool {
        let at = self.places[k];
        if !self.chain.is_closed && (at == 0 || at == self.chain.sides.len()) {
            return false;
        }
        let Passing { into, out } = self.chain.beside(at);
        self.work.solid.turns_sharply(into, out)
    }

    /// Leaves out sections until no two neighbors run into each other, as far as the tolerance
    /// allows
    pub(super) fn spread(&mut self) {
        let slack = self.work.weld();
        let is_closed = self.chain.is_closed;
        let mut k = 0;
        while k < self.places.len() {
            let many = self.places.len();
            if !is_closed && k + 1 == many {
                break;
            }
            let next = self.on(k, 1);
            if let (Ok(a), Ok(b)) = (&self.cuts[k], &self.cuts[next])
                && a.is_before(b, slack)
            {
                k += 1;
                continue;
            }
            // of the two, the one goes that has no section or that the edge needs less
            let mut best: Option<(usize, f64)> = None;
            for i in [k, next] {
                if many <= 3 || !is_closed && (i == 0 || i + 1 == many) {
                    continue;
                }
                let (from, to) = (self.on(i, many - 1), self.on(i, 1));
                let line = [self.at(from), self.at(to)];
                if (line[1] - line[0]).len() < SPECK || self.off(from, to) > slack {
                    continue;
                }
                let need = if self.cuts[i].is_err() {
                    -1.0
                } else {
                    segment_gap2([self.at(i), self.at(i)], line)
                };
                if best.is_none_or(|(_, other)| other > need) {
                    best = Some((i, need));
                }
            }
            let Some((gone, _)) = best else {
                k += 1;
                continue;
            };
            self.drop_place(gone);
            // the neighbors changed, so look at them again
            k = gone.saturating_sub(1);
        }
    }

    /// All sections, with the outside of the tool raised where the solid stands out between two of
    /// them
    pub(super) fn widened(&self) -> Result<Vec<EdgeCut>, Flaw> {
        let mut all = self.with_sections_between()?;
        let out = self.in_order(&all);
        if self.work.shape.even_radius().is_none() || out.len() <= 2 {
            return Ok(out);
        }
        let (s, tolerance) = (self.work.solid, self.work.tolerance);
        let tree = s.tree(0.0);
        let room = BallRoom::beside(s, tolerance, &tree, self.chain);
        if self.is_good(&room, &out, BallSlack::Tight) {
            return Ok(out);
        }
        if let Some(better) = self.on_balls(&room, &out) {
            return Ok(better);
        }
        if self.is_good(&room, &out, BallSlack::Facets(0.0)) {
            return Ok(out);
        }
        // where the first sections lie in no order, too few of them are left. Those on the path of
        // the ball are in order
        self.follow_the_ball(&room, &mut all);
        let followed = self.in_order(&all);
        Ok(self.on_balls(&room, &followed).unwrap_or(followed))
    }

    fn with_sections_between(&self) -> Result<Spread, Flaw> {
        let (r, w) = (self, self.work);
        let many = r.places.len();
        let cuts: Vec<EdgeCut> = r.cuts.iter().cloned().collect::<Result<_, _>>()?;
        let mut extra = vec![0.0_f64; many];
        let mut between = Vec::with_capacity(many);
        let mut rises = Vec::with_capacity(many);
        for k in 0..many {
            if !r.chain.is_closed && k + 1 == many {
                between.push(Vec::new());
                break;
            }
            let next = r.on(k, 1);
            let (own, other) = (&cuts[k], &cuts[next]);
            let line = (other.at - own.at).unit();
            // between two sections that lean over, one in the middle leans as well
            let leans = own.is_square() && other.is_square();
            let way = if leans {
                (own.plane + other.plane).unit()
            } else {
                line
            };
            // the ball may swing further than the edge does, so more sections keep its path within
            // the tolerance
            let steps = if leans {
                sections_between(w.tolerance, own, other)
            } else {
                1
            };
            let mut row = Vec::with_capacity(steps);
            for i in 1..steps {
                let t = i as f64 / steps as f64;
                let lean = if leans {
                    (own.plane * (1.0 - t) + other.plane * t).unit()
                } else {
                    line
                };
                row.push(r.cut_near(k, own.at * (1.0 - t) + other.at * t, lean)?);
            }
            // where a flat face is too narrow half way, sections that are the same at both ends
            // hold for the middle as well
            let is_same =
                (own.left - other.left).len() < SPECK && (own.right - other.right).len() < SPECK;
            let middle = if steps % 2 == 0 {
                row[steps / 2 - 1].cut
            } else {
                let there = midway(own.at, other.at);
                match r.cut_near(k, there, way) {
                    Err(Flaw::TooLarge) if is_same => EdgeCut { at: there, ..*own },
                    made => made?.cut,
                }
            };
            // the facets of a round face have their ridges at any place between the sections
            let ridges = 2.0 * w.tolerance.chord.min(FACET_RIDGE);
            let rise = (r.off(k, next) + 2.0 * middle.rise_over(own, other)).max(ridges);
            extra[k] = extra[k].max(rise);
            extra[next] = extra[next].max(rise);
            r.add_stops([k, next], way, &mut row)?;
            row.sort_by(|a, b| a.share.total_cmp(&b.share));
            between.push(row.into_iter().map(|s| s.cut).collect());
            rises.push(rise);
        }
        Ok(Spread {
            cuts,
            between,
            extra,
            rises,
        })
    }

    /// Adds sections where the radius changes its slope between two others
    fn add_stops(&self, [k, next]: [usize; 2], way: V3, row: &mut Vec<Shared>) -> Result<(), Flaw> {
        let c = self.chain;
        let EdgeShape::Round(stops) = &self.work.shape else {
            return Ok(());
        };
        if c.is_closed {
            return Ok(());
        }
        let (from, to) = (self.places[k], self.places[next]);
        for stop in stops {
            // at a section there is nothing to add
            if stop.share <= c.share[from] + 1e-6 || stop.share >= c.share[to] - 1e-6 {
                continue;
            }
            for j in from..to {
                let (low, high) = (c.share[j], c.share[j + 1]);
                if stop.share < low || stop.share >= high {
                    continue;
                }
                let on = OnSide {
                    side: c.sides[j],
                    way: (stop.share - low) / (high - low),
                    share: stop.share,
                };
                row.push(Shared {
                    share: stop.share,
                    cut: self.work.cut_on(on, way)?,
                });
            }
        }
        Ok(())
    }

    /// The sections remade from true balls, if a tool goes with them
    fn on_balls(&self, room: &BallRoom<'_>, row: &[EdgeCut]) -> Option<Vec<EdgeCut>> {
        let c = self.chain;
        let mut close = None;
        for swings in [false, true] {
            for keeps in [false, true] {
                for hung in [Hung::Square, Hung::Kept] {
                    let how = Remake {
                        hung,
                        keeps,
                        swings,
                    };
                    let made = room.on_true_balls(c, row, how);
                    // the tool can only be better with another outer corner, and not the round
                    if !room.rolls_along(c, &made, BallSlack::Facets(0.0)) {
                        break;
                    }
                    if !self.makes_a_tool(&made) {
                        continue;
                    }
                    // one that is only as close as facets allow has to wait for a better one
                    if room.rolls_along(c, &made, BallSlack::Tight) {
                        return Some(made);
                    }
                    close.get_or_insert(made);
                }
            }
        }
        close
    }

    /// Whether these sections make the round of a ball, with a tool that does not pass through
    /// itself
    fn is_good(&self, room: &BallRoom<'_>, row: &[EdgeCut], within: BallSlack) -> bool {
        room.rolls_along(self.chain, row, within) && self.makes_a_tool(row)
    }

    /// Whether the sections make a tool that does not pass through itself
    fn makes_a_tool(&self, row: &[EdgeCut]) -> bool {
        let facets = row
            .iter()
            .map(|cut| cut.facets(self.work.tolerance))
            .fold(self.work.least, usize::max);
        let mut t = EdgeTool::default();
        let round = t.name(Surface::Free);
        let mut first = Vec::new();
        let mut last = Vec::new();
        for cut in row {
            let ring = t.ring_after(&cut.ring(facets), &last, self.work.weld());
            if last.is_empty() {
                first.clone_from(&ring);
            } else {
                t.tube(&last, &ring, round);
            }
            last = ring;
        }
        if self.chain.is_closed {
            t.tube(&last, &first, round);
        } else {
            t.cap(&first, TubeEnd::Start, round);
            t.cap(&last, TubeEnd::Finish, round);
        }
        t.finished().is_ok()
    }

    /// All sections in a row, without those that would run into others, and with the outside of the
    /// tool raised
    fn in_order(&self, all: &Spread) -> Vec<EdgeCut> {
        let (cuts, weld) = (&all.cuts, self.work.weld());
        let is_closed = self.chain.is_closed;
        let mut out = Vec::new();
        for (k, cut) in cuts.iter().enumerate() {
            let is_end = !is_closed && (k == 0 || k + 1 == cuts.len());
            // the outside of a corner patch belongs to all of its edges
            out.push(if cut.is_loose() && is_end {
                *cut
            } else {
                cut.raised(all.extra[k])
            });
            let mut before = cut.slimmed(0.2);
            for cut in &all.between[k] {
                // a corner patch may reach over it
                let slim = cut.slimmed(0.2);
                let next = cuts[self.on(k, 1)].slimmed(0.2);
                if before.is_before(&slim, weld) && slim.is_before(&next, weld) {
                    out.push(cut.raised(all.rises[k]));
                    before = slim;
                }
            }
        }
        with_ridges_in_order(out, is_closed)
    }

    /// Turns the sections square to the path of the ball, and spreads those between two places
    /// evenly along it
    ///
    /// Where the edge bends tightly the ball runs far ahead of it. Even steps along the edge would
    /// leave wide gaps there, and the directions of the edge say little. But any ball that touches
    /// both faces lies on the path, so the sections that there are show it, and better ones show it
    /// better
    fn follow_the_ball(&self, room: &BallRoom<'_>, all: &mut Spread) {
        let chord = self.work.tolerance.chord;
        let is_closed = self.chain.is_closed;
        let many = all.cuts.len();
        let sharp: Vec<bool> = (0..many).map(|k| self.is_sharp(k)).collect();
        let mut last_off = f64::INFINITY;
        for _ in 0..12 {
            let mut row: Vec<EdgeCut> = Vec::new();
            let mut start = Vec::with_capacity(many);
            let mut corners = Vec::new();
            for k in 0..many {
                start.push(row.len());
                row.push(all.cuts[k]);
                corners.push(sharp[k]);
                row.extend(&all.between[k]);
                corners.resize(row.len(), false);
            }
            let n = row.len();
            let path: Vec<V3> = row
                .iter()
                .map(|cut| room.ground().center_beside(cut))
                .collect();
            let off = path
                .iter()
                .zip(&row)
                .map(|(&p, cut)| (p - cut.middle()).len())
                .fold(0.0, f64::max);
            let points: Vec<Option<V3>> = path.iter().copied().map(Some).collect();
            let planes: Vec<V3> = row.iter().map(|cut| cut.plane).collect();
            let line = Line {
                is_sharp: &corners,
                is_closed,
            };
            // with steps of an even length instead, more posts that lean have a foot that fails
            let ways: Vec<V3> = (0..n)
                .map(|i| {
                    line.steps_beside(&points, &planes, STEADY * chord, i, StepEnd::AtPoint)
                        .circle_way()
                        .unwrap_or(planes[i])
                })
                .collect();
            for k in 0..many {
                let i = start[k];
                let is_end = !is_closed && (k == 0 || k + 1 == many);
                if !is_end
                    && !sharp[k]
                    && all.cuts[k].is_square()
                    && let Some(cut) =
                        self.cut_on_path(room, [path[i], ways[i]], self.at(k), &all.cuts[k])
                {
                    all.cuts[k] = cut;
                }
                let count = all.between[k].len();
                if count == 0 || !row[i].is_square() || !row[(i + 1) % n].is_square() {
                    continue;
                }
                let part: Vec<OnPath> = (i..=i + count + 1)
                    .map(|j| j % n)
                    .map(|j| OnPath {
                        cut: row[j],
                        center: path[j],
                        way: ways[j],
                    })
                    .collect();
                all.between[k] = self.spread_on_path(room, k, &part);
            }
            // the sections of this turn are better than the ones that were measured
            if off < 0.5 * chord {
                break;
            }
            // where no ball fits, no turn gets any closer
            if off > 0.8 * last_off {
                break;
            }
            last_off = off;
        }
    }

    /// The sections between a place and the next one, at even steps of a path that sections there
    /// have shown
    fn spread_on_path(&self, room: &BallRoom<'_>, k: usize, part: &[OnPath]) -> Vec<EdgeCut> {
        let last = part.len() - 1;
        // how far the ball has come, and how far the contacts swing and turn on the whole way
        let mut far = vec![0.0];
        let mut wide = 0.0;
        let mut turn = 0.0;
        for w in part.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            let step = (b.center - a.center).len();
            far.push(far[far.len() - 1] + step);
            let ([al, ar], [bl, br]) = (a.cut.contacts(), b.cut.contacts());
            wide += step.max((al - bl).len()).max((ar - br).len());
            turn += angle_between(a.way, b.way);
        }
        let steps = ((wide * turn / 8.0 / self.work.tolerance.chord).sqrt() - 0.05)
            .ceil()
            .clamp(1.0, 500.0) as usize;
        let mut out = Vec::with_capacity(steps);
        let mut i = 1;
        for step in 1..steps {
            let share = step as f64 / steps as f64;
            let goal = far[last] * share;
            while i < last && far[i] < goal {
                i += 1;
            }
            let (from, to) = (&part[i - 1], &part[i]);
            let t = if far[i] - far[i - 1] < 1e-9 {
                0.5
            } else {
                (goal - far[i - 1]) / (far[i] - far[i - 1])
            };
            let way = (from.way * (1.0 - t) + to.way * t).unit();
            let center = from.center * (1.0 - t) + to.center * t;
            let like = if t < 0.5 { &from.cut } else { &to.cut };
            out.extend(self.cut_on_path(room, [center, way], self.along_edge(k, share), like));
        }
        out
    }

    /// The section through a point of the path, whose outer corner hangs on the edge at `foot`
    ///
    /// Its plane may cross a bent edge at several places, and only one of them has this ball beside
    /// it. Beside a very narrow crotch it may miss the edge that belongs to the ball, so there the
    /// ball alone gives the section
    fn cut_on_path(
        &self,
        room: &BallRoom<'_>,
        [center, way]: [V3; 2],
        foot: V3,
        like: &EdgeCut,
    ) -> Option<EdgeCut> {
        let c = self.chain;
        let mut best = None;
        let mut nearest = f64::INFINITY;
        for (i, &side) in c.sides.iter().enumerate() {
            let (a, b) = (self.points[i], self.points[(i + 1) % self.points.len()]);
            let (before, past) = ((a - center).dot(way), (b - center).dot(way));
            if before * past > 0.0 || before == past {
                continue;
            }
            let t = before / (before - past);
            let on = OnSide {
                side,
                way: t,
                share: c.share[i] + (c.share[i + 1] - c.share[i]) * t,
            };
            let Ok(cut) = self.work.cut_on(on, way) else {
                continue;
            };
            let gap = (cut.middle() - center).len();
            if gap >= nearest.min(0.5 * cut.radius) {
                continue;
            }
            nearest = gap;
            best = Some(EdgeCut {
                beside: foot - cut.at,
                ..cut
            });
        }
        best.or_else(|| {
            let from = like.middle();
            let contacts = like.contacts().map(|p| center + (p - from));
            let ball = room
                .ground()
                .ball_near(center, contacts, like.radius, 0.0)?;
            Some(ball.square_to(way, foot, like.radius))
        })
    }

    /// A point of the edge between a place and the next one
    fn along_edge(&self, k: usize, share: f64) -> V3 {
        let next = self.on(k, 1);
        let row: Vec<V3> = std::iter::once(self.at(k))
            .chain(self.points_between(k, next))
            .chain([self.at(next)])
            .collect();
        let whole = row.windows(2).fold(0.0, |sum, w| sum + (w[1] - w[0]).len());
        let mut left = whole * share;
        for w in row.windows(2) {
            let step = (w[1] - w[0]).len();
            if left <= step && step > 0.0 {
                return w[0] + (w[1] - w[0]) * (left / step);
            }
            left -= step;
        }
        row[row.len() - 1]
    }

    /// A section beside a point between the `k`-th place and the next one
    fn cut_near(&self, k: usize, target: V3, way: V3) -> Result<Shared, Flaw> {
        let c = self.chain;
        let n = c.sides.len();
        let next = self.on(k, 1);
        let line = (self.at(next) - self.at(k)).unit();
        let after = |i: usize| self.points[(i + 1) % self.points.len()];
        // the side of the edge beside that point
        let mut i = self.places[k];
        while (i + 1) % n != self.places[next] % n && (after(i) - target).dot(line) < 0.0 {
            i = (i + 1) % n;
        }
        let from = self.points[i];
        // the loop stops at a side that passes the point, so this only guards against rounding
        let span = (after(i) - from).dot(line);
        let t = if span.abs() < 1e-9 {
            0.5
        } else {
            ((target - from).dot(line) / span).clamp(0.0, 1.0)
        };
        let share = c.share[i] + (c.share[i + 1] - c.share[i]) * t;
        let on = OnSide {
            side: c.sides[i],
            way: t,
            share,
        };
        let cut = self.work.cut_on(on, way)?;
        Ok(Shared { share, cut })
    }
}

/// A section and the ball beside it: where that is, and which way it rolls there
struct OnPath {
    cut: EdgeCut,
    center: V3,
    way: V3,
}

/// The number of pieces between two sections that keep both contacts within the tolerance
fn sections_between(tolerance: Tolerance, a: &EdgeCut, b: &EdgeCut) -> usize {
    let turn = angle_between(a.plane, b.plane);
    let ([al, ar], [bl, br]) = (a.contacts(), b.contacts());
    let step = (a.at - b.at)
        .len()
        .max((al - bl).len())
        .max((ar - br).len())
        .max((a.middle() - b.middle()).len());
    // an arc of this length and turn stands an eighth of their product away from its chord
    ((step * turn / 8.0 / tolerance.chord).sqrt() - 0.05)
        .ceil()
        .max(1.0) as usize
}
