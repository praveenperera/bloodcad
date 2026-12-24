//! `cad/edge.blood`, `edge_walk`, `edge_tool`, `edge_build`, `edge_roll` and `round_faces`: round edges
//!
//! Ported for edges that close to a ring without a sharp corner. Not ported: edges with ends, miters, corners where
//! three edges or more meet, outer and inner edges in one call, flats in place of rounds, uneven radii

use crate::boolean::{cut, intersect, union};
use crate::bounds::Bounds;
use crate::clean::height_and_normal;
use crate::faces::{FaceNumber, Faces};
use crate::fault::Fault;
use crate::math::{ORIGIN, V2, V3, atan2, v2};
use crate::pick::{ChosenEdges, edge_gap2, midway};
use crate::solid::{ShapeError, Solid, after, before};
use crate::surface::{Axis, Surface, squared};
use crate::sweep::Soup;
use crate::tolerance::{LEVEL, MOST_POINTS, REACH, SPECK, Tolerance};
use crate::tree::{BoxTree, by_key};
use crate::trig::{sin, tan};

const SAME_FACE: f64 = 0.939_692_620_785_908_4;
pub(crate) const FLAT_EDGE: f64 = 0.017;
const HEADING: f64 = 0.1;
const STEADY: f64 = 20.0;
const CLOSE_BY: usize = 4;
const FACET_RIDGE: f64 = 0.02;

/// Rounds edges with one radius. Outer edges lose material and inner edges gain some
pub fn fillet(s: &Solid, edges: &ChosenEdges, radius: f64) -> Result<Solid, Fault> {
    let sides = edges.sides_on(s)?;
    if radius == 0.0 {
        return Ok(s.clone());
    }
    if !(radius > SPECK && radius <= REACH) {
        return Err(Fault::BadSize);
    }
    worked_edges(s, sides, radius, Tolerance::standard())
}

#[derive(Clone, Copy)]
struct EdgeMark {
    from: V3,
    to: V3,
}

fn worked_edges(s: &Solid, sides: &[usize], radius: f64, tolerance: Tolerance) -> Result<Solid, Fault> {
    let all = s.whole_edges(sides);
    if all.iter().any(|&h| s.edge_bulge(h).abs() < FLAT_EDGE) {
        return Err(Fault::BadEdge);
    }
    let mut chosen = vec![false; s.corners.len()];
    for &h in &all {
        chosen[h] = true;
        chosen[s.pair[h]] = true;
    }
    for h in 0..s.corners.len() {
        if chosen[h] && s.kinds_at(h, &chosen).1 > 0 {
            return Err(Fault::NotPorted("corners where outer and inner edges meet"));
        }
    }
    let mut steps: [Vec<EdgeMark>; 2] = [vec![], vec![]];
    for &h in &all {
        let step = usize::from(s.edge_bulge(h) > 0.0);
        steps[step].push(EdgeMark { from: s.corner(h), to: s.corner(after(h)) });
    }
    let step = match &steps {
        [inner, outer] if outer.is_empty() => inner,
        [inner, outer] if inner.is_empty() => outer,
        _ => return Err(Fault::NotPorted("outer and inner edges in one call")),
    };
    let found = step_sides(s, &all, step);
    let mut marks = vec![false; s.corners.len()];
    for &h in &found {
        marks[h] = true;
        marks[s.pair[h]] = true;
    }
    EdgeWork { solid: s, chosen: marks, radius, tolerance }.apply()
}

fn step_sides(s: &Solid, all: &[usize], step: &[EdgeMark]) -> Vec<usize> {
    let mut out = vec![];
    for &h in all {
        for m in step {
            if s.corner(h).minus(m.from).len() == 0.0 && s.corner(after(h)).minus(m.to).len() == 0.0 {
                out.push(h);
            }
        }
    }
    out
}

/// Where a walk over the surface goes on
#[derive(Clone, Copy)]
enum TrailSpot {
    Corner(usize),
    Side(usize),
}

#[inline]
fn plane_height(p: V3, at: V3, normal: V3, slack: f64) -> f64 {
    let d = p.minus(at).dot(normal);
    if d.abs() <= slack { 0.0 } else { d }
}

impl Solid {
    pub(crate) fn whole_edges(&self, sides: &[usize]) -> Vec<usize> {
        let mut seen = vec![false; self.corners.len()];
        let mut out = sides.to_vec();
        let mut work = vec![];
        for &h in sides {
            seen[h] = true;
            seen[self.pair[h]] = true;
            work.push((h, true));
            work.push((self.pair[h], false));
        }
        while let Some((h, ahead)) = work.pop() {
            let back = self.pair[h];
            let mut next = None;
            let mut many = false;
            for k in self.fan(back) {
                if k == back || self.runs_on(k) || self.edge_bulge(k) * self.edge_bulge(h) <= 0.0 {
                    continue;
                }
                if !self.is_one_curve(h, k)
                    && self.along(k).dot(self.along(h)) < SAME_FACE
                    && self.heading(k).dot(self.heading(back)) > -SAME_FACE
                {
                    continue;
                }
                many |= next.is_some();
                next = Some(k);
            }
            let Some(k) = next else { continue };
            if many || seen[k] {
                continue;
            }
            seen[k] = true;
            seen[self.pair[k]] = true;
            out.push(if ahead { k } else { self.pair[k] });
            work.push((k, ahead));
        }
        out
    }
    fn heading(&self, h: usize) -> V3 {
        let start = self.corner(h);
        let mut k = h;
        loop {
            let way = self.corner(after(k)).minus(start);
            if way.len() >= HEADING {
                return way.unit();
            }
            let mut next = None;
            let back = self.pair[k];
            for o in self.fan(back) {
                if o == back || self.runs_on(o) {
                    continue;
                }
                if next.is_some() || self.edge_bulge(o) * self.edge_bulge(h) <= 0.0 {
                    return way.unit();
                }
                next = Some(o);
            }
            match next {
                Some(o) if o != h => k = o,
                _ => return way.unit(),
            }
        }
    }
    /// How many chosen edges at a corner are of the same kind, and how many of the other
    fn kinds_at(&self, h: usize, chosen: &[bool]) -> (usize, usize) {
        let mut same = 0;
        let mut other = 0;
        for k in self.fan(h) {
            if chosen[k] {
                if self.edge_bulge(k) * self.edge_bulge(h) > 0.0 {
                    same += 1;
                } else {
                    other += 1;
                }
            }
        }
        (same, other)
    }
    pub(crate) fn is_smooth(&self, h: usize) -> bool {
        self.normal(h / 3).unit().dot(self.normal(self.pair[h] / 3).unit()) >= SAME_FACE
    }
    pub(crate) fn bulge(&self, h: usize) -> f64 {
        self.normal(h / 3).unit().cross(self.normal(self.pair[h] / 3).unit()).dot(self.along(h))
    }
    pub(crate) fn outward_at(&self, h: usize, p: V3) -> Option<V3> {
        let surface = self.surface_at(h);
        if !matches!(surface, Surface::Unknown { flat: true, .. }) {
            return surface.outward_beside(p);
        }
        let [a, b, c] = self.triangle(h / 3);
        let (height, normal) = height_and_normal(a, b, c);
        if height > SPECK { Some(normal) } else { None }
    }
    fn surface_at(&self, h: usize) -> Surface {
        self.faces.surfaces[self.faces.of[h / 3].index]
    }
    fn true_bulge(&self, h: usize) -> Option<f64> {
        let g = self.pair[h];
        if self.faces.of[h / 3] == self.faces.of[g / 3] {
            return None;
        }
        let middle = midway(self.corner(h), self.corner(after(h)));
        let a = self.outward_at(h, middle)?;
        let b = self.outward_at(g, middle)?;
        if a.dot(b) <= 0.0 {
            return None;
        }
        let turn = a.cross(b);
        Some(if turn.dot(self.along(h)) < 0.0 { -turn.len() } else { turn.len() })
    }
    fn is_one_curve(&self, h: usize, k: usize) -> bool {
        let of = &self.faces.of;
        let bends = |h: usize| self.true_bulge(h).is_some_and(|turn| turn.abs() >= FLAT_EDGE);
        of[h / 3] == of[k / 3] && of[self.pair[h] / 3] == of[self.pair[k] / 3] && bends(h) && bends(k)
    }
    /// Whether the surface goes on over an edge without a crease
    pub(crate) fn runs_on(&self, h: usize) -> bool {
        self.is_smooth(h) && self.true_bulge(h).is_none_or(|turn| turn.abs() < FLAT_EDGE)
    }
    fn edge_bulge(&self, h: usize) -> f64 {
        if self.is_smooth(h) { self.true_bulge(h).unwrap_or_else(|| self.bulge(h)) } else { self.bulge(h) }
    }
    pub(crate) fn along(&self, h: usize) -> V3 {
        self.corner(after(h)).minus(self.corner(h)).unit()
    }
    fn fan(&self, h: usize) -> Vec<usize> {
        let mut out = vec![];
        let mut k = h;
        loop {
            out.push(k);
            k = self.pair[before(k)];
            if k == h {
                return out;
            }
        }
    }
    fn sector(&self, first: usize, last: usize) -> Vec<usize> {
        let mut out = vec![];
        let mut k = first;
        loop {
            out.push(k);
            if k / 3 == last / 3 || out.len() > self.corners.len() {
                return out;
            }
            k = self.pair[before(k)];
        }
    }
    fn leave_corner(&self, sector: &[usize], normal: V3, rising: bool) -> Option<TrailSpot> {
        let at = self.corner(sector[0]);
        let slack = 1e-9 * (1.0 + at.len());
        for &k in sector {
            let b = plane_height(self.corner(after(k)), at, normal, slack);
            let c = plane_height(self.corner(before(k)), at, normal, slack);
            if b == 0.0 {
                return Some(TrailSpot::Corner(after(k)));
            }
            if c == 0.0 {
                return Some(TrailSpot::Corner(before(k)));
            }
            if if rising { b < 0.0 && c > 0.0 } else { b > 0.0 && c < 0.0 } {
                return Some(TrailSpot::Side(after(k)));
            }
        }
        None
    }
    fn leave_side(&self, h: usize, at: V3, normal: V3) -> TrailSpot {
        let slack = 1e-9 * (1.0 + at.len());
        let tip = plane_height(self.corner(before(h)), at, normal, slack);
        if tip == 0.0 {
            TrailSpot::Corner(before(h))
        } else if (tip > 0.0) == (self.corner(h).minus(at).dot(normal) > 0.0) {
            TrailSpot::Side(after(h))
        } else {
            TrailSpot::Side(before(h))
        }
    }
    /// The way over a face where a plane cuts it, up to a length or an edge
    fn trail(&self, at: V3, first: Option<TrailSpot>, normal: V3, length: f64, barred: &[bool]) -> Vec<V3> {
        let slack = 1e-9 * (1.0 + at.len());
        let height = |p: V3| plane_height(p, at, normal, slack);
        let mut out = vec![at];
        let mut spot = first;
        let mut way = 0.0;
        for _ in 0..self.corners.len() {
            let Some(now) = spot else { break };
            let last = out[out.len() - 1];
            let here = match now {
                TrailSpot::Corner(h) => self.corner(h),
                TrailSpot::Side(h) => {
                    let p = self.corner(h);
                    let q = self.corner(after(h));
                    let (a, b) = (height(p), height(q));
                    p.plus(q.minus(p).times(a / (a - b)))
                }
            };
            let step = here.minus(last);
            if step.len() > slack {
                out.push(here);
                way += step.len();
            }
            if way >= length {
                break;
            }
            spot = None;
            match now {
                TrailSpot::Side(h) => {
                    if barred[h] || !self.is_smooth(h) {
                        break;
                    }
                    let g = self.pair[h];
                    let tip = before(g);
                    let d = height(self.corner(tip));
                    spot = Some(if d == 0.0 {
                        TrailSpot::Corner(tip)
                    } else if (d > 0.0) != (height(self.corner(g)) > 0.0) {
                        TrailSpot::Side(tip)
                    } else {
                        TrailSpot::Side(after(g))
                    });
                }
                TrailSpot::Corner(h) => {
                    let heading = step.unit();
                    let mut edge = false;
                    let mut best = 0.0;
                    for k in self.fan(h) {
                        edge |= barred[k] || !self.is_smooth(k);
                        let (p, q) = (self.corner(after(k)), self.corner(before(k)));
                        let (b, c) = (height(p), height(q));
                        if b == 0.0 {
                            let ahead = self.along(k).dot(heading);
                            if ahead > best + 1e-12 {
                                best = ahead;
                                spot = Some(TrailSpot::Corner(after(k)));
                            }
                        } else if b > 0.0 && c < 0.0 || b < 0.0 && c > 0.0 {
                            let ahead = p.plus(q.minus(p).times(b / (b - c))).minus(here).unit().dot(heading);
                            if ahead > best + 1e-12 {
                                best = ahead;
                                spot = Some(TrailSpot::Side(after(k)));
                            }
                        }
                    }
                    if edge && best < 1.0 - 1e-9 {
                        spot = None;
                    }
                }
            }
        }
        out
    }
    fn turns_sharply(&self, into: usize, out: usize) -> bool {
        !self.is_one_curve(into, out)
            && self.along(into).dot(self.along(out)) < SAME_FACE
            && self.heading(out).dot(self.heading(self.pair[into])) > -SAME_FACE
    }
    /// The nearest place on some triangles
    fn nearest_of(&self, triangles: &[usize], p: V3) -> V3 {
        let mut best = ORIGIN;
        let mut gap = f64::INFINITY;
        for &t in triangles {
            let [a, b, c] = self.triangle(t);
            if point_gap2(p, a, b, c) >= gap {
                continue;
            }
            gap = point_gap2(p, a, b, c);
            let n = self.normal(t).unit();
            let mut foot = p.minus(n.times(p.minus(a).dot(n)));
            for q in [nearest_on(p, a, b), nearest_on(p, b, c), nearest_on(p, c, a)] {
                if p.minus(q).dot(p.minus(q)) <= gap * (1.0 + 1e-12) {
                    foot = q;
                }
            }
            best = foot;
        }
        best
    }
    /// The ball of a radius near a place that touches the faces on both sides of an edge
    fn ball_near(&self, tree: &BoxTree, start: V3, left: V3, right: V3, r: f64) -> Option<RolledBall> {
        let (mut stack, mut found) = (vec![], vec![]);
        tree.collect(&Bounds { low: start, high: start }.grown(1.5 * r), &mut stack, &mut found);
        let (mut own, mut other) = (vec![], vec![]);
        let (to_left, to_right) = (left.minus(start).unit(), right.minus(start).unit());
        for t in found {
            let way = self.nearest_of(&[t], start).minus(start).unit();
            if way.dot(to_left) > way.dot(to_right) { own.push(t) } else { other.push(t) }
        }
        if own.is_empty() || other.is_empty() {
            return None;
        }
        let mut c = start;
        for _ in 0..8 {
            let (p, q) = (self.nearest_of(&own, c), self.nearest_of(&other, c));
            let (a, b) = (c.minus(p), c.minus(q));
            let (short, far) = (r - a.len(), r - b.len());
            if short.abs().max(far.abs()) < SPECK {
                return Some(RolledBall { center: c, left: p, right: q });
            }
            let (x, y) = (a.unit(), b.unit());
            let along = x.dot(y);
            let square = 1.0 - along * along;
            if square < 1e-6 {
                return None;
            }
            c = c.plus(x.times((short - along * far) / square)).plus(y.times((far - along * short) / square));
            if c.minus(start).len() > 0.5 * r {
                return None;
            }
        }
        None
    }
    fn ball_beside(&self, tree: &BoxTree, cut: &EdgeCut) -> Option<V3> {
        let at = |offset: V3| cut.place(offset);
        self.ball_near(tree, at(cut.center), at(cut.left), at(cut.right), cut.radius).map(|b| b.center)
    }
    fn center_beside(&self, tree: &BoxTree, cut: &EdgeCut) -> V3 {
        let ball = if cut.radius > 0.0 { self.ball_beside(tree, cut) } else { None };
        ball.unwrap_or_else(|| cut.place(cut.center))
    }
    /// The same solid where some triangles belong to new round faces. Zero stands for no round
    fn with_rounds(self, of: &[usize], rounds: &[Surface]) -> Solid {
        if of.len() != self.triangle_count() || rounds.is_empty() {
            return self;
        }
        let first = self.faces.surfaces.len();
        let mut surfaces = self.faces.surfaces.clone();
        surfaces.extend(rounds);
        let numbers = of
            .iter()
            .zip(&self.faces.of)
            .map(|(&n, &old)| if n > 0 { FaceNumber { index: first + n - 1 } } else { old })
            .collect();
        let faces = Faces { surfaces, ..self.faces.clone() }.with_triangles(numbers);
        Solid { faces, at_rest: false, ..self }
    }
}

struct RolledBall {
    center: V3,
    left: V3,
    right: V3,
}

fn nearest_on(p: V3, a: V3, b: V3) -> V3 {
    let d = b.minus(a);
    let size = d.dot(d);
    let t = if size > 0.0 { (p.minus(a).dot(d) / size).clamp(0.0, 1.0) } else { 0.0 };
    a.plus(d.times(t))
}

/// The square of the distance from a point to a triangle
fn point_gap2(p: V3, a: V3, b: V3, c: V3) -> f64 {
    let n = b.minus(a).cross(c.minus(a));
    let nn = n.dot(n);
    if nn > 0.0 {
        let inside = n.dot(b.minus(a).cross(p.minus(a))) >= 0.0
            && n.dot(c.minus(b).cross(p.minus(b))) >= 0.0
            && n.dot(a.minus(c).cross(p.minus(c))) >= 0.0;
        if inside {
            let d = p.minus(a).dot(n);
            return d * d / nn;
        }
    }
    edge_gap2(p, p, a, b).min(edge_gap2(p, p, b, c)).min(edge_gap2(p, p, c, a))
}

struct Touch {
    a: V2,
    b: V2,
    center: V2,
}

#[derive(Clone, Copy)]
struct Stride {
    from: V2,
    along: V2,
    length: f64,
    first: bool,
    last: bool,
}

fn strides(points: &[V2]) -> Vec<Stride> {
    let mut out: Vec<Stride> = vec![];
    for i in 1..points.len() {
        let last = i + 1 == points.len();
        let step = points[i].minus(points[i - 1]);
        let along = step.times(1.0 / step.len());
        match out.last_mut() {
            Some(own) if own.along.minus(along).len() < 1e-9 => {
                own.length += step.len();
                own.last = last;
            }
            _ => out.push(Stride { from: points[i - 1], along, length: step.len(), first: i == 1, last }),
        }
    }
    out
}

fn rolling_ball(a: &[V2], b: &[V2], radius: f64) -> Option<Touch> {
    let row = strides(a);
    let other = strides(b);
    let side = if row.first()?.along.cross(other.first()?.along) > 0.0 { 1.0 } else { -1.0 };
    let mut best = None;
    let mut least = f64::INFINITY;
    for p in &row {
        for q in &other {
            let from = p.from.plus(p.along.left().times(radius * side));
            let to = q.from.plus(q.along.left().times(-radius * side));
            let turn = p.along.cross(q.along);
            if turn * side < 1e-9 {
                continue;
            }
            let gap = to.minus(from);
            let u = gap.cross(q.along) / turn;
            let v = gap.cross(p.along) / turn;
            let past_p = (0.0 - u).max(u - p.length).max(0.0);
            let past_q = (0.0 - v).max(v - q.length).max(0.0);
            let room = 1e-7 * (1.0 + radius);
            if (u < -room && p.first)
                || (u > p.length + room && p.last)
                || (v < -room && q.first)
                || (v > q.length + room && q.last)
            {
                continue;
            }
            if past_p + past_q < least - 1e-12 {
                least = past_p + past_q;
                best = Some(Touch {
                    a: p.from.plus(p.along.times(u.clamp(0.0, p.length))),
                    b: q.from.plus(q.along.times(v.clamp(0.0, q.length))),
                    center: from.plus(p.along.times(u)),
                });
            }
        }
    }
    if least <= 0.2 * radius { best } else { None }
}

/// Sides of the solid that make one ring. The side after the last one is the first
struct EdgeChain {
    sides: Vec<usize>,
    turns: f64,
    share: Vec<f64>,
}

impl EdgeChain {
    fn beside(&self, at: usize) -> (usize, usize) {
        let n = self.sides.len();
        (self.sides[(at + n - 1) % n], self.sides[at % n])
    }
}

/// A section through the round and the tool that makes it. All offsets are from `at`
#[derive(Clone, Copy)]
struct EdgeCut {
    at: V3,
    along: V3,
    plane: V3,
    left: V3,
    right: V3,
    center: V3,
    radius: f64,
    left_out: V3,
    right_out: V3,
    ridge: V3,
    loose: bool,
    beside: V3,
}

fn swing(from: V3, to: V3, i: usize, n: usize, radius: f64) -> V3 {
    if i == 0 {
        from
    } else if i == n {
        to
    } else {
        arc_share(from, to, i as f64 / n as f64, radius)
    }
}

fn arc_share(from: V3, to: V3, t: f64, radius: f64) -> V3 {
    let angle = atan2(from.cross(to).len(), from.dot(to));
    if radius == 0.0 || angle < 1e-9 {
        return from.plus(to.minus(from).times(t));
    }
    let s = sin(angle);
    from.times(sin((1.0 - t) * angle) / s).plus(to.times(sin(t * angle) / s))
}

fn tool_margin(size: f64) -> f64 {
    (0.02 * size + 1e-3).min(0.1)
}

fn flat_offset(v: V3, x: V3, y: V3) -> V2 {
    v2(v.dot(x), v.dot(y))
}

fn away_from(face: V3, along: V3, inner: V3) -> V3 {
    let n = along.cross(face).unit();
    if n.dot(inner) > 0.0 { n.times(-1.0) } else { n }
}

fn bulge_over(points: &[V2], contact: V2, x: V3, y: V3, up: V3) -> f64 {
    let mut most: f64 = 0.0;
    let n = flat_offset(up, x, y);
    for p in points {
        if p.len() >= contact.len() {
            break;
        }
        most = most.max(p.dot(n) - contact.dot(n) * p.len() / contact.len());
    }
    most
}

impl EdgeCut {
    fn is_square(&self) -> bool {
        self.along.dot(self.plane) > 1.0 - 1e-12
    }
    fn place(&self, offset: V3) -> V3 {
        if self.loose {
            return self.at.plus(offset);
        }
        self.at.plus(offset).minus(self.along.times(offset.dot(self.plane) / self.along.dot(self.plane)))
    }
    fn outer_corner(&self) -> V3 {
        self.place(self.ridge).plus(self.beside)
    }
    fn ring(&self, facets: usize) -> Vec<V3> {
        let (a, b) = (self.left.minus(self.center), self.right.minus(self.center));
        let mut out: Vec<V3> =
            (0..=facets).map(|i| self.place(self.center.plus(swing(a, b, i, facets, self.radius)))).collect();
        out.push(self.place(self.right_out));
        out.push(self.outer_corner());
        out.push(self.place(self.left_out));
        out
    }
    fn is_before(&self, next: &EdgeCut, weld: f64) -> bool {
        for (p, q) in [
            (self.left, next.left),
            (self.right, next.right),
            (self.left_out, next.left_out),
            (self.right_out, next.right_out),
            (self.ridge, next.ridge),
        ] {
            let (from, to) = (self.place(p), next.place(q));
            if (self.beside.len() > 0.0 || next.beside.len() > 0.0) && p == self.ridge && q == next.ridge {
                continue;
            }
            if from.minus(to).len() < weld {
                continue;
            }
            if to.minus(self.at).dot(self.plane) <= 0.0 || from.minus(next.at).dot(next.plane) >= 0.0 {
                return false;
            }
        }
        true
    }
    fn raised(&self, by: f64) -> EdgeCut {
        let (a, b) = (self.left_out.minus(self.left), self.right_out.minus(self.right));
        let part = by / a.len();
        EdgeCut {
            left_out: self.left_out.plus(a.times(part)),
            right_out: self.right_out.plus(b.times(part)),
            ridge: self.ridge.times(1.0 + part),
            ..*self
        }
    }
    fn slimmed(&self, share: f64) -> EdgeCut {
        EdgeCut { ridge: self.ridge.times(share), ..*self }
    }
    fn rise_over(&self, from: &EdgeCut, to: &EdgeCut) -> f64 {
        let edge = midway(from.at, to.at);
        let left = midway(from.place(from.left), to.place(to.left)).minus(edge);
        let right = midway(from.place(from.right), to.place(to.right)).minus(edge);
        let (up, over) = (self.left_out.minus(self.left).unit(), self.right_out.minus(self.right).unit());
        let a = self.at.plus(self.left).minus(edge.plus(left)).dot(up);
        let b = self.at.plus(self.right).minus(edge.plus(right)).dot(over);
        a.max(b).max(0.0)
    }
    fn angle(&self) -> f64 {
        let a = self.left.minus(self.center);
        let b = self.right.minus(self.center);
        if self.radius == 0.0 { 0.0 } else { atan2(a.cross(b).len(), a.dot(b)) }
    }
}

impl Tolerance {
    fn sections(self, a: &EdgeCut, b: &EdgeCut) -> usize {
        let turn = atan2(a.plane.cross(b.plane).len(), a.plane.dot(b.plane));
        let mut step = a.at.minus(b.at).len();
        for (p, q) in [(a.left, b.left), (a.right, b.right), (a.center, b.center)] {
            step = step.max(a.place(p).minus(b.place(q)).len());
        }
        ((step * turn / 8.0 / self.chord).sqrt() - 0.05).ceil().max(1.0) as usize
    }
}

fn widest_of(row: &[EdgeCut]) -> f64 {
    row.iter().fold(0.0, |widest: f64, cut| widest.max(cut.radius))
}

/// Triangles of the tool, with the number of the round that each belongs to
#[derive(Default)]
struct EdgeTool {
    soup: Soup,
    rounds: Vec<Surface>,
    of: Vec<usize>,
}

impl EdgeTool {
    fn mark(&mut self, round: usize) {
        let count = self.soup.corners.len() / 3;
        self.of.resize(count.max(self.of.len()), round);
    }
    fn name(&mut self, round: Option<Surface>) -> usize {
        let Some(surface) = round else { return 0 };
        self.rounds.push(surface);
        self.rounds.len()
    }
    fn ring_after(&mut self, points: &[V3], last: &[usize], weld: f64) -> Vec<usize> {
        let mut out = vec![];
        for (i, &p) in points.iter().enumerate() {
            if let Some(&known) = last.get(i)
                && self.soup.points[known].minus(p).len() < weld
            {
                out.push(known);
                continue;
            }
            out.push(self.soup.points.len());
            self.soup.points.push(p);
        }
        out
    }
    fn tube(&mut self, a: &[usize], b: &[usize], round: usize) {
        self.mark(0);
        for i in 0..a.len() {
            self.mark(if i > 0 && i + 3 < a.len() { round } else { 0 });
            let j = (i + 1) % a.len();
            if a[i] == b[i] && a[j] == b[j] {
                continue;
            }
            if a[i] == b[i] {
                self.soup.triangle(a[i], a[j], b[j]);
            } else if a[j] == b[j] {
                self.soup.triangle(a[i], a[j], b[i]);
            } else {
                self.soup.quad(a[i], a[j], b[j], b[i]);
            }
        }
        self.mark(0);
    }
    fn solid(self) -> Result<Solid, Fault> {
        match self.soup.into_proven() {
            Ok(made) => Ok(made.with_rounds(&self.of, &self.rounds)),
            Err(Fault::Shape(ShapeError::Tangled)) => Err(Fault::TooLarge),
            Err(e) => Err(e),
        }
    }
}

/// Edges to round on one solid, all outer or all inner
struct EdgeWork<'a> {
    solid: &'a Solid,
    chosen: Vec<bool>,
    radius: f64,
    tolerance: Tolerance,
}

struct EdgeMade {
    tool: Solid,
    touches: Vec<V3>,
}

impl EdgeWork<'_> {
    fn weld(&self) -> f64 {
        0.5 * self.tolerance.chord
    }
    fn degree(&self, h: usize) -> usize {
        self.solid.fan(h).iter().filter(|&&k| self.chosen[k]).count()
    }
    fn chains(&self) -> Result<Vec<EdgeChain>, Fault> {
        let s = self.solid;
        let mut used = vec![false; s.corners.len()];
        let mut out = vec![];
        for closed in [false, true] {
            for h in 0..s.corners.len() {
                if !self.chosen[h] || used[h] || !closed && self.degree(h) == 2 {
                    continue;
                }
                if !closed {
                    return Err(Fault::NotPorted("edges with ends"));
                }
                let mut sides = vec![];
                let mut length = vec![0.0];
                let mut k = h;
                loop {
                    if s.edge_bulge(k) * s.edge_bulge(h) <= 0.0 || s.edge_bulge(k).abs() < FLAT_EDGE {
                        return Err(Fault::BadEdge);
                    }
                    sides.push(k);
                    length.push(length[length.len() - 1] + s.corner(after(k)).minus(s.corner(k)).len());
                    used[k] = true;
                    let back = s.pair[k];
                    used[back] = true;
                    if self.degree(back) != 2 {
                        break;
                    }
                    let mut next = back;
                    for o in s.fan(back) {
                        if o != back && self.chosen[o] {
                            next = o;
                        }
                    }
                    if used[next] {
                        break;
                    }
                    k = next;
                }
                let whole = length[length.len() - 1];
                out.push(EdgeChain {
                    sides,
                    turns: if s.edge_bulge(h) > 0.0 { 1.0 } else { -1.0 },
                    share: length.iter().map(|l| l / whole).collect(),
                });
            }
        }
        Ok(out)
    }

    /// The section at a corner of the ring, in a plane through it
    fn cut_at(&self, c: &EdgeChain, at: usize, n: V3) -> Result<EdgeCut, Fault> {
        let s = self.solid;
        let (into, out) = c.beside(at);
        let left = s.leave_corner(&s.sector(out, into), n, false);
        let right = s.leave_corner(&s.sector(s.pair[into], s.pair[out]), n, true);
        self.solve_cut(into, n, s.corner(out), left, right)
    }
    fn cut_on(&self, h: usize, n: V3, way: f64) -> Result<EdgeCut, Fault> {
        let s = self.solid;
        let at = s.corner(h).times(1.0 - way).plus(s.corner(after(h)).times(way));
        self.solve_cut(h, n, at, Some(s.leave_side(h, at, n)), Some(s.leave_side(s.pair[h], at, n)))
    }
    fn solve_cut(
        &self,
        side: usize,
        along: V3,
        at: V3,
        first_left: Option<TrailSpot>,
        first_right: Option<TrailSpot>,
    ) -> Result<EdgeCut, Fault> {
        let s = self.solid;
        let plane = along;
        let radius = self.radius;
        let na = s.normal(side / 3).unit();
        let nb = s.normal(s.pair[side] / 3).unit();
        let half = atan2(na.cross(nb).len(), na.dot(nb)) / 2.0;
        let reach = 3.0 * radius * tan(half) + 2.0 * radius;
        let stretch = 1.0 / along.dot(plane);
        let a = s.trail(at, first_left, plane, reach * stretch, &self.chosen);
        let b = s.trail(at, first_right, plane, reach * stretch, &self.chosen);
        if a.len() < 2 || b.len() < 2 {
            return Err(Fault::TooLarge);
        }
        let x = squared(a[1].minus(at), along).unit();
        let y = along.cross(x);
        let row: Vec<V2> = a.iter().map(|p| flat_offset(p.minus(at), x, y)).collect();
        let other: Vec<V2> = b.iter().map(|p| flat_offset(p.minus(at), x, y)).collect();
        let touch = rolling_ball(&row, &other, radius).ok_or(Fault::TooLarge)?;
        let left = x.times(touch.a.x).plus(y.times(touch.a.y));
        let right = x.times(touch.b.x).plus(y.times(touch.b.y));
        let center = x.times(touch.center.x).plus(y.times(touch.center.y));
        let z = squared(b[1].minus(at), along).unit();
        let is_narrow = x.dot(z) > 0.0;
        let na = away_from(x, along, if is_narrow { z } else { center });
        let nb = away_from(z, along, if is_narrow { x } else { center });
        let bulge = bulge_over(&row, touch.a, x, y, na).max(bulge_over(&other, touch.b, x, y, nb));
        let margin = tool_margin(left.len().max(right.len())) + 1.5 * bulge;
        Ok(EdgeCut {
            at,
            along,
            plane,
            left,
            right,
            center,
            radius,
            loose: false,
            beside: ORIGIN,
            left_out: left.plus(na.times(margin)),
            right_out: right.plus(nb.times(margin)),
            ridge: na.plus(nb).times(margin / (1.0 + na.dot(nb)).max(0.05)),
        })
    }
    fn cut_of_ball(&self, ball: &RolledBall, way: V3, foot: V3, r: f64) -> EdgeCut {
        let na = squared(ball.left.minus(ball.center), way).unit();
        let nb = squared(ball.right.minus(ball.center), way).unit();
        let (left, right) = (na.times(r), nb.times(r));
        let margin = tool_margin(left.minus(right).len());
        EdgeCut {
            at: ball.center,
            along: way,
            plane: way,
            left,
            right,
            center: ORIGIN,
            radius: r,
            loose: true,
            beside: foot.minus(ball.center),
            left_out: left.plus(na.times(margin)),
            right_out: right.plus(nb.times(margin)),
            ridge: na.plus(nb).times(margin / (1.0 + na.dot(nb)).max(0.05)),
        }
    }

    fn tool(&self, chains: &[EdgeChain]) -> Result<EdgeMade, Fault> {
        let mut rows = vec![];
        for c in chains {
            let mut r = EdgeRow::of(self, c)?;
            r.spread(self);
            rows.push(r.widened(self)?);
        }
        let mut facets = 1;
        for c in rows.iter().flatten() {
            facets = facets.max(if c.radius > 0.0 { self.tolerance.facets(c.radius, c.angle()) } else { 1 });
        }
        if facets > MOST_POINTS {
            return Err(ShapeError::TooFine.into());
        }
        if !self.is_rolled(chains, &rows) {
            return Err(Fault::TooLarge);
        }
        self.single_tool(chains, &rows, facets)
    }
    fn single_tool(&self, chains: &[EdgeChain], rows: &[Vec<EdgeCut>], facets: usize) -> Result<EdgeMade, Fault> {
        let mut t = EdgeTool::default();
        let mut touches = vec![];
        for (chain, cuts) in chains.iter().zip(rows) {
            let round = t.name(self.round_along(chain, cuts));
            let mut first: Option<Vec<usize>> = None;
            let mut last: Vec<usize> = vec![];
            for cut in cuts {
                let points = cut.ring(facets);
                touches.push(points[0]);
                touches.push(points[facets]);
                let r = t.ring_after(&points, &last, self.weld());
                if !last.is_empty() {
                    t.tube(&last, &r, round);
                }
                if first.is_none() {
                    first = Some(r.clone());
                }
                last = r;
            }
            t.tube(&last, &first.ok_or(Fault::TooLarge)?, round);
        }
        t.mark(0);
        Ok(EdgeMade { tool: t.solid()?, touches })
    }

    fn is_rolled(&self, chains: &[EdgeChain], rows: &[Vec<EdgeCut>]) -> bool {
        if !rows.iter().any(|row| row.len() > 2) {
            return true;
        }
        let tree = self.solid.tree(0.0);
        chains.iter().zip(rows).all(|(c, row)| row.len() <= 2 || self.rolls_along(&tree, c, row, 0.003))
    }
    /// Whether the round stays off the balls that roll along the edge, up to a share of the radius
    fn rolls_along(&self, tree: &BoxTree, c: &EdgeChain, row: &[EdgeCut], share: f64) -> bool {
        let mut corners = vec![];
        for i in 0..c.sides.len() {
            let (into, out) = c.beside(i);
            if self.solid.turns_sharply(into, out) {
                corners.push(self.solid.corner(out));
            }
        }
        let mut first = 0;
        let sag = self.sag_beside(c);
        for k in 0..row.len() {
            let is_corner = corners.iter().any(|p| p.minus(row[k].at).len() < SPECK);
            if !is_corner && k + 1 < row.len() {
                continue;
            }
            let part = &row[first..if is_corner { k } else { k + 1 }];
            if self.rolled_depth(tree, part) > self.facet_slack(part, sag) + share * widest_of(part) {
                return false;
            }
            first = k + 1;
        }
        true
    }
    fn facet_slack(&self, row: &[EdgeCut], sag: f64) -> f64 {
        self.tolerance.chord.max(Tolerance::standard().chord).max(sag.min(0.05 * widest_of(row)))
    }
    fn rolled_depth(&self, tree: &BoxTree, row: &[EdgeCut]) -> f64 {
        let balls: Vec<(V3, f64)> =
            row.iter().filter_map(|cut| self.solid.ball_beside(tree, cut).map(|c| (c, cut.radius))).collect();
        let around = BoxTree::new(balls.iter().map(|&(c, r)| Bounds { low: c, high: c }.grown(r)).collect());
        let (mut stack, mut found) = (vec![], vec![]);
        let mut most: f64 = 0.0;
        for cut in row {
            let facets = self.tolerance.facets(cut.radius, cut.angle());
            let ring = cut.ring(facets);
            let steep = if cut.radius > 0.0 { cut.center.len() / cut.radius } else { 1.0 };
            for &p in &ring[0..=facets] {
                found.clear();
                around.collect(&Bounds { low: p, high: p }, &mut stack, &mut found);
                for &k in &found {
                    let nearer = (cut.radius - balls[k].1).max(0.0) * (steep - 1.0);
                    most = most.max(balls[k].1 - balls[k].0.minus(p).len() - nearer);
                }
            }
        }
        most
    }
    fn sag_beside(&self, c: &EdgeChain) -> f64 {
        let s = self.solid;
        let mut most: f64 = 0.0;
        for &side in &c.sides {
            for t in [side / 3, s.pair[side] / 3] {
                for h in 3 * t..3 * t + 3 {
                    if !s.is_smooth(h) || s.faces.of[h / 3] != s.faces.of[s.pair[h] / 3] {
                        continue;
                    }
                    let (n, m) = (s.normal(t).unit(), s.normal(s.pair[h] / 3).unit());
                    let along = s.corner(after(h)).minus(s.corner(h)).unit();
                    let width = squared(s.corner(after(after(h))).minus(s.corner(h)), along).len();
                    most = most.max(width / 2.0 * tan(atan2(n.cross(m).len(), n.dot(m)) / 4.0));
                }
            }
        }
        most
    }

    fn round_along(&self, c: &EdgeChain, cuts: &[EdgeCut]) -> Option<Surface> {
        if cuts.iter().any(|k| !(k.radius > 0.0)) {
            return None;
        }
        Some(self.simple_round(c, cuts).unwrap_or(Surface::Free))
    }
    fn simple_round(&self, c: &EdgeChain, cuts: &[EdgeCut]) -> Option<Surface> {
        let s = self.solid;
        let first = cuts.first()?;
        let r = first.radius;
        if cuts.iter().any(|k| k.radius != r) {
            return None;
        }
        let one = s.surface_at(c.sides[0]);
        let other = s.surface_at(s.pair[c.sides[0]]);
        for &h in &c.sides {
            if !s.surface_at(h).is_flush_with(one) || !s.surface_at(s.pair[h]).is_flush_with(other) {
                return None;
            }
        }
        let by = -c.turns * r;
        let made = match (one, other) {
            (Surface::Flat { .. }, Surface::Flat { .. }) => Surface::Cylinder {
                axis: Axis { through: first.place(first.center), direction: s.along(c.sides[0]) },
                radius: r,
                hollow: true,
            },
            (Surface::Flat { through, outward }, Surface::Cylinder { axis, radius, hollow })
            | (Surface::Cylinder { axis, radius, hollow }, Surface::Flat { through, outward }) => {
                let ring = if hollow { radius - by } else { radius + by };
                ring_round(through.plus(outward.times(by)), outward, axis, ring, r)?
            }
            _ => return None,
        };
        let slack = 2.0 * self.tolerance.chord + LEVEL;
        for k in cuts {
            if (made.height_over(k.place(k.center))? - r).abs() > slack {
                return None;
            }
        }
        Some(made)
    }

    fn apply(&self) -> Result<Solid, Fault> {
        let chains = self.chains()?;
        let turns = chains[0].turns;
        if chains.iter().any(|c| c.turns != turns) {
            return Err(Fault::BadEdge);
        }
        for c in &chains {
            for i in 0..c.sides.len() {
                let (into, out) = c.beside(i);
                if self.solid.turns_sharply(into, out) {
                    return Err(Fault::NotPorted("edges with a sharp corner"));
                }
            }
        }
        let EdgeMade { tool: made, touches } = self.tool(&chains)?;
        let solid_tree = self.solid.tree(0.0);
        let change = if turns > 0.0 { intersect(self.solid, &made) } else { cut(&made, self.solid) };
        if !matches!(change, Err(ShapeError::Nothing)) {
            let (shell, count) = self.solid.shells();
            for piece in change?.bodies() {
                let own = self.home_of(&piece, &chains, &shell).ok_or(Fault::TooLarge)?;
                if count > 1 && self.meets_other(&piece, own, &shell, &solid_tree) {
                    return Err(Fault::TooLarge);
                }
            }
        }
        let result = if turns > 0.0 { cut(self.solid, &made)? } else { union(self.solid, &made)? };
        if result.shells().1 > 1 {
            return Err(Fault::NotPorted("slivers that a round cuts off"));
        }
        let tree = result.tree(0.0);
        let slack = 2.0 * self.tolerance.chord + 1e-3;
        for p in touches {
            if !touches_at(&tree, &result, p, slack) && touches_at(&solid_tree, self.solid, p, slack) {
                return Err(Fault::TooLarge);
            }
        }
        Ok(result.proven_near(self.solid, made.bounds())?)
    }
    fn home_of(&self, piece: &Solid, chains: &[EdgeChain], shell: &[usize]) -> Option<usize> {
        let near_by = piece.bounds().grown(LEVEL);
        for c in chains {
            for &h in &c.sides {
                let (a, b) = (self.solid.corner(h), self.solid.corner(after(h)));
                if near_by.gap2(&Bounds { low: a.low(b), high: a.high(b) }) > 0.0 {
                    continue;
                }
                if piece.points.iter().any(|&p| edge_gap2(p, p, a, b) < SPECK * SPECK) {
                    return Some(shell[h / 3]);
                }
            }
        }
        None
    }
    fn meets_other(&self, piece: &Solid, own: usize, shell: &[usize], tree: &BoxTree) -> bool {
        let (mut stack, mut found) = (vec![], vec![]);
        for &p in &piece.points {
            found.clear();
            tree.collect(&Bounds { low: p, high: p }.grown(SPECK), &mut stack, &mut found);
            for &t in &found {
                let [a, b, c] = self.solid.triangle(t);
                if shell[t] != own && point_gap2(p, a, b, c) <= SPECK * SPECK {
                    return true;
                }
            }
        }
        false
    }
}

fn touches_at(tree: &BoxTree, s: &Solid, p: V3, slack: f64) -> bool {
    let (mut stack, mut found) = (vec![], vec![]);
    tree.collect(&Bounds { low: p, high: p }.grown(slack), &mut stack, &mut found);
    found.iter().any(|&t| {
        let [a, b, c] = s.triangle(t);
        point_gap2(p, a, b, c) <= slack * slack
    })
}

fn ring_round(through: V3, outward: V3, axis: Axis, ring: f64, r: f64) -> Option<Surface> {
    let along = axis.direction;
    if along.cross(outward).len() > 1e-9 {
        return None;
    }
    let middle = axis.through.plus(along.times(through.minus(axis.through).dot(along)));
    if ring <= LEVEL {
        return Some(Surface::Sphere { center: middle, radius: r, hollow: true });
    }
    Some(Surface::Torus {
        axis: Axis { through: middle, direction: along },
        ring_radius: ring,
        tube_radius: r,
        hollow: true,
    })
}

/// The sections along one ring, before they are spread out
struct EdgeRow<'a> {
    chain: &'a EdgeChain,
    points: Vec<V3>,
    places: Vec<usize>,
    cuts: Vec<Result<EdgeCut, Fault>>,
}

fn step_on(k: usize, n: usize, ahead: bool) -> usize {
    if ahead { (k + 1) % n } else { (k + n - 1) % n }
}

fn circle_way(a: V3, b: V3) -> Option<V3> {
    if a.len() < 1e-9 && b.len() < 1e-9 {
        return None;
    }
    if a.len() < 1e-9 {
        return Some(b.unit());
    }
    if b.len() < 1e-9 {
        return Some(a.unit());
    }
    let way = a.unit().times(b.len()).plus(b.unit().times(a.len()));
    if way.len() < 1e-9 { None } else { Some(way.unit()) }
}

/// The direction of the edge at each place, from steps of the same length to both sides
fn edge_ways(edge: &[V3], reach: f64) -> Vec<V3> {
    let n = edge.len();
    (0..n)
        .map(|i| {
            let mut far = reach;
            for ahead in [false, true] {
                let mut longest: f64 = 0.0;
                let mut k = i;
                for _ in 0..CLOSE_BY {
                    let next = step_on(k, n, ahead);
                    longest = longest.max(edge[next].minus(edge[k]).len());
                    k = next;
                }
                if longest > 0.0 {
                    far = far.min(longest);
                }
            }
            let mut steps = [ORIGIN, ORIGIN];
            for side in 0..2 {
                let mut k = i;
                for _ in 1..n {
                    k = step_on(k, n, side == 1);
                    let step = if side == 0 { edge[i].minus(edge[k]) } else { edge[k].minus(edge[i]) };
                    steps[side] = step.times((far / step.len().max(SPECK)).min(1.0));
                    if step.len() >= far - SPECK {
                        break;
                    }
                }
            }
            circle_way(steps[0], steps[1]).unwrap_or(ORIGIN)
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq)]
enum StepEnd {
    AtPoint,
    AtReach,
}

fn step_within(a: V3, b: V3, reach: f64) -> V3 {
    if b.len() <= reach {
        return b;
    }
    let d = b.minus(a);
    let (long, along) = (d.dot(d), a.dot(d));
    let inside = reach * reach - a.dot(a);
    if long < SPECK * SPECK || inside <= 0.0 {
        return a;
    }
    a.plus(d.times(((along * along + long * inside).sqrt() - along) / long))
}

fn steps_beside(path: &[Option<V3>], ways: &[V3], reach: f64, i: usize, end: StepEnd) -> [V3; 2] {
    let n = path.len();
    let mut steps = [ORIGIN, ORIGIN];
    let Some(own) = path[i] else { return steps };
    for (side, step) in steps.iter_mut().enumerate() {
        let mut k = i;
        for _ in 1..n {
            k = step_on(k, n, side == 1);
            if let Some(p) = path[k] {
                let there = if side == 0 { own.minus(p) } else { p.minus(own) };
                *step = if end == StepEnd::AtReach { step_within(*step, there, reach) } else { there };
            }
            if step.len() >= reach - SPECK || ways[k].dot(ways[i]) < SAME_FACE {
                break;
            }
        }
    }
    steps
}

/// The direction that a rolling ball takes, where it moves as far as the edge does
fn ball_ways(path: &[Option<V3>], edge: &[V3], ways: &[V3], reach: f64) -> Vec<V3> {
    let points: Vec<Option<V3>> = edge.iter().map(|&p| Some(p)).collect();
    (0..path.len())
        .map(|i| {
            let own = steps_beside(path, ways, reach, i, StepEnd::AtPoint);
            let beside = steps_beside(&points, ways, reach, i, StepEnd::AtPoint);
            let mut share: f64 = 1.0;
            for (a, b) in own.iter().zip(&beside) {
                if b.len() > 1e-9 {
                    share = share.min(a.len() / b.len());
                }
            }
            let part = (4.0 * share - 1.0).clamp(0.0, 1.0);
            let [a, b] = steps_beside(path, ways, reach, i, StepEnd::AtReach);
            match circle_way(a, b) {
                Some(way) => ways[i].times(1.0 - part).plus(way.times(part)).unit(),
                None => ways[i],
            }
        })
        .collect()
}

fn with_ridges_in_order(mut out: Vec<EdgeCut>) -> Vec<EdgeCut> {
    let n = out.len();
    for _ in 0..8 {
        let mut back = vec![false; n];
        for k in 0..n {
            let (a, b) = (&out[k], &out[(k + 1) % n]);
            let step = b.outer_corner().minus(a.outer_corner());
            let along = b.at.plus(b.beside).minus(a.at.plus(a.beside));
            let hangs = a.beside.len() > 0.0 || b.beside.len() > 0.0;
            if step.dot(along) >= 0.0 && (hangs || step.dot(a.plane).min(step.dot(b.plane)) >= 0.0) {
                continue;
            }
            back[k] = true;
            back[(k + 1) % n] = true;
        }
        if !back.contains(&true) {
            break;
        }
        for k in 0..n {
            if back[k] {
                out[k] = out[k].slimmed(0.6);
            }
        }
    }
    out
}

impl<'a> EdgeRow<'a> {
    fn of(w: &EdgeWork, chain: &'a EdgeChain) -> Result<EdgeRow<'a>, Fault> {
        let points: Vec<V3> = chain.sides.iter().map(|&h| w.solid.corner(h)).collect();
        let places: Vec<usize> = (0..points.len()).collect();
        let mut path: Vec<Option<V3>> = vec![None; places.len()];
        let mut cuts = vec![];
        let reach = STEADY * w.tolerance.chord;
        let square = edge_ways(&points, reach);
        let mut ways = square.clone();
        let reach = reach.max(0.5 * w.radius);
        for turn in 0..3 {
            if turn > 0 {
                ways = ball_ways(&path, &points, &square, reach);
            }
            for k in 0..places.len() {
                let cut = if ways[k].len() == 0.0 { Err(Fault::BadEdge) } else { w.cut_at(chain, places[k], ways[k]) };
                path[k] = cut.ok().map(|e| e.place(e.center));
                if turn == 0 {
                    cuts.push(cut);
                } else {
                    cuts[k] = cut;
                }
            }
        }
        Ok(EdgeRow { chain, points, places, cuts })
    }
    fn on(&self, k: usize, by: usize) -> usize {
        (k + by) % self.places.len()
    }
    fn at(&self, k: usize) -> V3 {
        self.points[self.places[k]]
    }
    /// How far the edge leaves the line between two places
    fn off(&self, a: usize, b: usize) -> f64 {
        let n = self.points.len();
        let mut most: f64 = 0.0;
        let mut i = (self.places[a] + 1) % n;
        while i != self.places[b] {
            most = most.max(edge_gap2(self.points[i], self.points[i], self.at(a), self.at(b)));
            i = (i + 1) % n;
        }
        most.sqrt()
    }
    /// Leaves out places until every section lies before the next one
    fn spread(&mut self, w: &EdgeWork) {
        let slack = w.weld();
        let mut k = 0;
        while k < self.places.len() {
            let many = self.places.len();
            let next = self.on(k, 1);
            if let (Ok(a), Ok(b)) = (&self.cuts[k], &self.cuts[next])
                && a.is_before(b, slack)
            {
                k += 1;
                continue;
            }
            let mut best: Option<(usize, f64)> = None;
            for i in [k, next] {
                if many <= 3 {
                    continue;
                }
                let from = self.on(i, many - 1);
                let to = self.on(i, 1);
                if self.at(to).minus(self.at(from)).len() < SPECK || self.off(from, to) > slack {
                    continue;
                }
                let need = if self.cuts[i].is_err() {
                    -1.0
                } else {
                    edge_gap2(self.at(i), self.at(i), self.at(from), self.at(to))
                };
                if best.is_some_and(|other| other.1 <= need) {
                    continue;
                }
                best = Some((i, need));
            }
            let Some((gone, _)) = best else {
                k += 1;
                continue;
            };
            self.places.remove(gone);
            let _ = self.cuts.remove(gone);
            k = gone.saturating_sub(1);
        }
    }
    /// Adds sections where the round bends, and lifts the tool off the faces where it needs it
    fn widened(&self, w: &EdgeWork) -> Result<Vec<EdgeCut>, Fault> {
        let many = self.places.len();
        let mut cuts = self.cuts.iter().copied().collect::<Result<Vec<EdgeCut>, Fault>>()?;
        let mut extra = vec![0.0f64; many];
        let mut between: Vec<Vec<EdgeCut>> = vec![];
        let mut rises = vec![];
        for k in 0..many {
            let next = self.on(k, 1);
            let line = cuts[next].at.minus(cuts[k].at).unit();
            let leans = cuts[k].is_square() && cuts[next].is_square();
            let way = if leans { cuts[k].plane.plus(cuts[next].plane).unit() } else { line };
            let steps = if leans { w.tolerance.sections(&cuts[k], &cuts[next]) } else { 1 };
            let mut row: Vec<(f64, EdgeCut)> = vec![];
            for i in 1..steps {
                let t = i as f64 / steps as f64;
                let lean =
                    if leans { cuts[k].plane.times(1.0 - t).plus(cuts[next].plane.times(t)).unit() } else { line };
                row.push(self.cut_near(w, k, cuts[k].at.times(1.0 - t).plus(cuts[next].at.times(t)), lean)?);
            }
            let is_same = cuts[k].left.minus(cuts[next].left).len() < SPECK
                && cuts[k].right.minus(cuts[next].right).len() < SPECK;
            let middle = if steps % 2 == 0 {
                row[steps / 2 - 1].1
            } else {
                let there = midway(cuts[k].at, cuts[next].at);
                match self.cut_near(w, k, there, way) {
                    Ok(own) => own.1,
                    Err(Fault::TooLarge) if is_same => EdgeCut { at: there, ..cuts[k] },
                    Err(e) => return Err(e),
                }
            };
            let ridges = 2.0 * w.tolerance.chord.min(FACET_RIDGE);
            let rise = (self.off(k, next) + 2.0 * middle.rise_over(&cuts[k], &cuts[next])).max(ridges);
            extra[k] = extra[k].max(rise);
            extra[next] = extra[next].max(rise);
            row.sort_by(|a, b| by_key((a.0, 0), (b.0, 0)));
            between.push(row.into_iter().map(|r| r.1).collect());
            rises.push(rise);
        }
        let out = self.in_order(w, &cuts, &between, &extra, &rises);
        if out.len() > 2 && !w.rolls_along(&w.solid.tree(0.0), self.chain, &out, 0.0) {
            self.follow_the_ball(w, &mut cuts, &mut between);
            return Ok(self.in_order(w, &cuts, &between, &extra, &rises));
        }
        Ok(out)
    }
    fn in_order(
        &self,
        w: &EdgeWork,
        cuts: &[EdgeCut],
        between: &[Vec<EdgeCut>],
        extra: &[f64],
        rises: &[f64],
    ) -> Vec<EdgeCut> {
        let mut out = vec![];
        for k in 0..cuts.len() {
            out.push(cuts[k].raised(extra[k]));
            let mut before_it = cuts[k].slimmed(0.2);
            for cut in &between[k] {
                let slim = cut.slimmed(0.2);
                if !before_it.is_before(&slim, w.weld()) || !slim.is_before(&cuts[self.on(k, 1)].slimmed(0.2), w.weld())
                {
                    continue;
                }
                out.push(cut.raised(rises[k]));
                before_it = slim;
            }
        }
        with_ridges_in_order(out)
    }
    fn cut_near(&self, w: &EdgeWork, k: usize, target: V3, way: V3) -> Result<(f64, EdgeCut), Fault> {
        let n = self.chain.sides.len();
        let next = self.on(k, 1);
        let line = self.at(next).minus(self.at(k)).unit();
        let mut i = self.places[k];
        while (i + 1) % n != self.places[next] % n && self.points[(i + 1) % n].minus(target).dot(line) < 0.0 {
            i = (i + 1) % n;
        }
        let from = self.points[i];
        let to = self.points[(i + 1) % n];
        let span = to.minus(from).dot(line);
        let t = if span.abs() < 1e-9 { 0.5 } else { (target.minus(from).dot(line) / span).clamp(0.0, 1.0) };
        let share = self.chain.share[i] + (self.chain.share[i + 1] - self.chain.share[i]) * t;
        Ok((share, w.cut_on(self.chain.sides[i], way, t)?))
    }
    fn along_edge(&self, k: usize, share: f64) -> V3 {
        let n = self.points.len();
        let mut row = vec![self.at(k)];
        let mut i = self.places[k];
        while i != self.places[self.on(k, 1)] {
            i = (i + 1) % n;
            row.push(self.points[i]);
        }
        let mut whole = 0.0;
        for p in row.windows(2) {
            whole += p[1].minus(p[0]).len();
        }
        let mut left = whole * share;
        for p in row.windows(2) {
            let step = p[1].minus(p[0]).len();
            if left <= step && step > 0.0 {
                return p[0].plus(p[1].minus(p[0]).times(left / step));
            }
            left -= step;
        }
        row[row.len() - 1]
    }
    /// Moves the sections to where a ball that rolls along the edge really touches
    fn follow_the_ball(&self, w: &EdgeWork, cuts: &mut [EdgeCut], between: &mut [Vec<EdgeCut>]) {
        let tree = w.solid.tree(0.0);
        let reach = STEADY * w.tolerance.chord;
        for _ in 0..12 {
            let mut row: Vec<EdgeCut> = vec![];
            let mut start = vec![];
            for (cut, more) in cuts.iter().zip(between.iter()) {
                start.push(row.len());
                row.push(*cut);
                row.extend(more);
            }
            let n = row.len();
            let path: Vec<V3> = row.iter().map(|cut| w.solid.center_beside(&tree, cut)).collect();
            let mut off: f64 = 0.0;
            for (p, cut) in path.iter().zip(&row) {
                off = off.max(p.minus(cut.place(cut.center)).len());
            }
            let points: Vec<Option<V3>> = path.iter().map(|&p| Some(p)).collect();
            let planes: Vec<V3> = row.iter().map(|cut| cut.plane).collect();
            let ways: Vec<V3> = (0..n)
                .map(|i| {
                    let [a, b] = steps_beside(&points, &planes, reach, i, StepEnd::AtPoint);
                    circle_way(a, b).unwrap_or(planes[i])
                })
                .collect();
            for k in 0..cuts.len() {
                let i = start[k];
                if cuts[k].is_square()
                    && let Some(cut) = self.cut_on_path(w, &tree, path[i], ways[i], self.at(k), &cuts[k])
                {
                    cuts[k] = cut;
                }
                if between[k].is_empty() || !row[i].is_square() || !row[(i + 1) % n].is_square() {
                    continue;
                }
                let end = i + between[k].len() + 1;
                let part: Vec<Rolled> =
                    (i..=end).map(|j| Rolled { cut: row[j % n], center: path[j % n], way: ways[j % n] }).collect();
                between[k] = self.spread_on_path(w, &tree, k, &part);
            }
            if off < 0.5 * w.tolerance.chord {
                break;
            }
        }
    }
    fn spread_on_path(&self, w: &EdgeWork, tree: &BoxTree, k: usize, part: &[Rolled]) -> Vec<EdgeCut> {
        let last = part.len() - 1;
        let mut far = vec![0.0];
        let mut wide = 0.0;
        let mut turn = 0.0;
        for i in 1..=last {
            let (before, now) = (&part[i - 1], &part[i]);
            let step = now.center.minus(before.center).len();
            far.push(far[i - 1] + step);
            let (a, b) = (&before.cut, &now.cut);
            wide += step
                .max(a.place(a.left).minus(b.place(b.left)).len())
                .max(a.place(a.right).minus(b.place(b.right)).len());
            turn += atan2(before.way.cross(now.way).len(), before.way.dot(now.way));
        }
        let steps = ((wide * turn / 8.0 / w.tolerance.chord).sqrt() - 0.05).ceil().max(1.0).min(500.0) as usize;
        let mut out = vec![];
        let mut i = 1;
        for step in 1..steps {
            let share = step as f64 / steps as f64;
            let goal = far[last] * share;
            while i < last && far[i] < goal {
                i += 1;
            }
            let (from, to) = (&part[i - 1], &part[i]);
            let t = if far[i] - far[i - 1] < 1e-9 { 0.5 } else { (goal - far[i - 1]) / (far[i] - far[i - 1]) };
            let way = from.way.times(1.0 - t).plus(to.way.times(t)).unit();
            let center = from.center.times(1.0 - t).plus(to.center.times(t));
            let like = if t < 0.5 { &from.cut } else { &to.cut };
            out.extend(self.cut_on_path(w, tree, center, way, self.along_edge(k, share), like));
        }
        out
    }
    fn cut_on_path(
        &self,
        w: &EdgeWork,
        tree: &BoxTree,
        center: V3,
        way: V3,
        foot: V3,
        like: &EdgeCut,
    ) -> Option<EdgeCut> {
        let n = self.points.len();
        let mut best = None;
        let mut nearest = f64::INFINITY;
        for i in 0..n {
            let (a, b) = (self.points[i], self.points[(i + 1) % n]);
            let (before, past) = (a.minus(center).dot(way), b.minus(center).dot(way));
            if before * past > 0.0 || before == past {
                continue;
            }
            let Ok(cut) = w.cut_on(self.chain.sides[i], way, before / (before - past)) else { continue };
            let gap = cut.place(cut.center).minus(center).len();
            if gap >= nearest.min(0.5 * cut.radius) {
                continue;
            }
            nearest = gap;
            best = Some(EdgeCut { beside: foot.minus(cut.at), ..cut });
        }
        if best.is_some() {
            return best;
        }
        let from = like.place(like.center);
        let left = center.plus(like.place(like.left).minus(from));
        let right = center.plus(like.place(like.right).minus(from));
        let ball = w.solid.ball_near(tree, center, left, right, like.radius)?;
        Some(w.cut_of_ball(&ball, way, foot, like.radius))
    }
}

/// A section with the ball that rolls there and its direction
struct Rolled {
    cut: EdgeCut,
    center: V3,
    way: V3,
}
