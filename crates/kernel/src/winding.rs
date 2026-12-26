//! How often a surface surrounds a place

use std::f64::consts::PI;

use crate::bounds::Bounds;
use crate::ids::Id;
use crate::ids::Triangle;
use crate::solid::{Solid, solid_angle};
use crate::tree::{BoxTree, TreeKind, TreeNode};
use crate::vector::{ORIGIN, V3, v3};

/// The triangles below a node of the tree as one
#[derive(Clone, Copy, Debug)]
struct Moment {
    center: V3,
    normal: V3,
    radius: f64,
    /// As one, the triangles count too much or too little by at most
    /// `(bend + REST * spread / far) / far^3`, see [`Heap::moment`]
    bend: f64,
    spread: f64,
}

/// What the triangles below a node of the tree add up to
#[derive(Clone, Copy, Debug)]
struct Heap {
    /// The middle of the area
    center: V3,
    /// The center times the area
    pull: V3,
    normal: V3,
    area: f64,
    /// The integral of the squared distance from the center
    spread: f64,
    /// The integral of the way from the center times the normal, only its symmetric part
    bend: Bend,
}

/// The symmetric part of a matrix: the diagonal, and the means of yz, xz and xy
#[derive(Clone, Copy, Debug)]
struct Bend {
    along: V3,
    across: V3,
}

/// A number from groups of triangles, and how far it can be from that of every triangle on its own
#[derive(Clone, Copy, Debug, Default)]
struct Rough {
    number: f64,
    error: f64,
}

/// A group that counts as one for now
#[derive(Clone, Copy, Debug)]
struct Group {
    node: u32,
    rough: Rough,
}

/// The number of one place while its groups are opened
struct Closer<'a> {
    around: &'a Surrounding,
    place: V3,
    /// From the triangles that were added up on their own
    sum: f64,
    groups: Vec<Group>,
}

/// All triangles of a surface in the order of a tree over them, summed up at every node
#[derive(Clone, Debug)]
pub(crate) struct Surrounding {
    pub(crate) triangles: Vec<[V3; 3]>,
    /// Original triangle indices in the same order as `triangles`
    pub(crate) order: Vec<u32>,
    pub(crate) nodes: Vec<TreeNode>,
    moments: Vec<Moment>,
    /// The bend of every node without its mean diagonal
    bends: Vec<Bend>,
}

/// A group of triangles this many times farther away than it is wide counts as one
const FAR_VIEW: f64 = 3.0;
/// The most by which the third derivative of `1/r` counts at that distance, see [`Heap::moment`]
const REST: f64 = rest(1.0 / FAR_VIEW);
/// Where a number leaves the side open, this is far enough for a group, as its error is known better
const CLOSER_VIEW: f64 = 2.0;
/// Once one group in so many triangles was opened, it is faster to add up every triangle
const PER_OPENED: usize = 16;
/// More than rounding does to a sum and to a number with 24 bits
const ROUNDING: f64 = 1e-7;

impl Surrounding {
    /// Takes a tree over the triangles of the solid
    pub(crate) fn of(s: &Solid, tree: &BoxTree) -> Self {
        Self::over(tree, |t| s.triangle(Triangle::new(t)))
    }

    /// Takes any triangles, by their numbers in a tree over them
    pub(crate) fn over(tree: &BoxTree, triangle: impl Fn(usize) -> [V3; 3]) -> Self {
        let triangles: Vec<_> = tree.order.iter().map(|&t| triangle(t as usize)).collect();
        let mut heaps = vec![Heap::NONE; tree.nodes.len()];
        // the children of a node come after it
        for (i, node) in tree.nodes.iter().enumerate().rev() {
            heaps[i] = match node.kind {
                TreeKind::Leaf { first, count } => {
                    let own = &triangles[TreeKind::leaf(first, count)];
                    Heap::of(own.iter().map(|&t| Heap::of_triangle(t)), node.bounds)
                }
                TreeKind::Branch { right } => {
                    let halves = [heaps[i + 1], heaps[right as usize]];
                    Heap::of(halves.into_iter(), node.bounds)
                }
            };
        }
        let moments = tree.nodes.iter().zip(&heaps);
        let moments = moments.map(|(node, h)| h.moment(node.bounds)).collect();
        let bends = heaps.iter().map(|h| h.bend.off_mean()).collect();
        Self {
            triangles,
            order: tree.order.clone(),
            nodes: tree.nodes.clone(),
            moments,
            bends,
        }
    }

    /// The winding number of a place: 1 inside and 0 outside of a closed surface that faces out
    ///
    /// Far groups of triangles count as one, which moves the number a little, but never to the other
    /// side of one half or of minus one half
    pub(crate) fn winding(&self, p: V3, stack: &mut Vec<u32>) -> f64 {
        self.winding_beside([-0.5, 0.5], p, stack)
    }

    /// A winding number that lies on the same side of both levels as the sum over every triangle.
    /// Away from them it is the quick one
    pub(crate) fn winding_beside(&self, levels: [f64; 2], p: V3, stack: &mut Vec<u32>) -> f64 {
        self.good_enough(|rough| rough.is_beside(levels), p, stack)
    }

    /// The same as [`winding`](Self::winding), and no farther off than `error`
    pub(crate) fn winding_within(&self, error: f64, p: V3, stack: &mut Vec<u32>) -> f64 {
        let is_good = |rough: Rough| rough.error <= error && rough.is_beside([-0.5, 0.5]);
        self.good_enough(is_good, p, stack)
    }

    fn good_enough(&self, is_good: impl Fn(Rough) -> bool, p: V3, stack: &mut Vec<u32>) -> f64 {
        let quick = self.seen_from(p, stack);
        if is_good(quick) {
            return quick.number;
        }
        Closer::to(self, p, stack)
            .until(is_good, stack)
            .unwrap_or_else(|| self.sum_of_all(p))
    }

    /// The number with every triangle on its own
    fn sum_of_all(&self, p: V3) -> f64 {
        let each = self.triangles.iter().map(|&t| solid_angle(t, p));
        each.sum::<f64>() / (4.0 * PI)
    }

    /// Takes groups that are more than [`FAR_VIEW`] times farther away than they are wide as one
    fn seen_from(&self, p: V3, stack: &mut Vec<u32>) -> Rough {
        let (mut sum, mut error) = (0.0, 0.0);
        stack.clear();
        stack.push(0);
        while let Some(i) = stack.pop() {
            let m = &self.moments[i as usize];
            let d = m.center - p;
            let far = d.len();
            if far > FAR_VIEW * m.radius {
                let cube = far * far * far;
                sum += m.normal.dot(d) / cube;
                error += (m.bend + REST * m.spread / far) / cube;
                continue;
            }
            match self.nodes[i as usize].kind {
                TreeKind::Leaf { first, count } => {
                    for &t in &self.triangles[TreeKind::leaf(first, count)] {
                        sum += solid_angle(t, p);
                    }
                }
                TreeKind::Branch { right } => stack.extend([right, i + 1]),
            }
        }
        Rough {
            number: sum / (4.0 * PI),
            error: error / (4.0 * PI),
        }
    }
}

impl Rough {
    /// Whether the number of every triangle on its own lies on the same side of both levels
    fn is_beside(self, levels: [f64; 2]) -> bool {
        let is_beside = |level: f64| (self.number - level).abs() > self.error + ROUNDING;
        levels.into_iter().all(is_beside)
    }

    fn plus(self, other: Self) -> Self {
        Self {
            number: self.number + other.number,
            error: self.error + other.error,
        }
    }
}

impl<'a> Closer<'a> {
    fn to(around: &'a Surrounding, place: V3, stack: &mut Vec<u32>) -> Self {
        let mut closer = Self {
            around,
            place,
            sum: 0.0,
            groups: Vec::new(),
        };
        stack.clear();
        stack.push(0);
        closer.add(stack);
        closer
    }

    fn rough(&self) -> Rough {
        let start = Rough {
            number: self.sum / (4.0 * PI),
            error: 0.0,
        };
        self.groups.iter().fold(start, |sum, g| sum.plus(g.rough))
    }

    /// Opens the groups with the largest errors until the number is good. `None` when it is faster
    /// to add up every triangle, or when only that can tell
    fn until(mut self, is_good: impl Fn(Rough) -> bool, stack: &mut Vec<u32>) -> Option<f64> {
        let mut left = self.around.triangles.len() / PER_OPENED;
        loop {
            let rough = self.rough();
            if self.groups.is_empty() || is_good(rough) {
                return Some(rough.number);
            }
            if rough.error <= ROUNDING {
                return None;
            }
            // the groups above half of the mean hold more than half of the error
            let small = 0.5 * rough.error / self.groups.len() as f64;
            let groups = std::mem::take(&mut self.groups);
            for group in groups {
                if group.rough.error <= small {
                    self.groups.push(group);
                    continue;
                }
                left = left.checked_sub(1)?;
                self.split(group.node, stack);
                self.add(stack);
            }
        }
    }

    /// Adds the nodes of the stack, as groups where they are far enough
    fn add(&mut self, stack: &mut Vec<u32>) {
        while let Some(node) = stack.pop() {
            match self.as_one(node as usize) {
                Some(rough) => self.groups.push(Group { node, rough }),
                None => self.split(node, stack),
            }
        }
    }

    /// Puts the halves of a node on the stack, and adds the triangles of a leaf
    fn split(&mut self, node: u32, stack: &mut Vec<u32>) {
        match self.around.nodes[node as usize].kind {
            TreeKind::Leaf { first, count } => {
                for &t in &self.around.triangles[TreeKind::leaf(first, count)] {
                    self.sum += solid_angle(t, self.place);
                }
            }
            TreeKind::Branch { right } => stack.extend([right, node + 1]),
        }
    }

    /// The triangles below a node as one, with the part that is linear in their places
    fn as_one(&self, node: usize) -> Option<Rough> {
        let m = &self.around.moments[node];
        let d = m.center - self.place;
        let far = d.len();
        if far <= CLOSER_VIEW * m.radius {
            return None;
        }
        let whole = 4.0 * PI * far * far * far;
        let bent = 3.0 * self.around.bends[node].at(d) / (far * far);
        Some(Rough {
            number: (m.normal.dot(d) - bent) / whole,
            error: rest(m.radius / far) * m.spread / far / whole,
        })
    }
}

/// `(1/(1 - x)^2 - 1 - 2 x) / x^2`, which grows with `x` from 3 at zero
const fn rest(x: f64) -> f64 {
    (3.0 - 2.0 * x) / ((1.0 - x) * (1.0 - x))
}

impl Heap {
    const NONE: Self = Self {
        center: ORIGIN,
        pull: ORIGIN,
        normal: ORIGIN,
        area: 0.0,
        spread: 0.0,
        bend: Bend::NONE,
    };

    fn of_triangle([a, b, c]: [V3; 3]) -> Self {
        let normal = (b - a).cross(c - a) * 0.5;
        let area = normal.len();
        let center = (a + b + c) * (1.0 / 3.0);
        let corners = [a, b, c].iter().fold(0.0, |sum, &p| {
            let way = p - center;
            sum + way.dot(way)
        });
        Self {
            center,
            pull: (a + b + c) * (area / 3.0),
            normal,
            area,
            spread: area / 12.0 * corners,
            bend: Bend::NONE,
        }
    }

    /// Several together, which lie in a box
    fn of(parts: impl Iterator<Item = Self> + Clone, room: Bounds) -> Self {
        let (mut normal, mut sum, mut area) = (ORIGIN, ORIGIN, 0.0);
        for part in parts.clone() {
            normal = normal + part.normal;
            sum = sum + part.pull;
            area += part.area;
        }
        let center = if area > 0.0 {
            sum * (1.0 / area)
        } else {
            room.center()
        };
        let (mut spread, mut bend) = (0.0, Bend::NONE);
        for part in parts {
            let way = part.center - center;
            spread += part.spread + part.area * way.dot(way);
            bend = bend.and(part.bend).and(Bend::of(way, part.normal));
        }
        Self {
            center,
            pull: center * area,
            normal,
            area,
            spread,
            bend,
        }
    }

    /// The numbers for a group that counts as one
    ///
    /// A piece of area with the normal `n` at a way `w` from the center adds `n . f(w)`, where `f` is
    /// the pull of a point at the distance `far`, and as one it adds `n . f(0)`. The difference is a
    /// series:
    ///
    /// - Its first part is linear in `w`, so it adds up to `-3 u . D u / far^3`, where `u` points to
    ///   the center and `D` is the bend without its mean diagonal. No direction gets more than
    ///   `sqrt(2/3)` of the size of such a matrix
    /// - The rest is at most `|w|^2` times the integral of the third derivative of `1/r`, which is at
    ///   most `6 / r^4` in any directions. For `|w| = x far` that makes `rest(x) |w|^2 / far^4`
    fn moment(&self, room: Bounds) -> Moment {
        Moment {
            center: self.center,
            normal: self.normal,
            radius: (self.center - room.low).high(room.high - self.center).len(),
            bend: 3.0 * (2.0f64 / 3.0).sqrt() * self.bend.off_mean().size(),
            spread: self.spread,
        }
    }
}

impl Bend {
    const NONE: Self = Self {
        along: ORIGIN,
        across: ORIGIN,
    };

    fn of(w: V3, n: V3) -> Self {
        Self {
            along: v3(w.x * n.x, w.y * n.y, w.z * n.z),
            across: v3(
                0.5 * (w.y * n.z + w.z * n.y),
                0.5 * (w.x * n.z + w.z * n.x),
                0.5 * (w.x * n.y + w.y * n.x),
            ),
        }
    }

    fn and(self, other: Self) -> Self {
        Self {
            along: self.along + other.along,
            across: self.across + other.across,
        }
    }

    /// The same without the mean of the diagonal, which adds nothing at any place
    fn off_mean(self) -> Self {
        let V3 { x, y, z } = self.along;
        let mean = (x + y + z) / 3.0;
        Self {
            along: v3(x - mean, y - mean, z - mean),
            across: self.across,
        }
    }

    /// The root of the sum of all nine squares
    fn size(self) -> f64 {
        (self.along.dot(self.along) + 2.0 * self.across.dot(self.across)).sqrt()
    }

    /// `d . B d`
    fn at(self, d: V3) -> f64 {
        let squares = v3(d.x * d.x, d.y * d.y, d.z * d.z);
        let mixed = v3(d.y * d.z, d.x * d.z, d.x * d.y);
        self.along.dot(squares) + 2.0 * self.across.dot(mixed)
    }
}

#[cfg(test)]
mod tests;
