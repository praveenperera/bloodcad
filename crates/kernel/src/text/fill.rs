//! The area that the contours of letters fill
//!
//! Contours may overlap, touch and cross themselves. The filled area is where they wind around a
//! point at least once, as in every program that shows text. Points lie on a grid of whole
//! numbers, so that every question about sides has an exact answer

use std::cmp::Ordering;
use std::collections::HashMap;
use std::f64::consts::TAU;

use super::TextError;
use crate::budget::check_budget;
use crate::path::Loop;
use crate::profile::Profile;
use crate::region::encloses;
use crate::trig::{atan2, sin_cos};
use crate::vector::{V2, v2};

/// Grid steps per mm. 0.06 micron keeps places apart in an STL file up to 1 m from the origin
pub(super) const GRID: f64 = 16384.0;
/// The farthest from the origin that letters may reach, in mm, so that products fit in 64 bits
const REACH: f64 = 8000.0;
/// Edges in one group of overlapping letters
const MOST_EDGES: usize = 40_000;
/// Half the gap that opens where parts of letters touch in a point, in grid steps. Both make
/// 0.004 mm
const GAP: f64 = 32.0;
/// Areas thinner than this come from rounding, in grid steps. It is 0.001 mm
const THREAD: f64 = 16.0;

/// A place on the grid, or the way from one to another
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Spot {
    pub(super) x: i64,
    pub(super) y: i64,
}

impl Spot {
    /// The nearest spot to a place in mm
    pub(super) fn on_grid(p: V2) -> Result<Self, TextError> {
        let is_near = p.x.abs() <= REACH && p.y.abs() <= REACH;
        if !is_near {
            return Err(TextError::TooLarge);
        }
        Ok(Self::nearest(p * GRID))
    }

    /// The nearest spot to a place in grid steps
    fn nearest(p: V2) -> Self {
        Self {
            x: p.x.round() as i64,
            y: p.y.round() as i64,
        }
    }

    /// The place in mm
    fn place(self) -> V2 {
        v2(self.x as f64 / GRID, self.y as f64 / GRID)
    }

    fn vector(self) -> V2 {
        v2(self.x as f64, self.y as f64)
    }

    fn plus(self, b: Self) -> Self {
        Self {
            x: self.x + b.x,
            y: self.y + b.y,
        }
    }

    fn minus(self, b: Self) -> Self {
        Self {
            x: self.x - b.x,
            y: self.y - b.y,
        }
    }

    fn cross(self, b: Self) -> i64 {
        self.x * b.y - self.y * b.x
    }

    fn dot(self, b: Self) -> i64 {
        self.x * b.x + self.y * b.y
    }

    pub(super) fn low(self, b: Self) -> Self {
        Self {
            x: self.x.min(b.x),
            y: self.y.min(b.y),
        }
    }

    pub(super) fn high(self, b: Self) -> Self {
        Self {
            x: self.x.max(b.x),
            y: self.y.max(b.y),
        }
    }
}

/// A line between two spots, `from` left of or below `to`. The area on its left is `winding`
/// higher than on its right
#[derive(Clone, Copy)]
struct Edge {
    from: Spot,
    to: Spot,
    winding: i64,
}

impl Edge {
    /// Whether `p` lies on the edge between its ends
    fn holds(self, p: Spot) -> bool {
        let along = self.to.minus(self.from);
        let at = p.minus(self.from);
        along.cross(at) == 0 && at.dot(along) > 0 && at.dot(along) < along.dot(along)
    }

    fn ends_at(self, p: Spot) -> bool {
        p == self.from || p == self.to
    }

    /// The spots where this edge and another one have to be split
    fn cuts(self, other: Self) -> Cuts {
        let first = [other.from, other.to].map(|p| self.holds(p).then_some(p));
        let second = [self.from, self.to].map(|p| other.holds(p).then_some(p));
        if first.iter().chain(&second).any(Option::is_some) {
            return Cuts { first, second };
        }
        let d = self.to.minus(self.from);
        let g = other.to.minus(other.from);
        let a = d.cross(other.from.minus(self.from));
        let b = d.cross(other.to.minus(self.from));
        let c = g.cross(self.from.minus(other.from));
        let h = g.cross(self.to.minus(other.from));
        let is_apart = |a: i64, b: i64| a < 0 && b > 0 || a > 0 && b < 0;
        if !(is_apart(a, b) && is_apart(c, h)) {
            return Cuts::NONE;
        }
        let t = c as f64 / (c as f64 - h as f64);
        let p = self.from.plus(Spot::nearest(d.vector() * t));
        // rounding may land on an end, and that edge then stays whole
        let cut = |e: Self| [(!e.ends_at(p)).then_some(p), None];
        Cuts {
            first: cut(self),
            second: cut(other),
        }
    }
}

/// Where two edges have to be split
struct Cuts {
    first: [Option<Spot>; 2],
    second: [Option<Spot>; 2],
}

impl Cuts {
    const NONE: Self = Self {
        first: [None; 2],
        second: [None; 2],
    };
}

/// Joins edges between the same spots. Edges that cancel each other out disappear
#[derive(Default)]
struct Edges {
    all: Vec<Edge>,
    known: HashMap<(Spot, Spot), usize>,
}

impl Edges {
    fn around(contours: &[Vec<Spot>]) -> Self {
        let mut edges = Self::default();
        for c in contours {
            for (i, &from) in c.iter().enumerate() {
                edges.add(from, c[(i + 1) % c.len()], 1);
            }
        }
        edges
    }

    fn add(&mut self, a: Spot, b: Spot, winding: i64) {
        let (from, to, winding) = match (a.x, a.y).cmp(&(b.x, b.y)) {
            Ordering::Equal => return,
            Ordering::Less => (a, b, winding),
            Ordering::Greater => (b, a, -winding),
        };
        let next = self.all.len();
        let i = *self.known.entry((from, to)).or_insert(next);
        if i == next {
            self.all.push(Edge { from, to, winding });
        } else {
            self.all[i].winding += winding;
        }
    }

    /// Edges from left to right, without those that have the same winding on both sides
    fn sorted(self) -> Vec<Edge> {
        let mut all = self.all;
        all.retain(|e| e.winding != 0);
        // edges that start at the same x keep their order, and the crossings depend on it
        all.sort_by_key(|e| e.from.x);
        all
    }
}

/// Splits edges until they meet only at their ends
///
/// Rounding a crossing to the grid bends both edges a little, which can make new crossings, so it
/// repeats
fn untangled(mut edges: Vec<Edge>) -> Result<Vec<Edge>, TextError> {
    for _ in 0..100 {
        if edges.len() > MOST_EDGES {
            return Err(TextError::TooComplex);
        }
        let mut cuts: Vec<Vec<Spot>> = vec![Vec::new(); edges.len()];
        let mut found = 0;
        for (i, &e) in edges.iter().enumerate() {
            check_now_and_then(i)?;
            let (low, high) = (e.from.y.min(e.to.y), e.from.y.max(e.to.y));
            for (k, &f) in edges.iter().enumerate().skip(i + 1) {
                if f.from.x > e.to.x {
                    break;
                }
                if f.from.y.min(f.to.y) > high || f.from.y.max(f.to.y) < low {
                    continue;
                }
                let Cuts { first, second } = e.cuts(f);
                let before = cuts[i].len() + cuts[k].len();
                cuts[i].extend(first.into_iter().flatten());
                cuts[k].extend(second.into_iter().flatten());
                found += cuts[i].len() + cuts[k].len() - before;
            }
            if found > 4 * MOST_EDGES {
                return Err(TextError::TooComplex);
            }
        }
        if found == 0 {
            return Ok(edges);
        }
        let mut next = Edges::default();
        for (e, mut cuts) in edges.into_iter().zip(cuts) {
            let along = e.to.minus(e.from);
            cuts.sort_by_key(|p| p.minus(e.from).dot(along));
            let mut from = e.from;
            for p in cuts {
                next.add(from, p, e.winding);
                from = p;
            }
            next.add(from, e.to, e.winding);
        }
        edges = next.sorted();
    }
    Err(TextError::TooComplex)
}

/// Looks at the budget at every 256th step of a long loop
fn check_now_and_then(step: usize) -> Result<(), TextError> {
    if step.is_multiple_of(256) {
        check_budget()?;
    }
    Ok(())
}

/// A side of the filled area, which lies on its left
#[derive(Clone, Copy)]
struct Side {
    from: Spot,
    to: Spot,
}

/// Keeps the edges with filled area on exactly one side
fn filled_sides(edges: &[Edge]) -> Result<Vec<Side>, TextError> {
    let mut sides = Vec::new();
    for (i, e) in edges.iter().enumerate() {
        check_now_and_then(i)?;
        // the middle of the edge in half steps stays exact
        let m = e.from.plus(e.to);
        let mut beyond = 0;
        for (k, f) in edges.iter().enumerate() {
            if k == i || 2 * f.to.x < m.x {
                continue;
            }
            let is_up = f.to.y > f.from.y;
            let (low, high) = if is_up {
                (f.from, f.to)
            } else {
                (f.to, f.from)
            };
            // a level edge never counts, and a spot belongs to the edge above it
            if m.y < 2 * low.y || m.y >= 2 * high.y {
                continue;
            }
            let at = m.minus(low.plus(low));
            if high.minus(low).cross(at) > 0 {
                beyond += if is_up { f.winding } else { -f.winding };
            }
        }
        // `beyond` belongs to the side that the search ran towards. Edges run to the right, or
        // straight up
        let is_rising = e.to.y > e.from.y;
        let (left, right) = if is_rising {
            (beyond + e.winding, beyond)
        } else {
            (beyond, beyond - e.winding)
        };
        match (left != 0, right != 0) {
            (true, false) => sides.push(Side {
                from: e.from,
                to: e.to,
            }),
            (false, true) => sides.push(Side {
                from: e.to,
                to: e.from,
            }),
            _ => {}
        }
    }
    Ok(sides)
}

/// Where a direction lies clockwise from the way back
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Turn {
    /// Less than half a turn
    Left,
    Straight,
    /// More than half a turn
    Right,
    /// The way back itself
    Back,
}

impl Turn {
    fn from(back: Spot, d: Spot) -> Self {
        match back.cross(d).cmp(&0) {
            Ordering::Less => Self::Left,
            Ordering::Greater => Self::Right,
            Ordering::Equal if back.dot(d) < 0 => Self::Straight,
            Ordering::Equal => Self::Back,
        }
    }
}

/// Whether the ways out and back lie within one grid step of each other as far as the shorter one
/// goes
///
/// Rounding leaves such hooks behind. Their walls lie on each other for a printer and for the
/// kernel
fn is_hook(back: Spot, out: Spot) -> bool {
    back.dot(out) > 0
        && (back.cross(out) as f64).abs() < back.vector().len().max(out.vector().len())
}

/// A closed chain of spots with filled area on the left
struct Ring {
    spots: Vec<Spot>,
    /// Whether a spot moved or went away
    has_changed: bool,
}

/// Chains the sides so that each ring stays within one piece of the filled area
///
/// Where several pieces of area touch in one spot, every ring steps back from it. A solid with an
/// edge that four walls share would not be closed
fn rings_of(mut sides: Vec<Side>) -> Result<Vec<Ring>, TextError> {
    sides.sort_by_key(|s| (s.from.x, s.from.y));
    // the first side that leaves each spot. The others follow it
    let mut leaving: HashMap<Spot, usize> = HashMap::new();
    for (i, s) in sides.iter().enumerate() {
        leaving.entry(s.from).or_insert(i);
    }
    let mut is_used = vec![false; sides.len()];
    let mut rings = Vec::new();
    for first in 0..sides.len() {
        if is_used[first] {
            continue;
        }
        let mut ring = Ring {
            spots: Vec::new(),
            has_changed: false,
        };
        let mut i = first;
        loop {
            is_used[i] = true;
            let at = sides[i].to;
            let back = sides[i].from.minus(at);
            let &start = leaving.get(&at).ok_or(TextError::TooComplex)?;
            let mut next = start;
            let mut count = 0;
            for (k, s) in sides.iter().enumerate().skip(start) {
                if s.from != at {
                    break;
                }
                count += 1;
                let (d, best) = (s.to.minus(at), sides[next].to.minus(at));
                let (turn, least) = (Turn::from(back, d), Turn::from(back, best));
                if turn < least || turn == least && best.cross(d) > 0 {
                    next = k;
                }
            }
            let out = sides[next].to.minus(at);
            if count > 1 {
                ring.has_changed = true;
                ring.spots.push(stepped_back(at, back, out));
            } else if is_hook(back, out) {
                ring.has_changed = true;
            } else if back.cross(out) != 0 {
                ring.spots.push(at);
            }
            i = next;
            if i == first {
                break;
            }
            if is_used[i] {
                return Err(TextError::TooComplex);
            }
        }
        rings.push(ring);
    }
    Ok(rings)
}

/// Moves a corner into the filled wedge between the ways out and back
fn stepped_back(at: Spot, back: Spot, out: Spot) -> Spot {
    let (o, b) = (out.vector(), back.vector());
    let half = atan2(o.cross(b), o.dot(b)).rem_euclid(TAU) / 2.0;
    let (s, c) = sin_cos(half);
    let u = o * (GAP / o.len());
    at.plus(Spot::nearest(v2(u.x * c - u.y * s, u.x * s + u.y * c)))
}

impl Ring {
    /// Twice the area in grid steps, negative for a hole. Measuring from a corner keeps the sum in
    /// range
    fn twice_area(&self) -> f64 {
        let o = self.spots[0];
        self.spots[1..].windows(2).fold(0.0, |sum, pair| {
            sum + pair[0].minus(o).cross(pair[1].minus(o)) as f64
        })
    }

    fn length(&self) -> f64 {
        let next = self.spots.iter().cycle().skip(1);
        let sides = self.spots.iter().zip(next);
        sides.fold(0.0, |sum, (a, b)| sum + b.minus(*a).vector().len())
    }
}

/// The outlines and holes of the filled area, which neither cross nor touch
fn separate_rings(mut contours: Vec<Vec<Spot>>) -> Result<Vec<Ring>, TextError> {
    // stepping back from one spot, or cutting off a hook, can run into a side that is very close,
    // so fill again until nothing changes
    for _ in 0..8 {
        let edges = untangled(Edges::around(&contours).sorted())?;
        let rings = rings_of(filled_sides(&edges)?)?;
        if !rings.iter().any(|r| r.has_changed) {
            return Ok(rings);
        }
        contours = rings.into_iter().map(|r| r.spots).collect();
    }
    Err(TextError::TooComplex)
}

/// An outline of the filled area with the holes in it
struct Outline {
    twice_area: f64,
    points: Vec<V2>,
    holes: Vec<Loop>,
}

/// The filled area of contours as profiles, each an outline with its holes
pub(super) fn filled_area(contours: Vec<Vec<Spot>>) -> Result<Vec<Profile>, TextError> {
    let mut outlines = Vec::new();
    let mut holes = Vec::new();
    for r in separate_rings(contours)? {
        if r.spots.len() < 3 {
            continue;
        }
        let twice_area = r.twice_area();
        // a ring of this area and length is about this wide
        if twice_area.abs() <= THREAD * r.length() {
            continue;
        }
        let points: Vec<V2> = r.spots.iter().map(|s| s.place()).collect();
        if twice_area > 0.0 {
            outlines.push(Outline {
                twice_area,
                points,
                holes: Vec::new(),
            });
        } else {
            holes.push(points);
        }
    }
    // the smallest outline around a hole is the one it belongs to
    outlines.sort_by(|a, b| a.twice_area.total_cmp(&b.twice_area));
    for h in holes {
        let home = outlines.iter_mut().find(|o| encloses(&o.points, h[0]));
        let home = home.ok_or(TextError::TooComplex)?;
        home.holes.push(Loop::polygon(&h)?);
    }
    let profile = |o: Outline| Ok(Profile::with_holes(Loop::polygon(&o.points)?, o.holes)?);
    outlines.into_iter().map(profile).collect()
}
