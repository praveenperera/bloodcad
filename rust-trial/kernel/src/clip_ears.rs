//! `cad/clip_ears.blood`

use crate::bounds::Bounds;
use crate::clip::{BLOCKED, FLAT, Node, left_of};
use crate::math::{V2, v3};
use crate::tolerance::SPECK;
use crate::tree::{BoxTree, TreeKind};

/// Most corners that are still looked through one by one
pub const SCANNED: usize = 200;

/// What a point means for cutting off a corner
pub enum Hindrance {
    None,
    Close,
    Blocks,
}

/// A corner `b` that could be cut off along the line from `a` to `d`
#[derive(Clone, Copy)]
pub struct Ear {
    pub a: V2,
    pub b: V2,
    pub d: V2,
}

/// What is known of a corner without looking at other points
pub enum Rating {
    Known(f64),
    Open(Ear),
}

/// The directions of the sides of an ear with a length of 1
pub struct EarSides {
    one: V2,
    two: V2,
    cut: V2,
}

pub fn unit_way(a: V2, b: V2) -> V2 {
    let d = b.minus(a);
    d.times(1.0 / d.len())
}

pub fn line_box(a: V2, b: V2) -> Bounds {
    Bounds { low: v3(a.x.min(b.x), a.y.min(b.y), 0.0), high: v3(a.x.max(b.x), a.y.max(b.y), 0.0) }
}

/// How far a box reaches to the left of a line
pub fn farthest_left(way: V2, from: V2, room: &Bounds) -> f64 {
    let (x, y) = (-way.y, way.x);
    x * ((if x > 0.0 { room.high.x } else { room.low.x }) - from.x)
        + y * ((if y > 0.0 { room.high.y } else { room.low.y }) - from.y)
}

impl Ear {
    pub fn hindrance(&self, p: V2) -> Hindrance {
        let (a, b, d) = (self.a, self.b, self.d);
        if p.x == a.x && p.y == a.y || p.x == b.x && p.y == b.y || p.x == d.x && p.y == d.y {
            return Hindrance::None;
        }
        let gap = left_of(a, d, p);
        if gap > SPECK || left_of(a, b, p) <= FLAT || left_of(b, d, p) <= FLAT {
            return Hindrance::None;
        }
        if gap <= FLAT { Hindrance::Blocks } else { Hindrance::Close }
    }

    pub fn quality(&self, close: bool) -> f64 {
        let longest = self.b.minus(self.a).len().max(self.d.minus(self.b).len()).max(self.d.minus(self.a).len());
        let quality = self.a.minus(self.b).cross(self.d.minus(self.b)).abs() / (longest * longest);
        if close { quality * 1e-9 } else { quality }
    }

    pub fn sides(&self) -> EarSides {
        EarSides { one: unit_way(self.a, self.b), two: unit_way(self.b, self.d), cut: unit_way(self.d, self.a) }
    }

    #[inline]
    pub fn depths(&self, s: &EarSides, p: V2) -> [f64; 3] {
        [s.one.cross(p.minus(self.a)) - FLAT, s.two.cross(p.minus(self.b)) - FLAT, s.cut.cross(p.minus(self.d)) - FLAT]
    }

    fn reach(&self) -> Bounds {
        let high = left_of(self.d, self.a, self.b);
        let more = (high + SPECK + FLAT) / high;
        line_box(self.b.plus(self.a.minus(self.b).times(more)), self.b.plus(self.d.minus(self.b).times(more)))
            .join(line_box(self.b, self.b))
            .grown(FLAT)
    }

    fn misses(&self, s: &EarSides, room: &Bounds) -> bool {
        farthest_left(s.cut, self.d, room) < -(SPECK + FLAT)
            || farthest_left(s.one, self.a, room) <= 0.0
            || farthest_left(s.two, self.b, room) <= 0.0
    }
}

pub fn runs_inside(p: [f64; 3], q: [f64; 3]) -> bool {
    for i in 0..3 {
        if p[i] <= 0.0 && q[i] <= 0.0 {
            return false;
        }
    }
    let mut from: f64 = 0.0;
    let mut to: f64 = 1.0;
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

/// The corners of one long loop, to find those near an ear and the best ear without looking at all of them
pub struct EarIndex {
    tree: BoxTree,
    above: Vec<usize>,
    leaf: Vec<usize>,
    left: Vec<usize>,
    place: Vec<usize>,
    corner: Vec<usize>,
    points: Vec<V2>,
    ends: Vec<V2>,
    quality: Vec<f64>,
    best: Vec<usize>,
    base: usize,
    stack: Vec<usize>,
}

/// The quality of a place without a corner
const CUT_OFF: f64 = -2.0;

impl EarIndex {
    pub fn none() -> EarIndex {
        EarIndex {
            tree: BoxTree::new(vec![]),
            above: vec![],
            leaf: vec![],
            left: vec![],
            place: vec![],
            corner: vec![],
            points: vec![],
            ends: vec![],
            quality: vec![],
            best: vec![],
            base: 0,
            stack: vec![],
        }
    }

    pub fn is_used(&self) -> bool {
        self.base > 0
    }

    pub fn new(nodes: &[Node], head: usize) -> EarIndex {
        let mut corner = vec![];
        let mut place = vec![0; nodes.len()];
        let mut points = vec![];
        let mut ends = vec![];
        let mut boxes = vec![];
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
        let left = vec![0; tree.nodes.len()];
        let mut leaf = vec![0; n];
        for t in 0..tree.nodes.len() {
            match tree.nodes[t].kind {
                TreeKind::Leaf { first, count } => {
                    for k in first..first + count {
                        leaf[tree.order[k]] = t;
                    }
                }
                TreeKind::Branch { right } => {
                    above[t + 1] = t;
                    above[right] = t;
                }
            }
        }
        let mut base = 1;
        while base < n {
            base *= 2;
        }
        let mut index = EarIndex {
            tree,
            above,
            leaf,
            left,
            place,
            corner,
            points,
            ends,
            quality: (0..base).map(|k| if k < n { BLOCKED } else { CUT_OFF }).collect(),
            best: (0..2 * base).map(|k| k.saturating_sub(base)).collect(),
            base,
            stack: vec![],
        };
        for k in 1..base {
            index.best[base - k] = index.best[2 * (base - k)];
        }
        for k in 0..n {
            let mut t = index.leaf[k];
            loop {
                index.left[t] += 1;
                if t == 0 {
                    break;
                }
                t = index.above[t];
            }
        }
        index
    }

    fn fit(&mut self, place: usize) {
        let mut t = self.leaf[place];
        loop {
            let mut room = Bounds::none();
            match self.tree.nodes[t].kind {
                TreeKind::Leaf { first, count } => {
                    for k in first..first + count {
                        let i = self.tree.order[k];
                        if self.quality[i] != CUT_OFF {
                            room = room.join(line_box(self.points[i], self.ends[i]));
                        }
                    }
                }
                TreeKind::Branch { right } => {
                    for side in [t + 1, right] {
                        if self.left[side] > 0 {
                            room = room.join(self.tree.nodes[side].bounds);
                        }
                    }
                }
            }
            let old = self.tree.nodes[t].bounds;
            self.tree.nodes[t].bounds = room;
            let same = old.low.x == room.low.x
                && old.low.y == room.low.y
                && old.high.x == room.high.x
                && old.high.y == room.high.y;
            if t == 0 || same && self.left[t] > 0 {
                break;
            }
            t = self.above[t];
        }
    }

    pub fn rate(&mut self, corner: usize, quality: f64) {
        let place = self.place[corner];
        self.quality[place] = quality;
        let mut k = (self.base + place) / 2;
        while k > 0 {
            let (one, two) = (self.best[2 * k], self.best[2 * k + 1]);
            let better = if self.quality[two] > self.quality[one] { two } else { one };
            if better == self.best[k] && better != place {
                break;
            }
            self.best[k] = better;
            k /= 2;
        }
    }

    pub fn remove(&mut self, corner: usize, before: usize, to: V2) {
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
        let front = self.place[before];
        self.ends[front] = to;
        self.fit(place);
        self.fit(front);
    }

    pub fn best_from(&self, head: usize) -> usize {
        let start = self.place[head];
        let mut found = start;
        for (first, end) in [(start, self.base), (0, start)] {
            let mut low = first + self.base;
            let mut high = end + self.base;
            let mut late = vec![];
            while low < high {
                if low % 2 == 1 {
                    if self.quality[self.best[low]] > self.quality[found] {
                        found = self.best[low];
                    }
                    low += 1;
                }
                if high % 2 == 1 {
                    high -= 1;
                    late.push(high);
                }
                low /= 2;
                high /= 2;
            }
            while let Some(k) = late.pop() {
                if self.quality[self.best[k]] > self.quality[found] {
                    found = self.best[k];
                }
            }
        }
        self.corner[found]
    }

    pub fn judge(&mut self, ear: &Ear) -> f64 {
        let mut close = false;
        let sides = ear.sides();
        let reach = ear.reach();
        self.stack.clear();
        self.stack.push(0);
        while let Some(t) = self.stack.pop() {
            if self.left[t] == 0 {
                continue;
            }
            let node = self.tree.nodes[t];
            if !reach.touches(&node.bounds) || ear.misses(&sides, &node.bounds) {
                continue;
            }
            match node.kind {
                TreeKind::Leaf { first, count } => {
                    for k in first..first + count {
                        let place = self.tree.order[k];
                        if self.quality[place] == CUT_OFF {
                            continue;
                        }
                        match ear.hindrance(self.points[place]) {
                            Hindrance::None => {}
                            Hindrance::Close => close = true,
                            Hindrance::Blocks => return BLOCKED,
                        }
                        if runs_inside(ear.depths(&sides, self.points[place]), ear.depths(&sides, self.ends[place])) {
                            return BLOCKED;
                        }
                    }
                }
                TreeKind::Branch { right } => {
                    self.stack.push(right);
                    self.stack.push(t + 1);
                }
            }
        }
        ear.quality(close)
    }
}

#[cfg(test)]
mod tests {
    use super::{Ear, Hindrance};
    use crate::math::v2;

    #[test]
    fn a_point_on_the_cut_blocks_and_one_behind_it_does_not() {
        let ear = Ear { a: v2(0.0, 0.0), b: v2(1.0, 0.0), d: v2(1.0, 1.0) };
        assert!(matches!(ear.hindrance(v2(0.5, 0.5)), Hindrance::Blocks));
        assert!(matches!(ear.hindrance(v2(0.5, 0.500_01)), Hindrance::Close));
        assert!(matches!(ear.hindrance(v2(0.5, 0.6)), Hindrance::None));
        assert!((ear.quality(false) - 0.5).abs() < 1e-15);
    }
}
