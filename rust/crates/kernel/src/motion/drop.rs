//! How far a part falls until it meets another one

use crate::affine::Affine;
use crate::bounds::Bounds;
use crate::plane::Direction;
use crate::solid::Solid;
use crate::tree::{BoxTree, TreeKind};
use crate::vector::{ORIGIN, V2, V3, v2, v3};

/// A place where two parts share less than this across the way down holds nothing, in mm. Parts
/// whose sides only touch share no more than rounding
const LEDGE: f64 = 1e-3;

/// A part that is this much too deep in another one still rests on it, in mm
pub(super) const SUNK: f64 = 1e-3;

/// Faces this close to upright hold nothing, as a share of their size
const UPRIGHT: f64 = 1e-6;

/// Corners that meet within this way meet at once, in mm
const AT_ONCE: f64 = 1e-6;

/// How far a part falls until it meets another one, and where they meet then
#[derive(Clone, Copy, Debug)]
pub(super) struct Touchdown {
    pub(super) fall: f64,
    pub(super) place: V3,
}

/// Turns everything so that `up` points along z
pub(super) fn frame_with(up: Direction) -> Affine {
    let w = up.vector();
    let side = if w.x.abs() < 0.6 {
        Direction::X
    } else {
        Direction::Y
    };
    let u = side.vector().cross(w).unit();
    let v = w.cross(u);
    Affine {
        x: v3(u.x, v.x, w.x),
        y: v3(u.y, v.y, w.y),
        z: v3(u.z, v.z, w.z),
        origin: ORIGIN,
    }
}

/// The faces of a part in the place that it has, with the way up along z
pub(super) struct Hanging<'a> {
    solid: &'a Solid,
    tree: &'a BoxTree,
    faces: Vec<[V3; 3]>,
    /// For each node of the tree, a box around its faces that look down
    lower: Vec<Bounds>,
    /// The same for those that look up
    upper: Vec<Bounds>,
}

impl<'a> Hanging<'a> {
    pub(super) fn new(solid: &'a Solid, tree: &'a BoxTree) -> Self {
        let count = tree.nodes.len();
        let mut h = Self {
            solid,
            tree,
            faces: solid.places().collect(),
            lower: vec![Bounds::NONE; count],
            upper: vec![Bounds::NONE; count],
        };
        h.put(Affine::IDENTITY);
        h
    }

    /// Moves the part to a place
    pub(super) fn put(&mut self, place: Affine) {
        for (face, p) in self.faces.iter_mut().zip(self.solid.places()) {
            *face = p.map(|x| place.point(x));
        }
        // the children of a node come after it
        for (i, node) in self.tree.nodes.iter().enumerate().rev() {
            match node.kind {
                TreeKind::Branch { right } => {
                    let right = right as usize;
                    self.lower[i] = self.lower[i + 1].join(self.lower[right]);
                    self.upper[i] = self.upper[i + 1].join(self.upper[right]);
                }
                TreeKind::Leaf { first, count } => {
                    let (mut down, mut up) = (Bounds::NONE, Bounds::NONE);
                    for &t in &self.tree.order[TreeKind::leaf(first, count)] {
                        let p = self.faces[t as usize];
                        let z = (p[1] - p[0]).cross(p[2] - p[0]).z;
                        if z < 0.0 {
                            down = down.join(Bounds::of(&p));
                        }
                        if z > 0.0 {
                            up = up.join(Bounds::of(&p));
                        }
                    }
                    self.lower[i] = down;
                    self.upper[i] = up;
                }
            }
        }
    }

    /// From where to where it is solid on the upright line through a place inside of it
    pub(super) fn span_at(&self, p: V3) -> [f64; 2] {
        let mut span = [f64::NEG_INFINITY, f64::INFINITY];
        for q in &self.faces {
            let beside = |e: usize| {
                let (from, to) = (q[e], q[(e + 1) % 3]);
                let (along, there) = (to - from, p - from);
                along.x * there.y - along.y * there.x
            };
            let sides = [beside(0), beside(1), beside(2)];
            // a line through an edge meets both of its triangles
            let is_through = sides.iter().all(|&s| s >= 0.0) || sides.iter().all(|&s| s <= 0.0);
            let across = (q[1] - q[0]).cross(q[2] - q[0]);
            if !is_through || across.z == 0.0 {
                continue;
            }
            let z = q[0].z - (across.x * (p.x - q[0].x) + across.y * (p.y - q[0].y)) / across.z;
            if z <= p.z {
                span[0] = span[0].max(z);
            } else {
                span[1] = span[1].min(z);
            }
        }
        span
    }

    /// How far it falls straight down until it rests on `other`, if it ever does and that is less
    /// than `limit`
    ///
    /// This is the smallest distance along the upright lines through both, from a face of the one
    /// that looks down to one of the other that looks up. Faces above each other in another order
    /// hold nothing, so sides that touch do not count as a rest. `sunk` is how much too deep it may
    /// be in the other one and still rest on it
    pub(super) fn landing(&self, other: &Self, limit: f64, sunk: f64) -> Option<Touchdown> {
        let mut best = limit;
        let mut found = None;
        let mut open = vec![(0usize, 0usize)];
        while let Some((i, j)) = open.pop() {
            if !falls_onto(self.lower[i], other.upper[j], best, sunk) {
                continue;
            }
            match (self.tree.nodes[i].kind, other.tree.nodes[j].kind) {
                (
                    TreeKind::Leaf { first, count },
                    TreeKind::Leaf {
                        first: second,
                        count: more,
                    },
                ) => {
                    for &s in &other.tree.order[TreeKind::leaf(second, more)] {
                        let q = other.faces[s as usize];
                        let bounds = Bounds::of(&q);
                        if !falls_onto(self.lower[i], bounds, best, sunk) {
                            continue;
                        }
                        for &t in &self.tree.order[TreeKind::leaf(first, count)] {
                            let p = self.faces[t as usize];
                            if !falls_onto(Bounds::of(&p), bounds, best, sunk) {
                                continue;
                            }
                            if let Some(l) = facet_landing(p, q, sunk)
                                && l.fall < best
                            {
                                best = l.fall;
                                found = Some(l);
                            }
                        }
                    }
                }
                (TreeKind::Branch { right }, TreeKind::Leaf { .. }) => {
                    open.extend(self.lower_first(i + 1, right as usize).map(|i| (i, j)));
                }
                (TreeKind::Leaf { .. }, TreeKind::Branch { right }) => {
                    open.extend(other.higher_first(j + 1, right as usize).map(|j| (i, j)));
                }
                (TreeKind::Branch { right }, TreeKind::Branch { right: far }) => {
                    if self.lower[i].size().len() >= other.upper[j].size().len() {
                        open.extend(self.lower_first(i + 1, right as usize).map(|i| (i, j)));
                    } else {
                        open.extend(other.higher_first(j + 1, far as usize).map(|j| (i, j)));
                    }
                }
            }
            if best == 0.0 {
                break;
            }
        }
        found
    }

    /// Two halves of a node of the part that falls. The one that is nearer to the ground comes
    /// last, and so has its turn first
    fn lower_first(&self, one: usize, two: usize) -> [usize; 2] {
        if self.lower[one].low.z <= self.lower[two].low.z {
            [two, one]
        } else {
            [one, two]
        }
    }

    fn higher_first(&self, one: usize, two: usize) -> [usize; 2] {
        if self.upper[one].high.z >= self.upper[two].high.z {
            [two, one]
        } else {
            [one, two]
        }
    }
}

/// Whether something in the first box can fall onto something in the second by less than `best`
fn falls_onto(a: Bounds, b: Bounds, best: f64, sunk: f64) -> bool {
    a.low.x < b.high.x
        && b.low.x < a.high.x
        && a.low.y < b.high.y
        && b.low.y < a.high.y
        && a.high.z >= b.low.z - sunk
        && a.low.z - b.high.z < best
}

/// What two triangles cover together as seen from above. The second one goes around to the left
fn shared_from_above(p: [V3; 3], q: [V3; 3]) -> Vec<V2> {
    let flat = |x: V3| v2(x.x, x.y);
    let mut shape = p.map(flat).to_vec();
    for e in 0..3 {
        let from = flat(q[e]);
        let along = flat(q[(e + 1) % 3]) - from;
        let mut cut = Vec::with_capacity(shape.len() + 1);
        for (k, &here) in shape.iter().enumerate() {
            let next = shape[(k + 1) % shape.len()];
            let (one, two) = (along.cross(here - from), along.cross(next - from));
            if one >= 0.0 {
                cut.push(here);
            }
            if (one > 0.0 && two < 0.0) || (one < 0.0 && two > 0.0) {
                cut.push(here + (next - here) * (one / (one - two)));
            }
        }
        shape = cut;
        if shape.len() < 3 {
            return Vec::new();
        }
    }
    shape
}

/// How far one triangle falls until it meets another one below it
fn facet_landing(p: [V3; 3], q: [V3; 3], sunk: f64) -> Option<Touchdown> {
    let [m, n] = [p, q].map(|t| (t[1] - t[0]).cross(t[2] - t[0]));
    if m.z >= -UPRIGHT * m.len() || n.z <= UPRIGHT * n.len() {
        return None;
    }
    let shape = shared_from_above(p, q);
    let &start = shape.first()?;
    let (mut twice, mut long) = (0.0f64, 0.0f64);
    for (k, &here) in shape.iter().enumerate() {
        twice += (here - start).cross(shape[(k + 1) % shape.len()] - start);
        for &earlier in &shape[..k] {
            long = long.max((here - earlier).len());
        }
    }
    if twice.abs() <= LEDGE * long {
        return None;
    }
    let height = |corner: V3, across: V3, at: V2| {
        corner.z - (across.x * (at.x - corner.x) + across.y * (at.y - corner.y)) / across.z
    };
    let falls: Vec<f64> = shape
        .iter()
        .map(|&s| height(p[0], m, s) - height(q[0], n, s))
        .collect();
    let least = falls.iter().copied().fold(falls[0], f64::min);
    let most = falls.iter().copied().fold(falls[0], f64::max);
    if most < -sunk {
        return None;
    }
    // the middle of the corners that meet first
    let (mut sum, mut count) = (v2(0.0, 0.0), 0.0f64);
    for (&at, &fall) in shape.iter().zip(&falls) {
        if fall <= least + AT_ONCE {
            sum = sum + at;
            count += 1.0;
        }
    }
    let at = sum * (1.0 / count);
    Some(Touchdown {
        fall: least.max(0.0),
        place: v3(at.x, at.y, height(q[0], n, at)),
    })
}
