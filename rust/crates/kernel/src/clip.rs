//! Cuts polygons with holes into triangles

mod ears;
mod holes;
#[cfg(kani)]
mod proofs;

use crate::bounds::Bounds;
use crate::budget::{Limit, step};
use crate::ids::{Id, PointId, Side};
use crate::region::{passes_right, segment_gap};
use crate::tolerance::SPECK;
use crate::vector::{V2, v2, v3};
use ears::{Ear, EarIndex, Hindrance, Rating, runs_inside};
use holes::LoopIndex;

pub(crate) use ears::SCANNED;

/// One of the two sides of an edge that is not part of a triangle yet
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EdgeSide {
    edge: u32,
    /// The other side of the same edge has the other value
    back: bool,
}

impl EdgeSide {
    #[inline]
    pub(crate) fn new(edge: usize, back: bool) -> Self {
        Self {
            edge: u32::try_from(edge).expect("a cut has fewer than 4 billion edges"),
            back,
        }
    }

    /// The same edge from the other side
    #[inline]
    pub(crate) fn across(self) -> Self {
        Self {
            back: !self.back,
            ..self
        }
    }

    pub(crate) fn edge(self) -> usize {
        self.edge as usize
    }

    pub(crate) fn is_back(self) -> bool {
        self.back
    }

    /// A number for each side of all edges
    fn row(self) -> usize {
        2 * self.edge() + usize::from(self.back)
    }
}

/// One side of a mesh edge during assembly
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Seam {
    /// One side of an edge of the polygons that are cut
    Edge(EdgeSide),
    /// A side of a finished triangle
    Side(Side),
}

impl Seam {
    #[inline]
    pub(crate) fn edge(edge: usize, back: bool) -> Self {
        Self::Edge(EdgeSide::new(edge, back))
    }
}

/// Triangles with the sides that lie opposite each other
#[derive(Debug, Default)]
pub(crate) struct Weave {
    /// How many triangles there are already, as the new ones get the numbers behind them
    pub(crate) first: usize,
    pub(crate) corners: Vec<[PointId; 3]>,
    pub(crate) joins: Vec<(Seam, Seam)>,
}

impl Weave {
    pub(crate) fn join(&mut self, a: Seam, b: Seam) {
        self.joins.push((a, b));
    }
}

/// Follows the joins through edges and vanished slivers until each links two sides of triangles
///
/// Each such pair comes twice, once from either side
pub(crate) fn settle_joins(joins: &[(Seam, Seam)]) -> Vec<(Side, Side)> {
    let rows = joins
        .iter()
        .flat_map(|&(a, b)| [a, b])
        .filter_map(|s| match s {
            Seam::Edge(e) => Some(2 * e.edge() + 2),
            Seam::Side(_) => None,
        })
        .max()
        .unwrap_or(0);
    let mut beyond = vec![Seam::edge(0, false); rows];
    for &(a, b) in joins {
        for (one, other) in [(a, b), (b, a)] {
            if let Seam::Edge(e) = one {
                beyond[e.row()] = other;
            }
        }
    }
    let end_of = |mut s: Seam| loop {
        match s {
            Seam::Side(h) => return h,
            Seam::Edge(e) => s = beyond[e.across().row()],
        }
    };
    let mut links = Vec::with_capacity(joins.len());
    for &(a, b) in joins {
        for (one, other) in [(a, b), (b, a)] {
            if let Seam::Side(h) = one {
                links.push((h, end_of(other)));
            }
        }
    }
    links
}

/// A polygon corner. `opposite` lies across the edge from this corner to `next`
#[derive(Clone, Copy, Debug)]
struct Node {
    at: V2,
    vertex: PointId,
    opposite: Seam,
    prev: usize,
    next: usize,
    quality: f64,
}

/// Cuts polygons with holes into triangles by removing ears
///
/// Every polygon edge ends up on exactly one triangle even when rounding makes the outline touch or
/// cross itself slightly, so the result always stays connected to its neighbors
#[derive(Debug, Default)]
pub(crate) struct Clipper {
    nodes: Vec<Node>,
    loops: Vec<usize>,
    /// The number of the next edge that a bridge adds, above those of all polygons
    pub(crate) next_edge: usize,
}

/// Heights below this count as flat while choosing ears
const FLAT: f64 = 1e-9;
/// Quality of a corner that cannot be an ear
const BLOCKED: f64 = -1.0;
/// Quality of a corner that goes before all others
const FIRST: f64 = 2.0;
/// The steps that it takes to look at a corner through the index
const EAR: usize = 32;

/// Signed distance of `p` to the left of the line from `a` to `b`
#[inline]
pub(crate) fn left_of(a: V2, b: V2, p: V2) -> f64 {
    let d = b - a;
    let n = d.len();
    if n > 0.0 { d.cross(p - a) / n } else { 0.0 }
}

/// Whether `m` lies in the interior angle at `at` of a counterclockwise outline
fn is_in_wedge(prev: V2, at: V2, next: V2, m: V2) -> bool {
    let is_convex = (next - at).cross(prev - at) >= 0.0;
    let after = (next - at).cross(m - at) >= 0.0;
    let before = (m - at).cross(prev - at) >= 0.0;
    if is_convex {
        after && before
    } else {
        after || before
    }
}

impl Clipper {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Forgets all polygons and keeps the memory
    pub(crate) fn clear(&mut self) {
        self.nodes.clear();
        self.loops.clear();
    }

    /// How many corners there are, which is the number of the next one
    pub(crate) fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Adds a corner that leads to the corner `next`
    pub(crate) fn add(&mut self, at: V2, vertex: PointId, opposite: Seam, next: usize) {
        self.nodes.push(Node {
            at,
            vertex,
            opposite,
            prev: 0,
            next,
            quality: BLOCKED,
        });
    }

    /// Links the loop through `head` backwards and registers it
    pub(crate) fn close_loop(&mut self, head: usize) {
        let mut i = head;
        loop {
            let next = self.nodes[i].next;
            self.nodes[next].prev = i;
            i = next;
            if i == head {
                break;
            }
        }
        self.loops.push(head);
    }

    /// Registers every loop of the corners added so far for whose first corner `takes` is true.
    /// `next` holds the corner that each leads to
    pub(crate) fn close_loops(&mut self, next: &[usize], takes: impl Fn(usize) -> bool) {
        let mut seen = vec![false; next.len()];
        for i in 0..next.len() {
            if seen[i] || !takes(i) {
                continue;
            }
            self.close_loop(i);
            let mut j = i;
            loop {
                seen[j] = true;
                j = next[j];
                if j == i {
                    break;
                }
            }
        }
    }

    /// The corners of a loop, from `head` on
    #[inline]
    fn walk(&self, head: usize) -> impl Iterator<Item = usize> {
        let mut next = Some(head);
        std::iter::from_fn(move || {
            let i = next?;
            next = Some(self.nodes[i].next).filter(|&n| n != head);
            Some(i)
        })
    }

    /// Both ends of the edge that leaves a corner
    #[inline]
    fn edge(&self, i: usize) -> (V2, V2) {
        let n = &self.nodes[i];
        (n.at, self.nodes[n.next].at)
    }

    fn area(&self, head: usize) -> f64 {
        let origin = self.nodes[head].at;
        let mut twice = 0.0;
        for i in self.walk(head).skip(1) {
            let (a, b) = self.edge(i);
            twice += (a - origin).cross(b - origin);
        }
        twice / 2.0
    }

    /// Whether the edge from a corner passes to the right of a point
    fn passes_right(&self, i: usize, p: V2) -> bool {
        let (a, b) = self.edge(i);
        passes_right(a, b, p)
    }

    fn encloses(&self, head: usize, p: V2) -> bool {
        self.walk(head).filter(|&i| self.passes_right(i, p)).count() % 2 == 1
    }

    /// Splits the bridge from `a` to `b` so one loop walks along both of its sides
    fn bridge(&mut self, a: usize, b: usize) {
        let edge = self.next_edge;
        self.next_edge += 1;
        let na = self.nodes[a];
        let nb = self.nodes[b];
        let a2 = self.nodes.len();
        let b2 = a2 + 1;
        // a -> b and b2 -> a2 are the two directions, the copies keep the old continuations
        self.nodes.push(Node { prev: b2, ..na });
        self.nodes.push(Node {
            next: a2,
            opposite: Seam::edge(edge, false),
            ..nb
        });
        self.nodes[na.next].prev = a2;
        self.nodes[nb.prev].next = b2;
        self.nodes[b2].prev = nb.prev;
        self.nodes[a].next = b;
        self.nodes[a].opposite = Seam::edge(edge, true);
        self.nodes[b].prev = a;
    }

    /// Corner of the loop through `head` that sees `m`, looking right first
    fn visible(&self, index: &mut LoopIndex, head: usize, m: V2) -> Result<Option<usize>, Limit> {
        let mut best = None;
        let mut hit = f64::INFINITY;
        let mut near = Vec::new();
        index.near(
            self,
            head,
            Bounds {
                low: v3(m.x - FLAT, m.y, 0.0),
                high: v3(f64::INFINITY, m.y, 0.0),
            },
            &mut near,
        );
        step(1 + near.len())?;
        for &i in &near {
            let (a, b) = self.edge(i);
            // a counterclockwise outline goes up on the right of an inside point
            if a.y <= m.y && b.y > m.y {
                let x = a.x + (b.x - a.x) * (m.y - a.y) / (b.y - a.y);
                if x >= m.x - FLAT && x < hit {
                    hit = x;
                    best = Some(if a.x > b.x { i } else { self.nodes[i].next });
                }
            }
        }
        let Some(first) = best else {
            return Ok(None);
        };
        // a corner inside the triangle m, hit, first blocks the view. The one closest in angle is
        // visible
        let target = self.nodes[first].at;
        let crossing = v2(hit, m.y);
        let mut winner = first;
        // a corner has to beat the one already found, which can lie at the same height as m
        let mut slope = if target.x > m.x {
            (target.y - m.y).abs() / (target.x - m.x)
        } else {
            f64::INFINITY
        };
        // the triangle, counterclockwise
        let view = if target.y >= m.y {
            [m, crossing, target]
        } else {
            [m, target, crossing]
        };
        // where the look right ends in a corner, corners behind it lie on the same line and are
        // hidden
        let farthest = hit.max(target.x);
        let low = v3(m.x, m.y.min(target.y), 0.0);
        index.near(
            self,
            head,
            Bounds {
                low,
                high: v3(farthest, m.y.max(target.y), 0.0),
            }
            .grown(SPECK),
            &mut near,
        );
        step(1 + near.len())?;
        for &i in &near {
            let p = self.nodes[i].at;
            if p == target || p.x <= m.x || p.x > farthest {
                continue;
            }
            let is_inside = (0..3).all(|k| left_of(view[k], view[(k + 1) % 3], p) >= -FLAT);
            if !is_inside {
                continue;
            }
            let s = (p.y - m.y).abs() / (p.x - m.x);
            let best = self.nodes[winner].at;
            // of two corners in one line the nearer one hides the other, whatever rounding does to
            // the angles
            let off = if p.x < best.x {
                left_of(m, best, p)
            } else {
                left_of(m, p, best)
            };
            let is_better = if off.abs() <= FLAT {
                p.x < best.x
            } else {
                s < slope
            };
            if is_better {
                slope = s;
                winner = i;
            }
        }
        // a position can carry several corners after earlier bridges, take the one whose wedge
        // holds m
        let at = self.nodes[winner].at;
        index.near(self, head, Bounds::point(at.at_height(0.0)), &mut near);
        let holds = |&i: &usize| {
            let n = self.nodes[i];
            n.at == at && is_in_wedge(self.nodes[n.prev].at, n.at, self.nodes[n.next].at, m)
        };
        Ok(Some(near.into_iter().find(holds).unwrap_or(winner)))
    }

    /// The outline that a hole belongs to
    ///
    /// A hole can touch its outline or even fill all of it, so no single corner tells inside from
    /// outside. The outline that the hole sticks out of the least is the right one. A sliver that
    /// rounding turned around looks like a hole too, and has no home
    fn home_of(&self, hole: usize, outer: &[usize]) -> Result<Option<usize>, Limit> {
        let mut home = None;
        let mut least = SPECK;
        let mut smallest = f64::INFINITY;
        for &head in outer {
            let mut out = 0f64;
            for i in self.walk(hole) {
                // both questions below go around the whole outline
                step(self.nodes.len())?;
                let p = self.nodes[i].at;
                if !self.encloses(head, p) {
                    out = out.max(self.gap(head, p));
                }
                if out > least {
                    break;
                }
            }
            // rounding puts corners on a shared rim a little outside, which must not beat a closer
            // outline
            if out <= FLAT {
                out = 0.0;
            }
            let area = self.area(head);
            if out < least || out == least && area < smallest {
                least = out;
                smallest = area;
                home = Some(head);
            }
        }
        Ok(home)
    }

    /// Distance from a point to the loop through `head`
    fn gap(&self, head: usize, p: V2) -> f64 {
        self.walk(head).fold(f64::INFINITY, |least, i| {
            let (a, b) = self.edge(i);
            least.min(segment_gap(p, a, b))
        })
    }

    /// Corner of the loop through `head` that lies closest to `p`
    fn closest(&self, head: usize, p: V2) -> usize {
        let gap = |i: usize| (self.nodes[i].at - p).len();
        self.walk(head)
            .fold(head, |best, i| if gap(i) < gap(best) { i } else { best })
    }

    /// Joins each hole to the outline around it, and leaves one loop per separate polygon
    fn absorb_holes(&mut self, scanned: usize) -> Result<Vec<usize>, Limit> {
        let needs_index = self.nodes.len() > scanned && self.loops.len() > 1;
        let mut index = if needs_index {
            LoopIndex::new(self)
        } else {
            LoopIndex::none()
        };
        let mut outer = Vec::new();
        let mut holes = Vec::new();
        for &head in &self.loops {
            if self.area(head) >= 0.0 {
                outer.push(head);
                index.stand(head);
            } else {
                // start from the rightmost corner
                let x = |i: usize| self.nodes[i].at.x;
                holes.push(
                    self.walk(head)
                        .fold(head, |right, i| if x(i) > x(right) { i } else { right }),
                );
            }
        }
        // coordinates are finite, and -0 and 0 have to count as equal here
        let x = |i: usize| self.nodes[i].at.x + 0.0;
        holes.sort_by(|&a, &b| x(b).total_cmp(&x(a)).then(a.cmp(&b)));
        for hole in holes {
            let home = if index.is_used() {
                index.home_of(self, hole, &outer)?
            } else {
                self.home_of(hole, &outer)?
            };
            if let Some(head) = home {
                let at = self.nodes[hole].at;
                let corner = self
                    .visible(&mut index, head, at)?
                    .unwrap_or_else(|| self.closest(head, at));
                self.bridge(corner, hole);
                index.absorb(self, head, corner, hole);
            } else {
                outer.push(hole);
                index.stand(hole);
            }
        }
        Ok(outer)
    }

    /// What the corner alone tells about cutting it off
    fn shape(&self, i: usize) -> Rating {
        let n = self.nodes[i];
        let ear = Ear {
            a: self.nodes[n.prev].at,
            b: n.at,
            d: self.nodes[n.next].at,
        };
        // a doubled point or a spike that runs back along itself covers nothing. Removing these
        // first zips up rings of no width, which other ears would fill and then cover again
        // backwards
        let u = ear.b - ear.a;
        let v = ear.d - ear.b;
        if u.len() <= FLAT || v.len() <= FLAT {
            return Rating::Known(FIRST);
        }
        if u.dot(v) < 0.0 && u.cross(v).abs() / u.len().max(v.len()) <= FLAT {
            return Rating::Known(FIRST);
        }
        // the corner has to lie right of the cut
        if left_of(ear.a, ear.d, ear.b) >= -FLAT {
            Rating::Known(BLOCKED)
        } else {
            Rating::Open(ear)
        }
    }

    /// How good a triangle the corner makes, or `BLOCKED`
    fn rate(&self, i: usize) -> f64 {
        let ear = match self.shape(i) {
            Rating::Known(quality) => return quality,
            Rating::Open(ear) => ear,
        };
        let n = self.nodes[i];
        let mut is_close = false;
        let mut k = self.nodes[n.next].next;
        while k != n.prev {
            match ear.hindrance(self.nodes[k].at) {
                Hindrance::None => {}
                Hindrance::Close => is_close = true,
                Hindrance::Blocks => return BLOCKED,
            }
            k = self.nodes[k].next;
        }
        // where the outline touches itself, a side can run through the ear with both ends on its
        // rim
        let sides = ear.sides();
        let mut here = ear.depths(sides, ear.d);
        k = n.next;
        while k != n.prev {
            k = self.nodes[k].next;
            let there = ear.depths(sides, self.nodes[k].at);
            if runs_inside(here, there) {
                return BLOCKED;
            }
            here = there;
        }
        ear.quality(is_close)
    }

    /// Triangulates every loop into `w`
    ///
    /// The triangles do not depend on `scanned`, the most corners to look through without an index
    pub(crate) fn clip(&mut self, w: &mut Weave, scanned: usize) -> Result<(), Limit> {
        for head in self.absorb_holes(scanned)? {
            self.clip_loop(head, scanned, w)?;
        }
        Ok(())
    }

    fn clip_loop(&mut self, start: usize, scanned: usize, w: &mut Weave) -> Result<(), Limit> {
        let mut head = start;
        let mut count = self.walk(head).count();
        let mut index = if count > scanned {
            EarIndex::new(&self.nodes, head)
        } else {
            EarIndex::none()
        };
        // without the index a corner is compared with all others
        let one = |count: usize| if count > scanned { EAR } else { 1 + count };
        if count > 3 {
            self.grade_all(head, one(count), &mut index)?;
        }
        let mut is_fresh = true;
        while count > 3 {
            let mut best = self.best_from(head, &index);
            if self.nodes[best].quality == BLOCKED {
                if !is_fresh {
                    // an earlier cut may have removed the corner in the way
                    self.grade_all(head, one(count), &mut index)?;
                    is_fresh = true;
                    continue;
                }
                step(count)?;
                best = self.flattest(head);
            }
            let n = self.nodes[best];
            self.emit(best, w);
            if index.is_used() {
                index.remove(best, n.prev, self.nodes[n.next].at);
            }
            head = n.prev;
            count -= 1;
            step(3 * one(count))?;
            self.grade(n.prev, &mut index);
            self.grade(n.next, &mut index);
            is_fresh = false;
        }
        if count == 3 {
            self.emit(head, w);
        }
        // two corners left over: both polygon edges run between the same vertices, so join what
        // lies across
        if count == 2 {
            w.join(
                self.nodes[head].opposite,
                self.nodes[self.nodes[head].next].opposite,
            );
        }
        Ok(())
    }

    /// Finds out how good a corner is now
    fn grade(&mut self, i: usize, index: &mut EarIndex) {
        if !index.is_used() {
            self.nodes[i].quality = self.rate(i);
            return;
        }
        let quality = match self.shape(i) {
            Rating::Known(quality) => quality,
            Rating::Open(ear) => index.judge(ear),
        };
        self.nodes[i].quality = quality;
        index.rate(i, quality);
    }

    /// Finds out how good all corners are, where one of them counts for `steps`
    fn grade_all(&mut self, head: usize, steps: usize, index: &mut EarIndex) -> Result<(), Limit> {
        let mut i = head;
        loop {
            step(steps)?;
            self.grade(i, index);
            i = self.nodes[i].next;
            if i == head {
                return Ok(());
            }
        }
    }

    /// The best corner, and the first one from `head` on if several are as good
    fn best_from(&self, head: usize, index: &EarIndex) -> usize {
        if index.is_used() {
            return index.best_from(head);
        }
        let quality = |i: usize| self.nodes[i].quality;
        self.walk(head).fold(
            head,
            |best, i| if quality(i) > quality(best) { i } else { best },
        )
    }

    /// With no proper ear left, the corner whose triangle covers the least
    fn flattest(&self, head: usize) -> usize {
        let mut best = head;
        let mut least = f64::INFINITY;
        for i in self.walk(head) {
            let n = self.nodes[i];
            let a = self.nodes[n.prev].at;
            let d = self.nodes[n.next].at;
            let turn = (n.at - a).cross(d - n.at);
            // a corner that turns the wrong way would flip its triangle
            let cost = if turn < 0.0 { -2.0 * turn } else { turn };
            if cost < least {
                least = cost;
                best = i;
            }
        }
        best
    }

    /// Writes the triangle at corner `i` and cuts it off
    fn emit(&mut self, i: usize, w: &mut Weave) {
        let n = self.nodes[i];
        let p = self.nodes[n.prev];
        let q = self.nodes[n.next];
        let [first, second, third] = crate::Triangle::new(w.first + w.corners.len()).sides();
        w.corners.push([p.vertex, n.vertex, q.vertex]);
        w.join(Seam::Side(first), p.opposite);
        w.join(Seam::Side(second), n.opposite);
        if q.next == n.prev {
            w.join(Seam::Side(third), q.opposite);
        }
        self.nodes[n.prev].next = n.next;
        self.nodes[n.prev].opposite = Seam::Side(third);
        self.nodes[n.next].prev = n.prev;
    }
}

#[cfg(test)]
mod tests;
