//! Which corner of a polygon to cut off next

use super::{BLOCKED, FLAT, Node, left_of};
use crate::bounds::Bounds;
use crate::region::line_box;
use crate::tolerance::SPECK;
use crate::tree::{BoxTree, TreeKind};
use crate::vector::{V2, v2};

/// Most corners of a loop, or of all loops together, that are still looked through one by one. An
/// index only pays off above that
pub(crate) const SCANNED: usize = 200;

/// What a point means for cutting off a corner
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hindrance {
    None,
    Close,
    Blocks,
}

/// A corner `b` that could be cut off along the line from `a` to `d`
#[derive(Clone, Copy, Debug)]
pub(super) struct Ear {
    pub(super) a: V2,
    pub(super) b: V2,
    pub(super) d: V2,
}

/// What is known of a corner without looking at other points
#[derive(Clone, Copy, Debug)]
pub(super) enum Rating {
    Known(f64),
    Open(Ear),
}

/// The directions of the sides of an ear, from `a` to `b`, to `d` and back, with a length of 1
#[derive(Clone, Copy, Debug)]
pub(super) struct EarSides {
    one: V2,
    two: V2,
    cut: V2,
}

/// The direction from one point to another, which is not the same
pub(super) fn unit_way(a: V2, b: V2) -> V2 {
    let d = b - a;
    d * (1.0 / d.len())
}

/// How far a box reaches to the left of a line
pub(super) fn farthest_left(way: V2, from: V2, around: Bounds) -> f64 {
    let (x, y) = (-way.y, way.x);
    x * ((if x > 0.0 { around.high.x } else { around.low.x }) - from.x)
        + y * ((if y > 0.0 { around.high.y } else { around.low.y }) - from.y)
}

/// Whether the line between two points with these depths runs through the inside
pub(super) fn runs_inside(p: [f64; 3], q: [f64; 3]) -> bool {
    if (0..3).any(|i| p[i] <= 0.0 && q[i] <= 0.0) {
        return false;
    }
    let mut from = 0f64;
    let mut to = 1f64;
    for i in 0..3 {
        if p[i] < 0.0 {
            from = from.max(p[i] / (p[i] - q[i]));
        }
        if q[i] < 0.0 {
            to = to.min(p[i] / (p[i] - q[i]));
        }
    }
    from < to
}

impl Ear {
    pub(super) fn hindrance(self, p: V2) -> Hindrance {
        let Self { a, b, d } = self;
        if p == a || p == b || p == d {
            return Hindrance::None;
        }
        let gap = left_of(a, d, p);
        if gap > SPECK || left_of(a, b, p) <= FLAT || left_of(b, d, p) <= FLAT {
            return Hindrance::None;
        }
        // a point on the cut itself also blocks, it would leave a flat triangle behind
        if gap <= FLAT {
            Hindrance::Blocks
        } else {
            Hindrance::Close
        }
    }

    /// The quality of the triangle, where `is_close` tells that a point lies just beyond the cut
    pub(super) fn quality(self, is_close: bool) -> f64 {
        let Self { a, b, d } = self;
        let longest = (b - a).len().max((d - b).len()).max((d - a).len());
        let quality = (a - b).cross(d - b).abs() / (longest * longest);
        // such a point leaves a triangle that a file could not hold, so other ears go first
        if is_close { quality * 1e-9 } else { quality }
    }

    pub(super) fn sides(self) -> EarSides {
        EarSides {
            one: unit_way(self.a, self.b),
            two: unit_way(self.b, self.d),
            cut: unit_way(self.d, self.a),
        }
    }

    /// How far a point lies inside of each side
    #[inline]
    pub(super) fn depths(self, s: EarSides, p: V2) -> [f64; 3] {
        [
            s.one.cross(p - self.a) - FLAT,
            s.two.cross(p - self.b) - FLAT,
            s.cut.cross(p - self.d) - FLAT,
        ]
    }

    /// The box around all places that can hinder the ear
    ///
    /// Beyond the cut that is a strip as wide as a speck. It runs on past the ends of the cut, far
    /// if the ear is thin
    fn reach(self) -> Bounds {
        let Self { a, b, d } = self;
        let high = left_of(d, a, b);
        let more = (high + SPECK + FLAT) / high;
        line_box(b + (a - b) * more, b + (d - b) * more)
            .join(line_box(b, b))
            .grown(FLAT)
    }

    /// Whether nothing in a box can hinder the ear, apart from the box around it
    fn misses(self, s: EarSides, around: Bounds) -> bool {
        farthest_left(s.cut, self.d, around) < -(SPECK + FLAT)
            || farthest_left(s.one, self.a, around) <= 0.0
            || farthest_left(s.two, self.b, around) <= 0.0
    }
}

/// The corners of one long loop with the lines to the next ones, to find those near an ear and the
/// best ear without looking at all of them
///
/// Corners keep their `place` in the loop as others are cut off. The boxes of the tree follow the
/// lines
#[derive(Debug, Default)]
pub(super) struct EarIndex {
    tree: BoxTree,
    /// The branch above every node of the tree
    above: Vec<usize>,
    /// The leaf that holds the corner at a place
    leaf: Vec<usize>,
    /// How many corners are left below every node of the tree
    left: Vec<u32>,
    /// The place of a corner by its number in the clipper, and back
    place: Vec<usize>,
    corner: Vec<usize>,
    points: Vec<V2>,
    /// Where the line from the corner at a place ends
    ends: Vec<V2>,
    quality: Vec<f64>,
    /// The first place with the best quality below every node of a binary tree. The places
    /// themselves start at `base`
    best: Vec<usize>,
    base: usize,
    stack: Vec<usize>,
}

/// The quality of a place without a corner, which is worse than that of any corner
const CUT_OFF: f64 = -2.0;

/// The corners in a leaf of the tree
fn row(first: u32, count: u32) -> std::ops::Range<usize> {
    first as usize..(first + count) as usize
}

impl EarIndex {
    /// For a loop that is short enough to look through
    pub(super) fn none() -> Self {
        Self::default()
    }

    pub(super) fn is_used(&self) -> bool {
        self.base > 0
    }

    pub(super) fn new(nodes: &[Node], head: usize) -> Self {
        let mut corner = Vec::new();
        let mut place = vec![0; nodes.len()];
        let mut points = Vec::new();
        let mut ends = Vec::new();
        let mut boxes = Vec::new();
        let mut i = head;
        loop {
            place[i] = corner.len();
            corner.push(i);
            let p = nodes[i].at;
            i = nodes[i].next;
            points.push(p);
            ends.push(nodes[i].at);
            boxes.push(line_box(p, nodes[i].at));
            if i == head {
                break;
            }
        }
        let n = corner.len();
        let tree = BoxTree::new(boxes);
        let mut above = vec![0; tree.nodes.len()];
        let mut leaf = vec![0; n];
        for (t, node) in tree.nodes.iter().enumerate() {
            match node.kind {
                TreeKind::Leaf { first, count } => {
                    for &at in &tree.order[row(first, count)] {
                        leaf[at as usize] = t;
                    }
                }
                TreeKind::Branch { right } => {
                    above[t + 1] = t;
                    above[right as usize] = t;
                }
            }
        }
        let base = n.next_power_of_two();
        let mut best: Vec<usize> = (0..2 * base).map(|k| k.saturating_sub(base)).collect();
        for k in (1..base).rev() {
            best[k] = best[2 * k];
        }
        let mut left = vec![0; tree.nodes.len()];
        for &start in &leaf {
            let mut t = start;
            loop {
                left[t] += 1;
                if t == 0 {
                    break;
                }
                t = above[t];
            }
        }
        let quality = (0..base)
            .map(|k| if k < n { BLOCKED } else { CUT_OFF })
            .collect();
        Self {
            tree,
            above,
            leaf,
            left,
            place,
            corner,
            points,
            ends,
            quality,
            best,
            base,
            stack: Vec::new(),
        }
    }

    /// Fits the boxes above a place to the lines that are left
    fn fit(&mut self, place: usize) {
        let mut t = self.leaf[place];
        loop {
            let mut around = Bounds::NONE;
            match self.tree.nodes[t].kind {
                TreeKind::Leaf { first, count } => {
                    for &i in &self.tree.order[row(first, count)] {
                        let i = i as usize;
                        if self.quality[i] != CUT_OFF {
                            around = around.join(line_box(self.points[i], self.ends[i]));
                        }
                    }
                }
                TreeKind::Branch { right } => {
                    for side in [t + 1, right as usize] {
                        if self.left[side] > 0 {
                            around = around.join(self.tree.nodes[side].bounds);
                        }
                    }
                }
            }
            let old = self.tree.nodes[t].bounds;
            self.tree.nodes[t].bounds = around;
            let flat = |b: Bounds| (v2(b.low.x, b.low.y), v2(b.high.x, b.high.y));
            // the branches above only see the box, and whether there is one
            if t == 0 || flat(old) == flat(around) && self.left[t] > 0 {
                break;
            }
            t = self.above[t];
        }
    }

    /// Notes how good a corner is
    pub(super) fn rate(&mut self, corner: usize, quality: f64) {
        let place = self.place[corner];
        self.quality[place] = quality;
        let mut k = (self.base + place) / 2;
        while k > 0 {
            let (one, two) = (self.best[2 * k], self.best[2 * k + 1]);
            let better = if self.quality[two] > self.quality[one] {
                two
            } else {
                one
            };
            // the branches above only see the best corner
            if better == self.best[k] && better != place {
                break;
            }
            self.best[k] = better;
            k /= 2;
        }
    }

    /// Forgets a corner that is cut off. The line from the corner before it now ends at `to`
    pub(super) fn remove(&mut self, corner: usize, before: usize, to: V2) {
        let place = self.place[corner];
        self.rate(corner, CUT_OFF);
        let mut t = self.leaf[place];
        loop {
            self.left[t] -= 1;
            if t == 0 {
                break;
            }
            t = self.above[t];
        }
        let before = self.place[before];
        self.ends[before] = to;
        self.fit(place);
        self.fit(before);
    }

    /// The best corner, and the first one from `head` on if several are as good
    pub(super) fn best_from(&self, head: usize) -> usize {
        let start = self.place[head];
        let mut found = start;
        let mut offer = |k: usize| {
            if self.quality[self.best[k]] > self.quality[found] {
                found = self.best[k];
            }
        };
        // from the start to the end, and then the places before it
        for (first, end) in [(start, self.base), (0, start)] {
            let mut low = first + self.base;
            let mut high = end + self.base;
            let mut late = Vec::new();
            while low < high {
                if low % 2 == 1 {
                    offer(low);
                    low += 1;
                }
                if high % 2 == 1 {
                    high -= 1;
                    late.push(high);
                }
                low /= 2;
                high /= 2;
            }
            late.into_iter().rev().for_each(&mut offer);
        }
        self.corner[found]
    }

    /// How good an ear is with all corners that are left
    pub(super) fn judge(&mut self, ear: Ear) -> f64 {
        let mut is_close = false;
        let sides = ear.sides();
        let reach = ear.reach();
        self.stack.clear();
        self.stack.push(0);
        while let Some(t) = self.stack.pop() {
            if self.left[t] == 0 {
                continue;
            }
            let node = self.tree.nodes[t];
            if !reach.touches(node.bounds) || ear.misses(sides, node.bounds) {
                continue;
            }
            match node.kind {
                TreeKind::Leaf { first, count } => {
                    for &place in &self.tree.order[row(first, count)] {
                        let place = place as usize;
                        // a corner that is gone lies on the edge of a triangle, or was one of no
                        // size
                        if self.quality[place] == CUT_OFF {
                            continue;
                        }
                        match ear.hindrance(self.points[place]) {
                            Hindrance::None => {}
                            Hindrance::Close => is_close = true,
                            Hindrance::Blocks => return BLOCKED,
                        }
                        // where the outline touches itself, a line can run through the ear with
                        // both ends on its rim
                        if runs_inside(
                            ear.depths(sides, self.points[place]),
                            ear.depths(sides, self.ends[place]),
                        ) {
                            return BLOCKED;
                        }
                    }
                }
                TreeKind::Branch { right } => self.stack.extend([right as usize, t + 1]),
            }
        }
        ear.quality(is_close)
    }
}
