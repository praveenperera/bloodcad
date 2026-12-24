//! `cad/clip_holes.blood`

use crate::bounds::Bounds;
use crate::clip::{Clipper, FLAT};
use crate::clip_ears::{farthest_left, line_box, unit_way};
use crate::math::{V2, v3};
use crate::region::segment_gap;
use crate::tolerance::SPECK;
use crate::tree::BoxTree;

/// Where a `LoopIndex` finds the edge behind a corner
#[derive(Clone, Copy, PartialEq, Eq)]
enum EdgePlace {
    Outline,
    Bridge,
    Newest,
}

/// Corners of new bridges move to the tree when there are this many, and an eighth of those in the tree
const NEWEST: usize = 256;

/// All loops of a clipper, to find the corners in a place without walking around the loops
pub struct LoopIndex {
    tree: BoxTree,
    corners: Vec<usize>,
    loop_of: Vec<usize>,
    home: Vec<Option<usize>>,
    place: Vec<EdgePlace>,
    bridged: Vec<usize>,
    bridge_tree: BoxTree,
    newest: Vec<usize>,
    stack: Vec<usize>,
}

impl Clipper {
    fn edge_box(&self, i: usize) -> Bounds {
        line_box(self.nodes[i].at, self.nodes[self.nodes[i].next].at)
    }

    fn stays_beside(&self, i: usize, room: &Bounds) -> bool {
        let (a, b) = (self.nodes[i].at, self.nodes[self.nodes[i].next].at);
        let has_length = b.minus(a).len() > FLAT;
        if !has_length {
            return false;
        }
        let way = unit_way(a, b);
        farthest_left(way, a, room) < -2.0 * SPECK || farthest_left(way.times(-1.0), a, room) < -2.0 * SPECK
    }

    /// Whether the edge from a corner passes to the right of a point
    pub fn passes_right(&self, i: usize, p: V2) -> bool {
        let (a, b) = (self.nodes[i].at, self.nodes[self.nodes[i].next].at);
        (a.y > p.y) != (b.y > p.y) && p.x < a.x + (b.x - a.x) * (p.y - a.y) / (b.y - a.y)
    }
}

impl LoopIndex {
    pub fn none() -> LoopIndex {
        LoopIndex {
            tree: BoxTree::new(vec![]),
            corners: vec![],
            loop_of: vec![],
            home: vec![],
            place: vec![],
            bridged: vec![],
            bridge_tree: BoxTree::new(vec![]),
            newest: vec![],
            stack: vec![],
        }
    }

    pub fn is_used(&self) -> bool {
        !self.loop_of.is_empty()
    }

    pub fn new(c: &Clipper) -> LoopIndex {
        let mut loop_of = vec![0; c.nodes.len()];
        let mut corners = vec![];
        let mut boxes = vec![];
        for l in 0..c.loops.len() {
            let mut i = c.loops[l];
            loop {
                loop_of[i] = l;
                corners.push(i);
                boxes.push(c.edge_box(i));
                i = c.nodes[i].next;
                if i == c.loops[l] {
                    break;
                }
            }
        }
        LoopIndex {
            tree: BoxTree::new(boxes),
            corners,
            loop_of,
            home: vec![None; c.loops.len()],
            place: vec![EdgePlace::Outline; c.nodes.len()],
            bridged: vec![],
            bridge_tree: BoxTree::new(vec![]),
            newest: vec![],
            stack: vec![],
        }
    }

    /// Every corner of an outline whose edge touches the box. Without an index, all corners
    pub fn near(&mut self, c: &Clipper, head: usize, room: &Bounds, found: &mut Vec<usize>) {
        found.clear();
        if !self.is_used() {
            let mut i = head;
            loop {
                found.push(i);
                i = c.nodes[i].next;
                if i == head {
                    return;
                }
            }
        }
        let mut all = vec![];
        self.touching(c, room, &mut all);
        for i in all {
            if self.home[self.loop_of[i]] == Some(head) {
                found.push(i);
            }
        }
    }

    fn touching(&mut self, c: &Clipper, room: &Bounds, found: &mut Vec<usize>) {
        let mut old = vec![];
        self.tree.collect(room, &mut self.stack, &mut old);
        for &k in &old {
            if self.place[self.corners[k]] == EdgePlace::Outline {
                found.push(self.corners[k]);
            }
        }
        old.clear();
        self.bridge_tree.collect(room, &mut self.stack, &mut old);
        for &k in &old {
            if self.place[self.bridged[k]] == EdgePlace::Bridge {
                found.push(self.bridged[k]);
            }
        }
        for &i in &self.newest {
            if c.edge_box(i).touches(room) {
                found.push(i);
            }
        }
    }

    fn outlines_around(&mut self, c: &Clipper, p: V2) -> Vec<usize> {
        let mut found = vec![];
        let right = Bounds { low: v3(p.x, p.y, 0.0), high: v3(f64::INFINITY, p.y, 0.0) };
        self.touching(c, &right, &mut found);
        let mut around: Vec<usize> = vec![];
        for i in found {
            if !c.passes_right(i, p) {
                continue;
            }
            let Some(head) = self.home[self.loop_of[i]] else { continue };
            if around.contains(&head) {
                around = around.iter().copied().filter(|&h| h != head).collect();
            } else {
                around.push(head);
            }
        }
        around
    }

    /// Finds the same outline as `Clipper::home_of`
    pub fn home_of(&mut self, c: &Clipper, hole: usize, outer: &[usize]) -> Option<usize> {
        let mut corners = vec![];
        let mut room = Bounds::none();
        let mut i = hole;
        loop {
            corners.push(i);
            room = room.join(c.edge_box(i));
            i = c.nodes[i].next;
            if i == hole {
                break;
            }
        }
        let mut all = vec![];
        self.touching(c, &room.grown(2.0 * SPECK), &mut all);
        let mut near: Vec<(usize, usize)> = vec![];
        let mut close: Vec<usize> = vec![];
        for i in all {
            let Some(head) = self.home[self.loop_of[i]] else { continue };
            if c.stays_beside(i, &room) {
                continue;
            }
            near.push((i, head));
            if !close.contains(&head) {
                close.push(head);
            }
        }
        let mut homes: Vec<(f64, usize)> = self
            .outlines_around(c, c.nodes[hole].at)
            .into_iter()
            .filter(|h| !close.contains(h))
            .map(|h| (0.0, h))
            .collect();
        let mut out = vec![0.0f64; close.len()];
        if !close.is_empty() {
            for i in corners {
                let p = c.nodes[i].at;
                let around = self.outlines_around(c, p);
                for k in 0..close.len() {
                    if out[k] > SPECK || around.contains(&close[k]) {
                        continue;
                    }
                    let mut gap = f64::INFINITY;
                    for &(e, head) in &near {
                        if head == close[k] {
                            gap = gap.min(segment_gap(p, c.nodes[e].at, c.nodes[c.nodes[e].next].at));
                        }
                    }
                    out[k] = out[k].max(gap);
                }
            }
        }
        for k in 0..close.len() {
            if out[k] <= SPECK {
                homes.push((if out[k] <= FLAT { 0.0 } else { out[k] }, close[k]));
            }
        }
        let mut least = f64::INFINITY;
        for &(gap, _) in &homes {
            least = least.min(gap);
        }
        let best: Vec<usize> = homes.iter().filter(|h| h.0 == least).map(|h| h.1).collect();
        if best.is_empty() {
            return None;
        }
        if best.len() == 1 {
            return Some(best[0]);
        }
        let mut home = None;
        let mut smallest = f64::INFINITY;
        for &head in outer {
            if !best.contains(&head) {
                continue;
            }
            let area = c.area(head);
            if area < smallest {
                smallest = area;
                home = Some(head);
            }
        }
        home
    }

    /// Notes that a hole is now part of an outline, through a bridge between two corners
    pub fn absorb(&mut self, c: &Clipper, head: usize, corner: usize, hole: usize) {
        if !self.is_used() {
            return;
        }
        let gone = self.loop_of[hole];
        self.home[gone] = Some(head);
        self.loop_of.push(self.loop_of[corner]);
        self.loop_of.push(gone);
        self.place.push(EdgePlace::Outline);
        self.place.push(EdgePlace::Outline);
        for i in [corner, hole, c.nodes.len() - 2, c.nodes.len() - 1] {
            if self.place[i] != EdgePlace::Newest {
                self.newest.push(i);
            }
            self.place[i] = EdgePlace::Newest;
        }
        if self.newest.len() < NEWEST || self.newest.len() < self.bridged.len() / 8 {
            return;
        }
        let mut all: Vec<usize> =
            self.bridged.iter().copied().filter(|&i| self.place[i] == EdgePlace::Bridge).collect();
        for &i in &self.newest {
            self.place[i] = EdgePlace::Bridge;
            all.push(i);
        }
        self.newest.clear();
        self.bridge_tree = BoxTree::new(all.iter().map(|&i| c.edge_box(i)).collect());
        self.bridged = all;
    }

    /// Notes that a loop is an outline of its own
    pub fn stand(&mut self, head: usize) {
        if self.is_used() {
            let own = self.loop_of[head];
            self.home[own] = Some(head);
        }
    }
}
