//! `cad/boolean_flatten.blood`

use crate::boolean::{drop_axis, settle_joins};
use crate::clean::Workshop;
use crate::clip::{BLOCKED, Clipper, Node, Side, Weave};
use crate::clip_ears::line_box;
use crate::faces::FaceNumber;
use crate::math::{V2, V3, atan2, v2};
use crate::region::segment_gap;
use crate::solid::{after, before};
use crate::tolerance::{REACH, SPECK};
use crate::tree::{BoxTree, by_key};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

/// What came of the search for folds in flat faces
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Folds {
    None,
    Kept,
    Filled,
}

/// How two triangles lie at the edge that they share
#[derive(Clone, Copy, PartialEq, Eq)]
enum Crease {
    Open,
    Close,
    Folded,
}

/// The error of a cross product of two sides, for sides of length 1
pub const ROUNDING: f64 = 4e-15;

/// A point on one side of an outline that belongs to place `spot`
#[derive(Clone, Copy)]
struct Notch {
    side: usize,
    along: f64,
    spot: usize,
}

/// An outline of a flat patch, with the places where it touches or crosses itself
struct Outline {
    at: Vec<V2>,
    follower: Vec<usize>,
    spot: Vec<usize>,
    notches: Vec<Notch>,
    spots: usize,
}

impl Outline {
    fn new(at: Vec<V2>, follower: Vec<usize>, speck: f64) -> Outline {
        let sides = BoxTree::new((0..at.len()).map(|i| line_box(at[i], at[follower[i]]).grown(speck)).collect());
        let mut stack = vec![];
        let mut near = vec![];
        let mut spot: Vec<usize> = (0..at.len()).collect();
        let mut leader = vec![0; at.len()];
        for i in 0..at.len() {
            leader[follower[i]] = i;
        }
        for i in 0..at.len() {
            sides.neighbors(&line_box(at[i], at[i]), &mut stack, &mut near);
            for &j in &near {
                if j >= i {
                    break;
                }
                if spot[follower[i]] == spot[j] || spot[leader[i]] == spot[j] {
                    continue;
                }
                if at[j].minus(at[i]).len() <= speck {
                    spot[i] = spot[j];
                    break;
                }
            }
        }
        let mut o = Outline { spots: at.len(), at, follower, spot, notches: vec![] };
        let mut through: Vec<Vec<usize>> = vec![];
        for i in 0..o.at.len() {
            let mut places = vec![o.spot[i], o.spot[o.follower[i]]];
            let a = o.at[i];
            let d = o.at[o.follower[i]].minus(a);
            sides.neighbors(&line_box(a, a.plus(d)).grown(speck), &mut stack, &mut near);
            for &k in &near {
                let p = o.at[k].minus(a);
                // not a number on a side without length, so the test below asks for what has to be true
                let along = p.dot(d) / d.dot(d);
                let inside = along > 0.0 && along < 1.0;
                if !inside || d.cross(p).abs() > speck * d.len() || places.contains(&o.spot[k]) {
                    continue;
                }
                places.push(o.spot[k]);
                o.notches.push(Notch { side: i, along, spot: o.spot[k] });
            }
            through.push(places);
        }
        for i in 0..o.at.len() {
            let a = o.at[i];
            let b = o.at[o.follower[i]];
            sides.neighbors(&line_box(a, b), &mut stack, &mut near);
            for &j in &near {
                if j <= i {
                    continue;
                }
                let c = o.at[j];
                let d = o.at[o.follower[j]];
                if a.x.max(b.x) < c.x.min(d.x) || c.x.max(d.x) < a.x.min(b.x) {
                    continue;
                }
                if a.y.max(b.y) < c.y.min(d.y) || c.y.max(d.y) < a.y.min(b.y) {
                    continue;
                }
                let u = b.minus(a);
                let v = d.minus(c);
                let ha = v.cross(a.minus(c));
                let hb = v.cross(b.minus(c));
                let hc = u.cross(c.minus(a));
                let hd = u.cross(d.minus(a));
                if (ha > 0.0) == (hb > 0.0) || (hc > 0.0) == (hd > 0.0) {
                    continue;
                }
                let mut share = false;
                for p in &through[i] {
                    if through[j].contains(p) {
                        share = true;
                    }
                }
                if share {
                    continue;
                }
                o.notches.push(Notch { side: i, along: ha / (ha - hb), spot: o.spots });
                o.notches.push(Notch { side: j, along: hc / (hc - hd), spot: o.spots });
                o.spots += 1;
            }
        }
        o.notches.sort_by(|a, b| a.side.cmp(&b.side).then(by_key((a.along, a.spot), (b.along, b.spot))));
        o
    }
}

impl Workshop {
    pub fn flatten(&mut self) -> Folds {
        let mut found = Folds::None;
        let mut patch = vec![];
        let mut number = 0;
        for h in 0..self.corners.len() {
            if self.gone[h / 3] || !self.changed[h / 3] && !self.changed[self.pair[h] / 3] {
                continue;
            }
            let crease = self.crease(h);
            if crease != Crease::Open && found == Folds::None {
                found = Folds::Kept;
            }
            if crease != Crease::Folded {
                continue;
            }
            while patch.len() < self.gone.len() {
                patch.push(0);
            }
            let mine = h / 3;
            let other = self.pair[h] / 3;
            let seeds = if self.area_vector(mine).len() >= self.area_vector(other).len() {
                [mine, other]
            } else {
                [other, mine]
            };
            for seed in seeds {
                number += 1;
                let normal = self.area_vector(seed).unit();
                let members = self.spread(seed, normal, &mut patch, number);
                if self.refill(&members, &patch, number, normal) {
                    found = Folds::Filled;
                    break;
                }
            }
        }
        found
    }

    fn crease(&self, h: usize) -> Crease {
        let (n, m) = (self.area_vector(h / 3), self.area_vector(self.pair[h] / 3));
        let (large_n, large_m) = (n.len(), m.len());
        let (stray_n, stray_m) = (ROUNDING * self.reach2(h / 3), ROUNDING * self.reach2(self.pair[h] / 3));
        let turn = n.dot(m);
        if turn > 1e-9 * large_n * large_m + stray_n * large_m + stray_m * large_n {
            return Crease::Open;
        }
        let a = self.at(h);
        let (over, back) = (self.at(before(self.pair[h])).minus(a), self.at(before(h)).minus(a));
        let (far, own) = (over.dot(n).abs(), back.dot(m).abs());
        if turn < 0.0 && (far <= self.speck * large_n || own <= self.speck * large_m) {
            return Crease::Folded;
        }
        let loose = (1.0 + 1e-6) * self.speck;
        if far <= loose * large_n + stray_n * over.len() || own <= loose * large_m + stray_m * back.len() {
            Crease::Close
        } else {
            Crease::Open
        }
    }

    fn reach2(&self, t: usize) -> f64 {
        let (a, b, c) = (self.at(3 * t), self.at(3 * t + 1), self.at(3 * t + 2));
        let (ab, bc, ca) = (b.minus(a), c.minus(b), a.minus(c));
        ab.dot(ab).max(bc.dot(bc)).max(ca.dot(ca))
    }

    fn spread(&self, seed: usize, normal: V3, patch: &mut [usize], number: usize) -> Vec<usize> {
        let height = self.at(3 * seed).dot(normal);
        let mut members = vec![seed];
        patch[seed] = number;
        let mut at = 0;
        while at < members.len() {
            let t = members[at];
            at += 1;
            for h in 3 * t..3 * t + 3 {
                let other = self.pair[h] / 3;
                if patch[other] == number {
                    continue;
                }
                let mut flat = true;
                for k in 3 * other..3 * other + 3 {
                    if (self.at(k).dot(normal) - height).abs() > self.speck {
                        flat = false;
                    }
                }
                if flat {
                    patch[other] = number;
                    members.push(other);
                }
            }
        }
        members
    }

    fn area_vector(&self, t: usize) -> V3 {
        let a = self.at(3 * t);
        self.at(3 * t + 1).minus(a).cross(self.at(3 * t + 2).minus(a))
    }

    fn refill(&mut self, members: &[usize], patch: &[usize], number: usize, normal: V3) -> bool {
        let mut before_area = 0.0;
        for &t in members {
            before_area += self.area_vector(t).len();
        }
        let mut sides = vec![];
        for &t in members {
            for h in 3 * t..3 * t + 3 {
                if patch[self.pair[h] / 3] != number {
                    sides.push(h);
                }
            }
        }
        sides.sort();
        let mut follower = vec![];
        for &h in &sides {
            let mut k = after(h);
            while patch[self.pair[k] / 3] == number {
                k = after(self.pair[k]);
            }
            follower.push(place_of(&sides, k));
        }
        for (i, &next) in follower.iter().enumerate() {
            if next == i {
                return false;
            }
        }
        let outline =
            Outline::new(sides.iter().map(|&h| drop_axis(self.at(h), normal)).collect(), follower, self.speck);

        let point_count = self.points.len();
        let mut vertex: Vec<Option<usize>> = vec![None; outline.spots];
        for i in 0..sides.len() {
            if vertex[outline.spot[i]].is_none() {
                vertex[outline.spot[i]] = Some(self.corners[sides[i]]);
            }
        }
        let mut nodes: Vec<Node> = vec![];
        let mut visits: Vec<Vec<usize>> = (0..outline.spots).map(|_| vec![]).collect();
        let mut first_node = vec![];
        let mut n = 0;
        for i in 0..sides.len() {
            first_node.push(nodes.len());
            visits[outline.spot[i]].push(nodes.len());
            nodes.push(piece(&self.points, vertex[outline.spot[i]].unwrap_or(0), normal, nodes.len()));
            while n < outline.notches.len() && outline.notches[n].side == i {
                let notch = outline.notches[n];
                let id = vertex[notch.spot].unwrap_or(self.points.len());
                if id == self.points.len() {
                    self.points.push(self.at(sides[i]).plus(self.edge(sides[i]).times(notch.along)));
                    vertex[notch.spot] = Some(id);
                }
                visits[notch.spot].push(nodes.len());
                nodes.push(piece(&self.points, id, normal, nodes.len()));
                n += 1;
            }
        }
        for i in 0..sides.len() {
            let end = if i + 1 < sides.len() { first_node[i + 1] } else { nodes.len() };
            nodes[end - 1].next = first_node[outline.follower[i]];
        }
        for i in 0..nodes.len() {
            let next = nodes[i].next;
            nodes[next].prev = i;
        }
        let fixed = nodes.clone();
        for v in &visits {
            if v.len() > 1 {
                uncross(&fixed, v, &mut nodes);
            }
        }

        let first = self.corners.len();
        let mut weave = Weave { corners: std::mem::take(&mut self.corners), joins: vec![] };
        let mut edges = nodes.len();
        let up = facing_up(&nodes);
        let mut turned = false;
        let mut after_area = 0.0;
        let mut from = first / 3;
        for side in [true, false] {
            let mut clipper = Clipper { next_edge: edges, ..Clipper::default() };
            for &node in &nodes {
                let p = node.at;
                clipper.nodes.push(if side { node } else { Node { at: v2(p.y, p.x), ..node } });
            }
            let mut seen = vec![false; nodes.len()];
            for i in 0..nodes.len() {
                if seen[i] || up[i] != side {
                    continue;
                }
                clipper.close_loop(i);
                let mut j = i;
                loop {
                    seen[j] = true;
                    j = clipper.nodes[j].next;
                    if j == i {
                        break;
                    }
                }
            }
            clipper.clip(&mut weave);
            edges = clipper.next_edge;
            for t in from..weave.corners.len() / 3 {
                let a = self.points[weave.corners[3 * t]];
                let n = self.points[weave.corners[3 * t + 1]]
                    .minus(a)
                    .cross(self.points[weave.corners[3 * t + 2]].minus(a));
                after_area += n.len();
                if (n.dot(normal) > 0.0) != side && n.len() > self.speck * self.speck {
                    turned = true;
                }
            }
            from = weave.corners.len() / 3;
        }
        let Weave { corners, mut joins } = weave;
        self.corners = corners;
        if turned && after_area >= before_area * (1.0 - 1e-9) {
            self.corners.truncate(first);
            self.points.truncate(point_count);
            return false;
        }
        let known = self.numbers_of(members, first / 3, normal);
        for f in known {
            self.face.push(f);
        }
        while self.pair.len() < self.corners.len() {
            self.pair.push(0);
        }
        while self.gone.len() < self.corners.len() / 3 {
            self.gone.push(false);
            self.awake.push(true);
            self.changed.push(true);
        }
        for &t in members {
            self.gone[t] = true;
        }

        let mut moved: HashMap<usize, usize> = HashMap::new();
        let mut outside: Vec<(usize, usize)> = vec![];
        for i in 0..sides.len() {
            let end = if i + 1 < sides.len() { first_node[i + 1] } else { nodes.len() };
            let mut h = resolve(&moved, self.pair[sides[i]]);
            let mut k = end - 1;
            while k > first_node[i] {
                outside.push((h, k));
                h = self.notch(h, nodes[k].vertex, &mut moved);
                k -= 1;
            }
            outside.push((h, k));
        }
        for o in &outside {
            joins.push((Side::Half(resolve(&moved, o.0)), Side::Edge(2 * o.1 + 1)));
        }
        for link in settle_joins(&joins) {
            self.link(link.0, link.1);
        }
        let mut done: HashSet<usize> = HashSet::new();
        let mut used: HashSet<usize> = HashSet::new();
        for o in &outside {
            let h = after(resolve(&moved, o.0));
            if done.contains(&h) {
                continue;
            }
            let mut id = nodes[o.1].vertex;
            if !used.insert(id) {
                self.points.push(self.points[id]);
                id = self.points.len() - 1;
            }
            let fan = self.fan(h);
            for &k in &fan {
                done.insert(k);
                self.corners[k] = id;
            }
            self.rouse_around(&fan);
        }
        for o in &outside {
            let h = resolve(&moved, o.0);
            self.mark(h);
            for k in [h, after(h), before(h)] {
                self.rouse(k);
            }
        }
        for o in &outside {
            let h = resolve(&moved, o.0);
            for k in [h, after(h), before(h)] {
                if !self.gone[k / 3] && self.corners[k] == self.corners[after(k)] {
                    self.merge(k, true);
                }
            }
        }
        true
    }

    fn numbers_of(&self, members: &[usize], first: usize, normal: V3) -> Vec<FaceNumber> {
        let mut largest = members[0];
        let mut mixed = false;
        for &t in members {
            if self.face[t] != self.face[largest] {
                mixed = true;
            }
            if self.area_vector(t).len() > self.area_vector(largest).len() {
                largest = t;
            }
        }
        let count = self.corners.len() / 3;
        if !mixed {
            return vec![self.face[largest]; count - first];
        }
        let flat: Vec<[V2; 3]> = members.iter().map(|&m| self.flat_corners(m, normal)).collect();
        let boxes =
            BoxTree::new(flat.iter().map(|f| line_box(f[0], f[1]).join(line_box(f[1], f[2])).grown(SPECK)).collect());
        let mut stack = vec![];
        let mut near = vec![];
        let mut out = vec![];
        for t in first..count {
            let at = self.flat_corners(t, normal);
            let middle = at[0].plus(at[1]).plus(at[2]).times(1.0 / 3.0);
            let mut layers: Vec<(FaceNumber, i64, f64)> = vec![];
            boxes.neighbors(&line_box(middle, middle), &mut stack, &mut near);
            for &i in &near {
                if triangle_gap(middle, flat[i]) > 0.0 {
                    continue;
                }
                let number = self.face[members[i]];
                let area = triangle_turn(flat[i]).abs();
                let step = if (triangle_turn(flat[i]) > 0.0) == (triangle_turn(at) > 0.0) { 1 } else { -1 };
                let mut known = false;
                for l in &mut layers {
                    if l.0 == number {
                        l.1 += step;
                        l.2 = l.2.max(area);
                        known = true;
                    }
                }
                if !known {
                    layers.push((number, step, area));
                }
            }
            let mut best =
                if layers.is_empty() { self.face[members[nearest_triangle(middle, &flat)]] } else { layers[0].0 };
            let mut most = 0.0;
            for l in &layers {
                if l.1 > 0 && l.2 > most {
                    most = l.2;
                    best = l.0;
                }
            }
            out.push(best);
        }
        out
    }

    fn flat_corners(&self, t: usize, normal: V3) -> [V2; 3] {
        [
            drop_axis(self.at(3 * t), normal),
            drop_axis(self.at(3 * t + 1), normal),
            drop_axis(self.at(3 * t + 2), normal),
        ]
    }

    fn notch(&mut self, h: usize, vertex: usize, moved: &mut HashMap<usize, usize>) -> usize {
        let h1 = after(h);
        let fresh = self.corners.len();
        let b = self.corners[h1];
        let c = self.corners[before(h)];
        for v in [vertex, b, c] {
            self.corners.push(v);
        }
        for _ in 0..3 {
            self.pair.push(0);
        }
        self.gone.push(false);
        self.awake.push(true);
        self.changed.push(true);
        self.face.push(self.face[h / 3]);
        self.corners[h1] = vertex;
        self.link(fresh + 1, self.pair[h1]);
        self.link(h1, fresh + 2);
        moved.insert(h1, fresh + 1);
        fresh
    }
}

fn nearest_triangle(p: V2, flat: &[[V2; 3]]) -> usize {
    let mut least = f64::INFINITY;
    let mut nearest = 0;
    for (i, &f) in flat.iter().enumerate() {
        let gap = triangle_gap(p, f);
        if gap < least {
            least = gap;
            nearest = i;
        }
    }
    nearest
}

fn triangle_turn(at: [V2; 3]) -> f64 {
    at[1].minus(at[0]).cross(at[2].minus(at[0]))
}

fn triangle_gap(p: V2, at: [V2; 3]) -> f64 {
    let a = triangle_turn([at[0], at[1], p]);
    let b = triangle_turn([at[1], at[2], p]);
    let c = triangle_turn([at[2], at[0], p]);
    if a >= 0.0 && b >= 0.0 && c >= 0.0 || a <= 0.0 && b <= 0.0 && c <= 0.0 {
        return 0.0;
    }
    segment_gap(p, at[0], at[1]).min(segment_gap(p, at[1], at[2])).min(segment_gap(p, at[2], at[0]))
}

fn piece(points: &[V3], vertex: usize, normal: V3, index: usize) -> Node {
    Node {
        at: drop_axis(points[vertex], normal),
        vertex,
        opposite: Side::Edge(2 * index),
        prev: 0,
        next: index + 1,
        quality: BLOCKED,
    }
}

/// A side seen from one of its ends. `edge` is the node it starts at
#[derive(Clone, Copy)]
struct Spoke {
    angle: f64,
    rank: i64,
    edge: usize,
    arrives: bool,
}

fn uncross(before: &[Node], visits: &[usize], nodes: &mut [Node]) {
    let hub = before[visits[0]];
    let mut spokes = vec![];
    for &v in visits {
        for (edge, arrives) in [(before[v].prev, true), (v, false)] {
            let far = if arrives { before[edge] } else { before[before[v].next] };
            let d = far.at.minus(hub.at);
            let rank = if hub.vertex < far.vertex { edge as i64 } else { -(edge as i64) };
            spokes.push(Spoke { angle: atan2(d.y, d.x), rank, edge, arrives });
        }
    }
    spokes.sort_by(|a, b| {
        if a.angle < b.angle {
            Ordering::Less
        } else if a.angle > b.angle {
            Ordering::Greater
        } else {
            a.rank.cmp(&b.rank)
        }
    });
    let mut open: Vec<(usize, bool)> = vec![];
    for s in spokes {
        if !open.is_empty() && open[open.len() - 1].1 != s.arrives {
            let top = open[open.len() - 1];
            open.truncate(open.len() - 1);
            if s.arrives {
                nodes[s.edge].next = top.0;
            } else {
                nodes[top.0].next = s.edge;
            }
        } else {
            open.push((s.edge, s.arrives));
        }
    }
}

fn facing_up(nodes: &[Node]) -> Vec<bool> {
    let mut loop_of = vec![0; nodes.len()];
    let mut loops: Vec<(f64, V2)> = vec![];
    for i in 0..nodes.len() {
        if loop_of[i] != 0 {
            continue;
        }
        let mut area = 0.0;
        let mut longest = -1.0;
        let mut middle = nodes[i].at;
        let mut j = i;
        loop {
            loop_of[j] = loops.len() + 1;
            let a = nodes[j].at;
            j = nodes[j].next;
            let b = nodes[j].at;
            area += a.minus(nodes[i].at).cross(b.minus(nodes[i].at));
            if b.minus(a).len() > longest {
                longest = b.minus(a).len();
                middle = a.plus(b).times(0.5);
            }
            if j == i {
                break;
            }
        }
        loops.push((area, middle));
    }
    let edges = BoxTree::new(nodes.iter().map(|n| line_box(n.at, nodes[n.next].at)).collect());
    let mut stack = vec![];
    let mut near = vec![];
    let mut up = vec![];
    for l in 0..loops.len() {
        let p = loops[l].1;
        let mut around: HashSet<usize> = HashSet::new();
        let mut depth = 0i64;
        edges.neighbors(&line_box(p, v2(2.0 * REACH, p.y)).grown(SPECK), &mut stack, &mut near);
        for &i in &near {
            let a = nodes[i].at;
            let b = nodes[nodes[i].next].at;
            let k = loop_of[i] - 1;
            if k == l || (a.y > p.y) == (b.y > p.y) || p.x >= a.x + (b.x - a.x) * (p.y - a.y) / (b.y - a.y) {
                continue;
            }
            let way = if loops[k].0 > 0.0 { 1 } else { -1 };
            if around.insert(k) {
                depth += way;
            } else {
                around.remove(&k);
                depth -= way;
            }
        }
        up.push(if loops[l].0 >= 0.0 { depth >= 0 } else { depth > 0 });
    }
    loop_of.iter().map(|&l| up[l - 1]).collect()
}

fn resolve(moved: &HashMap<usize, usize>, h: usize) -> usize {
    let mut k = h;
    while let Some(&next) = moved.get(&k) {
        k = next;
    }
    k
}

fn place_of(sorted: &[usize], x: usize) -> usize {
    let mut low = 0;
    let mut high = sorted.len();
    while low < high {
        let middle = (low + high) / 2;
        if sorted[middle] < x {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    low
}
