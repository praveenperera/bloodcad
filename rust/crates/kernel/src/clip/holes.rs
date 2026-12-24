//! Which outline a hole belongs to, and which corners lie in a place

use super::ears::{farthest_left, unit_way};
use super::{Clipper, FLAT};
use crate::bounds::Bounds;
use crate::budget::{Limit, step};
use crate::region::{line_box, segment_gap};
use crate::tolerance::SPECK;
use crate::tree::BoxTree;
use crate::vector::{V2, v3};

/// All loops of a clipper, to find the corners in a place without walking around the loops
///
/// Bridges only change what follows at both of their ends. So those corners are kept in a list of
/// their own
#[derive(Debug, Default)]
pub(super) struct LoopIndex {
    /// The boxes of the edges from each corner to the next one, and the numbers of these corners.
    /// The clipper can hold corners of loops that are left out
    tree: BoxTree,
    corners: Vec<usize>,
    /// The loop of a corner by its number
    loop_of: Vec<usize>,
    /// The outline that a loop is or became part of
    home: Vec<Option<usize>>,
    /// Where the edge of a corner is
    place: Vec<EdgePlace>,
    /// Corners at the ends of the first bridges with their own tree, and those of the newest
    /// bridges
    bridged: Vec<usize>,
    bridge_tree: BoxTree,
    newest: Vec<usize>,
    stack: Vec<u32>,
}

/// Where a `LoopIndex` finds the edge behind a corner
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EdgePlace {
    Outline,
    Bridge,
    Newest,
}

/// Corners of new bridges move to the tree when there are this many, and an eighth of those in the
/// tree
const NEWEST: usize = 256;

impl Clipper {
    /// The box of the edge that leaves a corner
    fn edge_box(&self, i: usize) -> Bounds {
        let (a, b) = self.edge(i);
        line_box(a, b)
    }

    /// Whether a box lies on one side of the line from a corner, and not close to it
    fn stays_beside(&self, i: usize, around: Bounds) -> bool {
        let (a, b) = self.edge(i);
        if (b - a).len() <= FLAT {
            return false;
        }
        let way = unit_way(a, b);
        farthest_left(way, a, around) < -2.0 * SPECK
            || farthest_left(way * -1.0, a, around) < -2.0 * SPECK
    }
}

impl LoopIndex {
    /// For loops that are short enough to walk around
    pub(super) fn none() -> Self {
        Self::default()
    }

    pub(super) fn is_used(&self) -> bool {
        !self.loop_of.is_empty()
    }

    pub(super) fn new(c: &Clipper) -> Self {
        let mut loop_of = vec![0; c.nodes.len()];
        let mut corners = Vec::new();
        let mut boxes = Vec::new();
        for (l, &head) in c.loops.iter().enumerate() {
            for i in c.walk(head) {
                loop_of[i] = l;
                corners.push(i);
                boxes.push(c.edge_box(i));
            }
        }
        Self {
            tree: BoxTree::new(boxes),
            corners,
            loop_of,
            home: vec![None; c.loops.len()],
            place: vec![EdgePlace::Outline; c.nodes.len()],
            ..Self::default()
        }
    }

    /// The outline that the loop of a corner is or became part of
    fn home_at(&self, corner: usize) -> Option<usize> {
        self.home[self.loop_of[corner]]
    }

    /// Every corner of an outline whose edge touches the box. Without an index, all corners
    pub(super) fn near(
        &mut self,
        c: &Clipper,
        head: usize,
        around: Bounds,
        found: &mut Vec<usize>,
    ) {
        found.clear();
        if !self.is_used() {
            found.extend(c.walk(head));
            return;
        }
        self.touching(c, around, found);
        found.retain(|&i| self.home_at(i) == Some(head));
    }

    /// Every corner of all loops whose edge touches the box, once each
    fn touching(&mut self, c: &Clipper, around: Bounds, found: &mut Vec<usize>) {
        let mut old = Vec::new();
        self.tree.collect(around, &mut self.stack, &mut old);
        // a bridge changes the edges behind its ends, so a tree can hold older ones
        found.extend(
            old.iter()
                .map(|&k| self.corners[k as usize])
                .filter(|&i| self.place[i] == EdgePlace::Outline),
        );
        old.clear();
        self.bridge_tree.collect(around, &mut self.stack, &mut old);
        found.extend(
            old.iter()
                .map(|&k| self.bridged[k as usize])
                .filter(|&i| self.place[i] == EdgePlace::Bridge),
        );
        found.extend(
            self.newest
                .iter()
                .copied()
                .filter(|&i| c.edge_box(i).touches(around)),
        );
    }

    /// The outlines around a point. An outline goes around it if it passes an odd number of times
    /// to the right of it
    fn outlines_around(&mut self, c: &Clipper, p: V2) -> Vec<usize> {
        let mut found = Vec::new();
        self.touching(
            c,
            Bounds {
                low: v3(p.x, p.y, 0.0),
                high: v3(f64::INFINITY, p.y, 0.0),
            },
            &mut found,
        );
        let mut around: Vec<usize> = Vec::new();
        for i in found.into_iter().filter(|&i| c.passes_right(i, p)) {
            let Some(head) = self.home_at(i) else {
                continue;
            };
            if let Some(at) = around.iter().position(|&h| h == head) {
                around.remove(at);
            } else {
                around.push(head);
            }
        }
        around
    }

    /// Finds the same outline as `Clipper::home_of`
    ///
    /// An outline that stays away from the hole goes around all of its corners or around none. So a
    /// single corner tells, and only the outlines that come close to the hole need a look from each
    /// corner
    pub(super) fn home_of(
        &mut self,
        c: &Clipper,
        hole: usize,
        outer: &[usize],
    ) -> Result<Option<usize>, Limit> {
        let corners: Vec<usize> = c.walk(hole).collect();
        let around = corners
            .iter()
            .fold(Bounds::NONE, |b, &i| b.join(c.edge_box(i)));
        let mut all = Vec::new();
        self.touching(c, around.grown(2.0 * SPECK), &mut all);
        // the lines that come close, with their outlines
        let mut near = Vec::new();
        let mut close = Vec::new();
        for i in all {
            step(1 + close.len())?;
            let Some(head) = self.home_at(i) else {
                continue;
            };
            if c.stays_beside(i, around) {
                continue;
            }
            near.push((i, head));
            if !close.contains(&head) {
                close.push(head);
            }
        }
        let far = self
            .outlines_around(c, c.nodes[hole].at)
            .into_iter()
            .filter(|h| !close.contains(h));
        let mut homes: Vec<(f64, usize)> = far.map(|h| (0.0, h)).collect();
        let mut out = vec![0f64; close.len()];
        if !close.is_empty() {
            for &i in &corners {
                let p = c.nodes[i].at;
                let inside_of = self.outlines_around(c, p);
                step((1 + close.len()) * (1 + near.len()))?;
                for (out, home) in out.iter_mut().zip(&close) {
                    if *out > SPECK || inside_of.contains(home) {
                        continue;
                    }
                    let edges = near
                        .iter()
                        .filter(|(_, head)| head == home)
                        .map(|&(e, _)| c.edge(e));
                    *out = out.max(
                        edges.fold(f64::INFINITY, |gap, (a, b)| gap.min(segment_gap(p, a, b))),
                    );
                }
            }
        }
        let fits = out.into_iter().zip(close).filter(|&(out, _)| out <= SPECK);
        homes.extend(fits.map(|(out, home)| (if out <= FLAT { 0.0 } else { out }, home)));
        let least = homes.iter().fold(f64::INFINITY, |least, h| least.min(h.0));
        let best: Vec<usize> = homes
            .into_iter()
            .filter(|h| h.0 == least)
            .map(|h| h.1)
            .collect();
        if best.len() < 2 {
            return Ok(best.first().copied());
        }
        // of several, the first of the smallest
        let mut home = None;
        let mut smallest = f64::INFINITY;
        for &head in outer.iter().filter(|h| best.contains(h)) {
            let area = c.area(head);
            if area < smallest {
                smallest = area;
                home = Some(head);
            }
        }
        Ok(home)
    }

    /// Notes that a hole is now part of an outline, through a bridge between two corners
    ///
    /// The two newest corners of the clipper are the copies of `corner` and `hole`
    pub(super) fn absorb(&mut self, c: &Clipper, head: usize, corner: usize, hole: usize) {
        if !self.is_used() {
            return;
        }
        let of_hole = self.loop_of[hole];
        self.home[of_hole] = Some(head);
        self.loop_of.extend([self.loop_of[corner], of_hole]);
        self.place.extend([EdgePlace::Outline; 2]);
        for i in [corner, hole, c.nodes.len() - 2, c.nodes.len() - 1] {
            if self.place[i] != EdgePlace::Newest {
                self.newest.push(i);
            }
            self.place[i] = EdgePlace::Newest;
        }
        if self.newest.len() < NEWEST || self.newest.len() < self.bridged.len() / 8 {
            return;
        }
        self.bridged.retain(|&i| self.place[i] == EdgePlace::Bridge);
        for &i in &self.newest {
            self.place[i] = EdgePlace::Bridge;
        }
        self.bridged.append(&mut self.newest);
        self.bridge_tree = BoxTree::new(self.bridged.iter().map(|&i| c.edge_box(i)).collect());
    }

    /// Notes that a loop is an outline of its own
    pub(super) fn stand(&mut self, head: usize) {
        if self.is_used() {
            let own = self.loop_of[head];
            self.home[own] = Some(head);
        }
    }
}
