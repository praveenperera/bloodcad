//! A search tree over boxes

use crate::bounds::Bounds;
use crate::budget::{Limit, step};
use crate::vector::V3;

/// `Leaf` covers `order[first..first + count]`. The left child of a branch is the next node
#[derive(Clone, Copy, Debug)]
pub(crate) enum TreeKind {
    Leaf { first: u32, count: u32 },
    Branch { right: u32 },
}

impl TreeKind {
    /// The places in `order` that a leaf covers
    #[inline]
    pub(crate) fn leaf(first: u32, count: u32) -> std::ops::Range<usize> {
        first as usize..(first + count) as usize
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct TreeNode {
    pub(crate) bounds: Bounds,
    pub(crate) kind: TreeKind,
}

/// A bounding box tree over numbered boxes
#[derive(Clone, Debug, Default)]
pub(crate) struct BoxTree {
    pub(crate) boxes: Vec<Bounds>,
    pub(crate) order: Vec<u32>,
    pub(crate) nodes: Vec<TreeNode>,
}

const LEAF: usize = 4;

/// A search for a few boxes gives up after so many nodes for each box that it may find. With 4,
/// many rows of a thread with thin facets gave up for nothing
pub(crate) const STEPS_PER_BOX: usize = 16;

/// Where the row between `first` and `end` goes on to the next cell of the largest size that it
/// spans
fn turn_of(keyed: &[(u64, u32)], first: usize, end: usize) -> usize {
    let (low, high) = (keyed[first].0, keyed[end - 1].0);
    if low == high {
        return first + (end - first) / 2;
    }
    let bit = 1u64 << (low ^ high).ilog2();
    first + keyed[first..end].partition_point(|k| k.0 & bit == 0)
}

impl BoxTree {
    /// Puts the boxes in the order of a curve that fills space and stays close to where it was, and
    /// then parts that row again and again where the curve goes on to the next large cell. This
    /// needs a single sort, and boxes that lie apart come into different nodes
    pub(crate) fn new(boxes: Vec<Bounds>) -> Self {
        let n = boxes.len();
        let Some(first) = boxes.first() else {
            return Self::default();
        };
        let none = Bounds::point(first.center());
        let middle = boxes.iter().fold(none, |b, x| b.with(x.center()));
        let size = middle.size();
        // one step for all axes, so that a cell of the curve is a cube
        let longest = size.x.max(size.y).max(size.z);
        let steps = if longest > 0.0 {
            2_097_151.0 / longest
        } else {
            0.0
        };
        let mut keyed: Vec<(u64, u32)> = (0u32..)
            .zip(&boxes)
            .map(|(i, b)| (curve_place(b.center(), middle.low, steps), i))
            .collect();
        // equal places keep the order of their numbers, which differ
        keyed.sort_unstable();
        let mut tree = Self {
            boxes,
            order: keyed.iter().map(|k| k.1).collect(),
            nodes: Vec::with_capacity(n),
        };
        tree.split(&keyed, 0, n);
        tree
    }

    /// Adds the node over a piece of the row, and the nodes below it. Returns its box
    fn split(&mut self, keyed: &[(u64, u32)], first: usize, end: usize) -> Bounds {
        let at = self.nodes.len();
        let count = end - first;
        if count <= LEAF {
            let bounds = self.order[first..end]
                .iter()
                .fold(Bounds::NONE, |b, &i| b.join(self.boxes[i as usize]));
            self.nodes.push(TreeNode {
                bounds,
                kind: TreeKind::Leaf {
                    first: first as u32,
                    count: count as u32,
                },
            });
            return bounds;
        }
        self.nodes.push(TreeNode {
            bounds: Bounds::NONE,
            kind: TreeKind::Branch { right: 0 },
        });
        let middle = turn_of(keyed, first, end);
        let left = self.split(keyed, first, middle);
        let right = self.nodes.len() as u32;
        let bounds = left.join(self.split(keyed, middle, end));
        self.nodes[at] = TreeNode {
            bounds,
            kind: TreeKind::Branch { right },
        };
        bounds
    }

    /// Adds the number of every box that meets `probe` to `found`
    #[inline]
    pub(crate) fn collect(&self, probe: Bounds, stack: &mut Vec<u32>, found: &mut Vec<u32>) {
        self.collect_unless(probe, |_| false, stack, found);
    }

    /// The same without the boxes below the nodes for which `skips` is true
    pub(crate) fn collect_unless(
        &self,
        probe: Bounds,
        skips: impl Fn(usize) -> bool,
        stack: &mut Vec<u32>,
        found: &mut Vec<u32>,
    ) {
        if self.nodes.is_empty() {
            return;
        }
        stack.clear();
        stack.push(0);
        while let Some(i) = stack.pop() {
            let node = self.nodes[i as usize];
            if !node.bounds.touches(probe) || skips(i as usize) {
                continue;
            }
            match node.kind {
                TreeKind::Leaf { first, count } => {
                    let row = &self.order[TreeKind::leaf(first, count)];
                    found.extend(
                        row.iter()
                            .filter(|&&id| self.boxes[id as usize].touches(probe)),
                    );
                }
                TreeKind::Branch { right } => stack.extend([right, i + 1]),
            }
        }
    }

    /// The same as `collect` as long as there are at most `most` boxes and the way to them is
    /// short, in place of what `found` held. Otherwise false, with only some in `found`
    ///
    /// A probe around things that lie far apart meets much of the tree, and then it is faster to
    /// ask for each on its own
    pub(crate) fn collect_few(
        &self,
        probe: Bounds,
        most: usize,
        stack: &mut Vec<u32>,
        found: &mut Vec<u32>,
    ) -> bool {
        let mut steps = STEPS_PER_BOX * most;
        found.clear();
        stack.clear();
        if !self.nodes.is_empty() {
            stack.push(0);
        }
        while let Some(i) = stack.pop() {
            if steps == 0 {
                return false;
            }
            steps -= 1;
            let node = self.nodes[i as usize];
            if !node.bounds.touches(probe) {
                continue;
            }
            match node.kind {
                TreeKind::Leaf { first, count } => {
                    let row = &self.order[TreeKind::leaf(first, count)];
                    found.extend(
                        row.iter()
                            .filter(|&&id| self.boxes[id as usize].touches(probe)),
                    );
                    if found.len() > most {
                        return false;
                    }
                }
                TreeKind::Branch { right } => stack.extend([right, i + 1]),
            }
        }
        true
    }

    /// The numbers of all boxes that meet `probe`, in order, in place of what `found` held
    pub(crate) fn neighbors(&self, probe: Bounds, stack: &mut Vec<u32>, found: &mut Vec<u32>) {
        found.clear();
        self.collect(probe, stack, found);
        found.sort_unstable();
    }

    /// Whether `holds` is true for any two boxes that meet. Asks about each pair once at most
    ///
    /// Goes down the tree with two nodes at a time, so neighbors are found together
    pub(crate) fn any_meeting(
        &self,
        holds: impl FnMut(usize, usize) -> Result<bool, Limit>,
    ) -> Result<bool, Limit> {
        self.any_meeting_unless(|_, _| false, holds)
    }

    /// The same without the pairs from two nodes for which `skips` is true. Both can be the same
    /// node
    pub(crate) fn any_meeting_unless(
        &self,
        mut skips: impl FnMut(usize, usize) -> bool,
        mut holds: impl FnMut(usize, usize) -> Result<bool, Limit>,
    ) -> Result<bool, Limit> {
        if self.nodes.is_empty() {
            return Ok(false);
        }
        let mut work: Vec<(u32, u32)> = vec![(0, 0)];
        while let Some((i, j)) = work.pop() {
            step(1)?;
            let (a, b) = (self.nodes[i as usize], self.nodes[j as usize]);
            if i != j && !a.bounds.touches(b.bounds) || skips(i as usize, j as usize) {
                continue;
            }
            match (a.kind, b.kind) {
                (
                    TreeKind::Leaf { first, count },
                    TreeKind::Leaf {
                        first: other,
                        count: others,
                    },
                ) => {
                    for x in first..first + count {
                        let own = self.order[x as usize] as usize;
                        let bounds = self.boxes[own];
                        if !bounds.touches(b.bounds) {
                            continue;
                        }
                        for y in (if i == j { x + 1 } else { other })..other + others {
                            let id = self.order[y as usize] as usize;
                            if bounds.touches(self.boxes[id]) && holds(own, id)? {
                                return Ok(true);
                            }
                        }
                    }
                }
                (TreeKind::Branch { right }, TreeKind::Branch { right: far }) => {
                    if i == j {
                        work.extend([(right, right), (i + 1, right), (i + 1, i + 1)]);
                    } else if a.bounds.size().len() >= b.bounds.size().len() {
                        work.extend([(right, j), (i + 1, j)]);
                    } else {
                        work.extend([(i, far), (i, j + 1)]);
                    }
                }
                (TreeKind::Branch { right }, TreeKind::Leaf { .. }) => {
                    work.extend([(right, j), (i + 1, j)])
                }
                (TreeKind::Leaf { .. }, TreeKind::Branch { right }) => {
                    work.extend([(i, right), (i, j + 1)])
                }
            }
        }
        Ok(false)
    }
}

/// Where a place lies along a curve that fills space
fn curve_place(p: V3, low: V3, steps: f64) -> u64 {
    let c = (p - low) * steps;
    every_third_bit(c.x) << 2 | every_third_bit(c.y) << 1 | every_third_bit(c.z)
}

/// Spreads the 21 lowest bits of a whole number, with two empty bits after each one
pub(crate) fn every_third_bit(x: f64) -> u64 {
    let mut b = x as u64;
    b = (b | b << 32) & 0x001f_0000_0000_ffff;
    b = (b | b << 16) & 0x001f_0000_ff00_00ff;
    b = (b | b << 8) & 0x100f_00f0_0f00_f00f;
    b = (b | b << 4) & 0x10c3_0c30_c30c_30c3;
    (b | b << 2) & 0x1249_2492_4924_9249
}

/// A whole number that grows with x, as those sort faster than positions
pub(crate) fn rank_of(x: f64) -> u64 {
    // adding 0 makes one zero of both
    let bits = (x + 0.0).to_bits();
    if bits >> 63 == 1 {
        !bits
    } else {
        bits | 1 << 63
    }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
