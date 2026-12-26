//! The search for the nearest face on the other side of a wall or a gap

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use crate::bounds::Bounds;
use crate::budget::{Limit, step};
use crate::gap::{closest_on_triangles, point_triangle_gap2, triangle_gap2};
use crate::ids::{Id, Table, Triangle};
use crate::nearest::closest_on_triangle;
use crate::order::by_size;
use crate::tolerance::SPECK;
use crate::tree::{BoxTree, TreeKind};
use crate::vector::{ORIGIN, V3, v3};

use super::proof::Target;

/// Faces look at each other from opposite sides when their normals differ by more than 120 degrees
const OPPOSED: f64 = -0.5;

/// Of the faces at the tip of a wedge, one at least turns this far from the face that the tip points
/// at
const SIDEWAYS: f64 = 0.02;

/// How many triangles around one the search looks at, unless they are all very close to it
///
/// With a large distance and thousands of long triangles, every one would be compared with all others
/// otherwise. The surface then moves less than it may
const MOST_SEEN: usize = 3000;

/// How many neighbors look for the other side together
const MOST_ALIKE: usize = 4;

/// Two parts of a surface that are this small beside the gap between them, both together, count as
/// two points
const SMALL_BESIDE: f64 = 0.2;

/// The share of a gap that has to be free around its middle
const FREE_BETWEEN: f64 = 0.4;

/// How many triangles the search remembers
const LATEST: usize = 16;

/// What is still to be looked at
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Next {
    /// A node of the tree
    Node(u32),
    /// A triangle that is at least this far away
    AtLeast(Triangle),
    /// One that is exactly this far away
    Exactly(Triangle),
}

/// Something to look at and how far away it is. The closest is the greatest, as a heap hands that out
#[derive(Clone, Copy, Debug)]
struct Ahead {
    gap: f64,
    what: Next,
}

impl Ord for Ahead {
    fn cmp(&self, other: &Self) -> Ordering {
        by_size(&other.gap, &self.gap).then_with(|| self.what.cmp(&other.what))
    }
}

impl PartialOrd for Ahead {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Ahead {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Ahead {}

/// A node of the tree, with what it holds of the order
#[derive(Clone, Copy)]
struct TreePart {
    node: u32,
    first: u32,
    count: u32,
}

/// The search, for one triangle after the other
pub(super) struct OtherSide<'a> {
    o: &'a Target,
    /// Between which numbers the normals below each node lie
    leanings: Vec<Bounds>,
    /// Square to the longest side of each triangle, within its plane
    across: Table<Triangle, V3>,
    /// What is still to be looked at for one triangle
    ahead: BinaryHeap<Ahead>,
    /// The nodes below which that face can be for each triangle of a part
    starts: Vec<u32>,
    /// The last triangle that looks back from the other side. It is mostly a good first guess for a
    /// neighbor
    found: Option<Triangle>,
    /// Triangles that were close to the middle between two others
    ///
    /// One of them mostly is again, which saves the way through the tree. That is long where the
    /// boxes of thin triangles all overlap
    latest: Vec<Triangle>,
    stack: Vec<u32>,
    /// The most triangles that one of them is compared with, unless all are very close to it
    most_seen: usize,
}

impl<'a> OtherSide<'a> {
    pub(super) fn new(o: &'a Target) -> Self {
        Self::with_most_seen(o, MOST_SEEN)
    }

    fn with_most_seen(o: &'a Target, most_seen: usize) -> Self {
        let across = o
            .triangles
            .numbered()
            .map(|(t, &corners)| longest_way(corners).cross(o.normals[t]).unit());
        Self {
            o,
            leanings: o.leanings(),
            across: across.collect(),
            ahead: BinaryHeap::new(),
            starts: Vec::new(),
            found: None,
            latest: Vec::new(),
            stack: Vec::new(),
            most_seen,
        }
    }

    /// A quarter of the way to the nearest face on the other side of a wall or a gap, and at most
    /// `within`
    ///
    /// That is a face that looks the other way. Where a sharp edge comes close to a face, those
    /// beside the edge look along it, so any face that does not look the same way counts too when
    /// there is something between both
    pub(super) fn room_beside(&mut self, within: f64) -> Result<Table<Triangle, f64>, Limit> {
        let o = self.o;
        let most = 4.0 * within;
        let mut out = Table::filled(o.triangles.len(), SPECK);
        // neighbors mostly find the other side about as far away, so nobody looks much farther at
        // first
        let mut reach = most;
        for part in o.tree.parts(MOST_ALIKE) {
            self.start(part.node, reach)?;
            let mut widest = 0f64;
            for &t in &o.tree.order[TreeKind::leaf(part.first, part.count)] {
                let t = Triangle::new(t as usize);
                if o.normals[t] == ORIGIN {
                    out[t] = within.max(SPECK);
                    continue;
                }
                let mut least = self.nearest(t, within, reach)?;
                while least >= reach && reach < most {
                    reach = most.min(4.0 * reach);
                    self.start(part.node, reach)?;
                    least = self.nearest(t, within, reach)?;
                }
                widest = widest.max(least);
                out[t] = (least / 4.0).max(SPECK);
            }
            if widest > 0.0 {
                reach = most.min(1.1 * widest);
            }
        }
        Ok(out)
    }

    /// Finds the nodes that matter for the triangles below a node, up to `reach` away
    ///
    /// They are not much smaller than that node, as only a single triangle can tell more
    fn start(&mut self, part: u32, reach: f64) -> Result<(), Limit> {
        self.starts.clear();
        let nodes = &self.o.tree.nodes;
        let own = nodes[part as usize].bounds;
        let mut work: Vec<u32> = vec![0];
        while let Some(n) = work.pop() {
            step(1)?;
            let node = nodes[n as usize];
            let turn = least_product(self.leanings[part as usize], self.leanings[n as usize]);
            if turn > SIDEWAYS {
                continue;
            }
            let gap = own.gap2(node.bounds).sqrt();
            if gap >= reach || turn > OPPOSED && self.none_apart(own, node.bounds, gap) {
                continue;
            }
            match node.kind {
                TreeKind::Branch { right }
                    if turn > OPPOSED || node.bounds.size().len() > own.size().len() =>
                {
                    work.extend([right, n + 1]);
                }
                _ => self.starts.push(n),
            }
        }
        Ok(())
    }

    /// How far the nearest face on the other side of a triangle is, or `reach` when there is none
    /// before that
    fn nearest(&mut self, t: Triangle, within: f64, reach: f64) -> Result<f64, Limit> {
        let o = self.o;
        let (own, normal, around) = (o.triangles[t], o.normals[t], o.tree.boxes[t.row()]);
        // long triangles have thousands of others beside them at any distance
        let enough = (8.0 * around.size().len()).min(within / 4.0);
        let mut least = reach;
        if let Some(other) = self.found
            && o.normals[other].dot(normal) <= OPPOSED
        {
            least = least.min(triangle_gap2(own, o.triangles[other]).sqrt());
        }
        let mut seen = 0;
        self.ahead.clear();
        for k in 0..self.starts.len() {
            self.push_node(self.starts[k], t, least);
        }
        while let Some(Ahead { gap: reached, what }) = self.ahead.pop() {
            step(1)?;
            if reached >= least {
                break;
            }
            // nothing before this place looks at the triangle, so it is safe to call it the other
            // side
            if seen > self.most_seen && reached >= enough {
                return Ok(reached);
            }
            match what {
                Next::AtLeast(other) => {
                    let gap = triangle_gap2(own, o.triangles[other]).sqrt();
                    if gap >= least {
                        continue;
                    }
                    if o.normals[other].dot(normal) <= OPPOSED {
                        least = gap;
                        self.found = Some(other);
                    } else {
                        let what = Next::Exactly(other);
                        self.ahead.push(Ahead { gap, what });
                    }
                }
                Next::Exactly(other) => {
                    // this look costs far more than the others
                    seen += 10;
                    if self.are_apart(t, other, reached) {
                        least = reached;
                    }
                }
                Next::Node(n) => {
                    let node = o.tree.nodes[n as usize];
                    // one look settles all the faces in a part of the surface that none of them
                    // look back from
                    if least_dot(self.leanings[n as usize], normal) > OPPOSED
                        && self.none_apart(around, node.bounds, reached)
                    {
                        continue;
                    }
                    match node.kind {
                        TreeKind::Branch { right } => {
                            self.push_node(n + 1, t, least);
                            self.push_node(right, t, least);
                        }
                        TreeKind::Leaf { first, count } => {
                            seen += count as usize;
                            let faces = &o.tree.order[TreeKind::leaf(first, count)];
                            self.push_faces(faces, node.bounds, t, least, reached);
                        }
                    }
                }
            }
        }
        Ok(least)
    }

    /// Puts the faces in a box that is at least `reached` away before the others that are farther
    /// away
    fn push_faces(&mut self, faces: &[u32], within: Bounds, t: Triangle, least: f64, reached: f64) {
        let o = self.o;
        let (around, own, normal) = (o.tree.boxes[t.row()], o.triangles[t], o.normals[t]);
        let faces = faces.iter().map(|&k| Triangle::new(k as usize));
        // the box around all their directions may reach back where none of them does
        let looks_back = |f: Triangle| o.normals[f].dot(normal) <= OPPOSED;
        if !faces.clone().any(looks_back) && self.none_apart(around, within, reached) {
            return;
        }
        for other in faces {
            let turn = o.normals[other].dot(normal);
            if turn > SIDEWAYS || o.normals[other] == ORIGIN {
                continue;
            }
            let theirs = o.tree.boxes[other.row()];
            let gap = theirs.gap2(around).sqrt();
            if gap >= least || turn > OPPOSED && self.none_apart(around, theirs, gap) {
                continue;
            }
            // measuring the distance takes far longer than a look along some directions. Small
            // triangles far from each other are about as far apart along the line between them
            let between = (theirs.center() - around.center()).unit();
            let ways = [
                between,
                normal,
                self.across[t],
                o.normals[other],
                self.across[other],
            ];
            let gap = ways.into_iter().fold(gap, |gap, way| {
                gap.max(gap_along(own, o.triangles[other], way))
            });
            if gap < least {
                let what = Next::AtLeast(other);
                self.ahead.push(Ahead { gap, what });
            }
        }
    }

    /// Puts a node before the others that are farther away, unless nothing below it matters
    fn push_node(&mut self, n: u32, t: Triangle, least: f64) {
        let o = self.o;
        let normal = o.normals[t];
        if least_dot(self.leanings[n as usize], normal) > SIDEWAYS {
            return;
        }
        let (own, around) = (o.triangles[t], o.tree.boxes[t.row()]);
        let theirs = o.tree.nodes[n as usize].bounds;
        let gap = theirs.gap2(around).sqrt();
        if gap >= least {
            return;
        }
        // the box around a long triangle is close to much that the triangle is far from
        let between = (theirs.center() - around.center()).unit();
        let gap = [normal, self.across[t], between]
            .into_iter()
            .fold(gap, |gap, way| gap.max(box_gap_along(theirs, own, way)));
        if gap < least {
            let what = Next::Node(n);
            self.ahead.push(Ahead { gap, what });
        }
    }

    /// Whether the surface surely comes so close to the middle between two boxes that `are_apart`
    /// would say no for every triangle in one with every triangle in the other. `gap` is at most the
    /// distance between the boxes
    fn none_apart(&mut self, a: Bounds, b: Bounds, gap: f64) -> bool {
        if !are_small(a, b, gap) {
            return false;
        }
        // the middle of any two places is this close to the middle of both boxes
        let spread = (a.size().len() + b.size().len()) / 4.0;
        let middle = (a.center() + b.center()) * 0.5;
        self.is_near(middle, FREE_BETWEEN * gap - spread)
    }

    /// Whether there is a wall or a gap between two triangles that are `gap` apart, and not only an
    /// edge or a groove
    ///
    /// Looks halfway between them. Next to an edge of 90 degrees that place is nearer to the surface
    /// than 0.36 times the gap, and in the middle of a wall it is half the gap away
    fn are_apart(&mut self, t: Triangle, u: Triangle, gap: f64) -> bool {
        if gap <= SPECK {
            return false;
        }
        let o = self.o;
        let (p, q) = (o.triangles[t], o.triangles[u]);
        let mut looks = close_middles(p, q, gap).to_vec();
        // the closest places can lie at the rim of both, where a third face is close to everything
        if !are_small(o.tree.boxes[t.row()], o.tree.boxes[u.row()], gap) {
            let [a, b] = looks[0];
            let middle = |t: [V3; 3]| (t[0] + t[1] + t[2]) * (1.0 / 3.0);
            let into = a + (middle(p) - a).unit() * gap;
            let away = b + (middle(q) - b).unit() * gap;
            looks.push([into, closest_on_triangle(into, q)]);
            looks.push([closest_on_triangle(away, p), away]);
        }
        looks.into_iter().any(|[x, y]| {
            let far = (x - y).len();
            far <= 1.5 * gap && !self.is_near((x + y) * 0.5, FREE_BETWEEN * far)
        })
    }

    /// Whether any triangle is closer than `reach` to a place
    fn is_near(&mut self, place: V3, reach: f64) -> bool {
        if reach.is_nan() || reach <= 0.0 {
            return false;
        }
        let o = self.o;
        let most = reach * reach;
        let probe = Bounds::point(place);
        // a corner tells it at once for most of them
        let by_corner = |t: &Triangle| {
            let way = o.triangles[*t][0] - place;
            way.dot(way) < most
        };
        let by_distance = |t: &Triangle| {
            o.tree.boxes[t.row()].gap2(probe) < most
                && point_triangle_gap2(place, o.triangles[*t]) < most
        };
        let known = self.latest.iter().position(by_corner);
        if let Some(n) = known.or_else(|| self.latest.iter().position(by_distance)) {
            self.latest.swap(0, n);
            return true;
        }
        let Some(found) = o.any_within(place, reach, &mut self.stack) else {
            return false;
        };
        if self.latest.len() == LATEST {
            self.latest.pop();
        }
        self.latest.push(found);
        let last = self.latest.len() - 1;
        self.latest.swap(0, last);
        true
    }
}

impl Target {
    /// Between which numbers the normals below each node lie, by x, y and z. Slivers do not count
    fn leanings(&self) -> Vec<Bounds> {
        let none = Bounds {
            low: v3(1.0, 1.0, 1.0),
            high: v3(-1.0, -1.0, -1.0),
        };
        let mut out = vec![none; self.tree.nodes.len()];
        // both halves of a node come after it
        for (i, node) in self.tree.nodes.iter().enumerate().rev() {
            out[i] = match node.kind {
                TreeKind::Branch { right } => out[i + 1].join(out[right as usize]),
                TreeKind::Leaf { first, count } => self.tree.order[TreeKind::leaf(first, count)]
                    .iter()
                    .map(|&k| self.normals[Triangle::new(k as usize)])
                    .filter(|&n| n != ORIGIN)
                    .fold(none, |all, n| all.join(Bounds::point(n))),
            };
        }
        out
    }

    /// Any triangle that is closer than `reach` to a place
    fn any_within(&self, place: V3, reach: f64, stack: &mut Vec<u32>) -> Option<Triangle> {
        let probe = Bounds::point(place);
        stack.clear();
        stack.push(0);
        while let Some(i) = stack.pop() {
            let node = self.tree.nodes[i as usize];
            if node.bounds.gap2(probe) >= reach * reach {
                continue;
            }
            match node.kind {
                TreeKind::Leaf { first, count } => {
                    let found = self.tree.order[TreeKind::leaf(first, count)]
                        .iter()
                        .map(|&k| Triangle::new(k as usize))
                        .find(|&t| point_triangle_gap2(place, self.triangles[t]) < reach * reach);
                    if found.is_some() {
                        return found;
                    }
                }
                TreeKind::Branch { right } => {
                    let gap = |i: u32| self.tree.nodes[i as usize].bounds.gap2(probe);
                    // the closer half mostly has one already
                    stack.extend(if gap(i + 1) <= gap(right) {
                        [right, i + 1]
                    } else {
                        [i + 1, right]
                    });
                }
            }
        }
        None
    }
}

impl BoxTree {
    /// The largest parts of the tree that hold this many boxes at most
    fn parts(&self, most: usize) -> Vec<TreePart> {
        // the boxes below the nodes of a part lie side by side in the order
        let mut parts: Vec<Option<TreePart>> = vec![None; self.nodes.len()];
        for (i, node) in self.nodes.iter().enumerate().rev() {
            let part = |first, count| {
                let node = i as u32;
                Some(TreePart { node, first, count })
            };
            parts[i] = match node.kind {
                TreeKind::Leaf { first, count } => part(first, count),
                TreeKind::Branch { right } => parts[i + 1]
                    .zip(parts[right as usize])
                    .and_then(|(a, b)| part(a.first, a.count + b.count)),
            };
        }
        let mut out = Vec::new();
        let mut work: Vec<u32> = if self.nodes.is_empty() {
            Vec::new()
        } else {
            vec![0]
        };
        while let Some(i) = work.pop() {
            match (self.nodes[i as usize].kind, parts[i as usize]) {
                (TreeKind::Branch { right }, Some(p)) if p.count as usize > most => {
                    work.extend([right, i + 1]);
                }
                (_, part) => out.extend(part),
            }
        }
        out
    }
}

/// The least product of a vector with all others in a box
fn least_dot(b: Bounds, v: V3) -> f64 {
    (b.low.x * v.x).min(b.high.x * v.x)
        + (b.low.y * v.y).min(b.high.y * v.y)
        + (b.low.z * v.z).min(b.high.z * v.z)
}

/// The least product of any vector in one box with any in another
fn least_product(a: Bounds, b: Bounds) -> f64 {
    let least = |p: f64, q: f64, x: f64, y: f64| (p * x).min(p * y).min(q * x).min(q * y);
    least(a.low.x, a.high.x, b.low.x, b.high.x)
        + least(a.low.y, a.high.y, b.low.y, b.high.y)
        + least(a.low.z, a.high.z, b.low.z, b.high.z)
}

fn longest_way(t: [V3; 3]) -> V3 {
    [t[2] - t[1], t[0] - t[2]]
        .into_iter()
        .fold(t[1] - t[0], |best, way| {
            if way.dot(way) > best.dot(best) {
                way
            } else {
                best
            }
        })
}

/// From where to where a triangle reaches in one direction
fn span_along(t: [V3; 3], way: V3) -> [f64; 2] {
    let [p, q, r] = t.map(|p| p.dot(way));
    [p.min(q).min(r), p.max(q).max(r)]
}

/// How far two triangles are apart in one direction of length 1, or less than zero
fn gap_along(a: [V3; 3], b: [V3; 3], way: V3) -> f64 {
    let ([low, high], [from, to]) = (span_along(a, way), span_along(b, way));
    (from - high).max(low - to)
}

/// How far a box and a triangle are apart in one direction of length 1, or less than zero
fn box_gap_along(b: Bounds, t: [V3; 3], way: V3) -> f64 {
    let [low, high] = span_along(t, way);
    (least_dot(b, way) - high).max(low + least_dot(b, way * -1.0))
}

fn are_small(a: Bounds, b: Bounds, gap: f64) -> bool {
    a.size().len() + b.size().len() <= 2.0 * SMALL_BESIDE * gap
}

/// The closest points of two triangles, and the middles of all places that are about as close, as
/// along an edge that runs beside a face
fn close_middles(p: [V3; 3], q: [V3; 3], gap: f64) -> [[V3; 2]; 2] {
    let closest = closest_on_triangles(p, q);
    let places = (0..3).flat_map(|i| {
        [
            [p[i], closest_on_triangle(p[i], q)],
            [closest_on_triangle(q[i], p), q[i]],
        ]
    });
    let (mut sum, mut count) = ([ORIGIN; 2], 0.0);
    for [x, y] in places {
        if (x - y).len() <= 1.2 * gap {
            sum = [sum[0] + x, sum[1] + y];
            count += 1.0;
        }
    }
    if count == 0.0 {
        [closest, closest]
    } else {
        [closest, sum.map(|s| s * (1.0 / count))]
    }
}

#[cfg(test)]
mod tests;
