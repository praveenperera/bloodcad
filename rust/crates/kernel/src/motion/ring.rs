//! What a turn around one axis leaves as it is: how far from the axis something is, and how high
//! along it
//!
//! A pin that fills its hole has neighbors all around that stay close over the whole turn. Their
//! rings never meet, which proves at once what many short stretches of the turn would

use super::search::Facets;
use crate::affine::Affine;
use crate::tree::TreeKind;
use crate::vector::V3;

/// The line that one part turns around, as seen from the other one
#[derive(Clone, Copy)]
pub(super) struct Axle {
    pub(super) through: V3,
    /// Of length 1
    pub(super) along: V3,
}

/// The nearest and the farthest from an axis that something gets, and its ends along the axis
#[derive(Clone, Copy)]
struct Ring {
    near: f64,
    far: f64,
    low: f64,
    high: f64,
}

/// The rings of the triangles of a part and of the nodes of its tree
struct Rings {
    triangles: Vec<Ring>,
    nodes: Vec<Ring>,
}

/// The rings of two parts that turn against each other around one axis
pub(super) struct Turning([Rings; 2]);

impl Ring {
    const NONE: Self = Self {
        near: f64::INFINITY,
        far: 0.0,
        low: f64::INFINITY,
        high: f64::NEG_INFINITY,
    };

    fn with(self, other: Self) -> Self {
        Self {
            near: self.near.min(other.near),
            far: self.far.max(other.far),
            low: self.low.min(other.low),
            high: self.high.max(other.high),
        }
    }

    fn of(triangle: [V3; 3], axle: Axle) -> Self {
        let from = triangle.map(|p| p - axle.through);
        let [a, b, c] = from.map(|p| p.dot(axle.along));
        // everything as seen along the axis, which is a point there
        let flat = from.map(|p| p - axle.along * p.dot(axle.along));
        let [i, j, k] = flat.map(V3::len);
        Self {
            near: nearest(flat, axle.along),
            far: i.max(j).max(k),
            low: a.min(b).min(c),
            high: a.max(b).max(c),
        }
    }

    /// How far things in two rings are apart at least, wherever they turn
    fn gap(self, other: Self) -> f64 {
        let across = (self.near - other.far).max(other.near - self.far).max(0.0);
        let along = (self.low - other.high).max(other.low - self.high).max(0.0);
        (across * across + along * along).sqrt()
    }
}

/// How far a triangle in a plane through the origin and square to `n` is from the origin
fn nearest(t: [V3; 3], n: V3) -> f64 {
    let side = |e: usize| n.dot(t[e].cross(t[(e + 1) % 3]));
    let [i, j, k] = [side(0), side(1), side(2)];
    // one that is seen from its side has no area, and its edges are all of it
    let is_around = (i > 0.0 && j > 0.0 && k > 0.0) || (i < 0.0 && j < 0.0 && k < 0.0);
    if is_around {
        return 0.0;
    }
    (0..3).fold(f64::INFINITY, |least, e| {
        let (a, along) = (t[e], t[(e + 1) % 3] - t[e]);
        let long = along.dot(along);
        let share = if long > 0.0 {
            (-a.dot(along) / long).clamp(0.0, 1.0)
        } else {
            0.0
        };
        least.min((a + along * share).len())
    })
}

impl Rings {
    fn of(part: &Facets, map: Affine, axle: Axle) -> Self {
        let seen = part.triangles.iter().map(|t| t.map(|p| map.point(p)));
        let triangles: Vec<Ring> = seen.map(|t| Ring::of(t, axle)).collect();
        let tree = &part.tree;
        let mut nodes = vec![Ring::NONE; tree.nodes.len()];
        // both halves of a node come after it
        for (i, node) in tree.nodes.iter().enumerate().rev() {
            nodes[i] = match node.kind {
                TreeKind::Leaf { first, count } => tree.order[TreeKind::leaf(first, count)]
                    .iter()
                    .fold(Ring::NONE, |all, &t| all.with(triangles[t as usize])),
                TreeKind::Branch { right } => nodes[i + 1].with(nodes[right as usize]),
            };
        }
        Self { triangles, nodes }
    }
}

impl Turning {
    /// `map` brings the first part to any place that it has during the turn
    pub(super) fn new([first, second]: [&Facets; 2], map: Affine, axle: Axle) -> Self {
        Self([
            Rings::of(first, map, axle),
            Rings::of(second, Affine::IDENTITY, axle),
        ])
    }

    /// Whether what is in two nodes never comes closer than `gap`
    pub(super) fn nodes_keep(&self, a: u32, b: u32, gap: f64) -> bool {
        let [first, second] = &self.0;
        first.nodes[a as usize].gap(second.nodes[b as usize]) > gap
    }

    /// Whether two triangles never come closer than `gap`
    pub(super) fn facets_keep(&self, a: u32, b: u32, gap: f64) -> bool {
        let [first, second] = &self.0;
        first.triangles[a as usize].gap(second.triangles[b as usize]) > gap
    }
}
