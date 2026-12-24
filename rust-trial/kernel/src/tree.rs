//! `cad/tree.blood`

use crate::bounds::Bounds;
use std::cmp::Ordering;

#[derive(Clone, Copy)]
pub enum TreeKind {
    Leaf { first: usize, count: usize },
    Branch { right: usize },
}

#[derive(Clone, Copy)]
pub struct TreeNode {
    pub bounds: Bounds,
    pub kind: TreeKind,
}

/// A bounding box tree over numbered boxes
pub struct BoxTree {
    pub boxes: Vec<Bounds>,
    pub order: Vec<usize>,
    pub nodes: Vec<TreeNode>,
}

const LEAF: usize = 4;
const STEPS_PER_BOX: usize = 16;

/// Spreads the 21 lowest bits of a whole number, with two empty bits after each one
fn every_third_bit(x: f64) -> u64 {
    let mut b = x as u64;
    b = (b | b << 32) & 0x001f_0000_0000_ffff;
    b = (b | b << 16) & 0x001f_0000_ff00_00ff;
    b = (b | b << 8) & 0x100f_00f0_0f00_f00f;
    b = (b | b << 4) & 0x10c3_0c30_c30c_30c3;
    (b | b << 2) & 0x1249_2492_4924_9249
}

/// Orders by position and then by number, so equal positions keep a fixed order
pub fn by_key(a: (f64, usize), b: (f64, usize)) -> Ordering {
    if a.0 < b.0 {
        Ordering::Less
    } else if a.0 > b.0 {
        Ordering::Greater
    } else {
        a.1.cmp(&b.1)
    }
}

impl BoxTree {
    pub fn new(boxes: Vec<Bounds>) -> BoxTree {
        let n = boxes.len();
        if n == 0 {
            return BoxTree { boxes, order: vec![], nodes: vec![] };
        }
        let mut low = boxes[0].center();
        let mut high = low;
        for b in &boxes {
            let c = b.center();
            low = low.low(c);
            high = high.high(c);
        }
        let size = high.minus(low);
        let longest = size.x.max(size.y).max(size.z);
        let steps = if longest > 0.0 { 2_097_151.0 / longest } else { 0.0 };
        let mut keyed: Vec<(u64, usize)> = (0..n)
            .map(|i| {
                let c = boxes[i].center().minus(low).times(steps);
                (every_third_bit(c.x) << 2 | every_third_bit(c.y) << 1 | every_third_bit(c.z), i)
            })
            .collect();
        keyed.sort();
        let order = keyed.iter().map(|k| k.1).collect();
        let mut t = BoxTree { boxes, order, nodes: Vec::with_capacity(n) };
        t.split(0, n);
        t
    }

    fn split(&mut self, first: usize, end: usize) -> Bounds {
        let at = self.nodes.len();
        let mut bounds = self.boxes[self.order[first]];
        self.nodes.push(TreeNode { bounds, kind: TreeKind::Leaf { first, count: end - first } });
        if end - first <= LEAF {
            for i in first + 1..end {
                bounds = bounds.join(self.boxes[self.order[i]]);
            }
            self.nodes[at].bounds = bounds;
            return bounds;
        }
        let middle = first + (end - first) / 2;
        let left = self.split(first, middle);
        let right = self.nodes.len();
        bounds = left.join(self.split(middle, end));
        self.nodes[at] = TreeNode { bounds, kind: TreeKind::Branch { right } };
        bounds
    }

    /// Adds the number of every box that meets `probe` to `found`
    pub fn collect(&self, probe: &Bounds, stack: &mut Vec<usize>, found: &mut Vec<usize>) {
        self.collect_unless(probe, |_| false, stack, found);
    }

    /// The same in place of what `found` held, or `false` when that takes many steps or finds more than `most`
    pub fn collect_few(&self, probe: &Bounds, most: usize, stack: &mut Vec<usize>, found: &mut Vec<usize>) -> bool {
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
            let node = &self.nodes[i];
            if !node.bounds.touches(probe) {
                continue;
            }
            match node.kind {
                TreeKind::Leaf { first, count } => {
                    for k in first..first + count {
                        if self.boxes[self.order[k]].touches(probe) {
                            found.push(self.order[k]);
                        }
                    }
                    if found.len() > most {
                        return false;
                    }
                }
                TreeKind::Branch { right } => {
                    stack.push(right);
                    stack.push(i + 1);
                }
            }
        }
        true
    }

    /// The same without the boxes below the nodes for which `skips` is true
    pub fn collect_unless(
        &self,
        probe: &Bounds,
        skips: impl Fn(usize) -> bool,
        stack: &mut Vec<usize>,
        found: &mut Vec<usize>,
    ) {
        if self.nodes.is_empty() {
            return;
        }
        stack.clear();
        stack.push(0);
        while let Some(i) = stack.pop() {
            let node = &self.nodes[i];
            if !node.bounds.touches(probe) || skips(i) {
                continue;
            }
            match node.kind {
                TreeKind::Leaf { first, count } => {
                    for k in first..first + count {
                        let id = self.order[k];
                        if self.boxes[id].touches(probe) {
                            found.push(id);
                        }
                    }
                }
                TreeKind::Branch { right } => {
                    stack.push(right);
                    stack.push(i + 1);
                }
            }
        }
    }

    /// The numbers of all boxes that meet `probe`, in order, in place of what `found` held
    pub fn neighbors(&self, probe: &Bounds, stack: &mut Vec<usize>, found: &mut Vec<usize>) {
        found.clear();
        self.collect(probe, stack, found);
        found.sort();
    }

    /// Whether `holds` is true for any two boxes that meet, without the pairs from two nodes for which `skips` is true
    pub fn any_meeting_unless(
        &self,
        mut skips: impl FnMut(usize, usize) -> bool,
        mut holds: impl FnMut(usize, usize) -> bool,
    ) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let mut work = vec![(0usize, 0usize)];
        while let Some((i, j)) = work.pop() {
            let (a, b) = (&self.nodes[i], &self.nodes[j]);
            if i != j && !a.bounds.touches(&b.bounds) || skips(i, j) {
                continue;
            }
            match (a.kind, b.kind) {
                (TreeKind::Leaf { first, count }, TreeKind::Leaf { first: other, count: others }) => {
                    for x in first..first + count {
                        let own = self.order[x];
                        let bounds = &self.boxes[own];
                        if !bounds.touches(&b.bounds) {
                            continue;
                        }
                        for y in (if i == j { x + 1 } else { other })..other + others {
                            let id = self.order[y];
                            if bounds.touches(&self.boxes[id]) && holds(own, id) {
                                return true;
                            }
                        }
                    }
                }
                (TreeKind::Branch { right }, TreeKind::Branch { right: far }) => {
                    if i == j {
                        for next in [(right, right), (i + 1, right), (i + 1, i + 1)] {
                            work.push(next);
                        }
                    } else if a.bounds.size().len() >= b.bounds.size().len() {
                        work.push((right, j));
                        work.push((i + 1, j));
                    } else {
                        work.push((i, far));
                        work.push((i, j + 1));
                    }
                }
                (TreeKind::Branch { right }, TreeKind::Leaf { .. }) => {
                    work.push((right, j));
                    work.push((i + 1, j));
                }
                (TreeKind::Leaf { .. }, TreeKind::Branch { right }) => {
                    work.push((i, right));
                    work.push((i, j + 1));
                }
            }
        }
        false
    }
}
