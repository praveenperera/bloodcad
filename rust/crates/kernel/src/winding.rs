//! How often a surface surrounds a place

use std::f64::consts::PI;

use crate::ids::Id;
use crate::ids::Triangle;
use crate::solid::{Solid, solid_angle};
use crate::tree::{BoxTree, TreeKind, TreeNode};
use crate::vector::{ORIGIN, V3};

/// The triangles below a node of the tree as one
#[derive(Clone, Copy, Debug)]
struct Moment {
    center: V3,
    normal: V3,
    area: f64,
    radius: f64,
}

/// All triangles of a surface in the order of a tree over them, summed up at every node
#[derive(Clone, Debug)]
pub(crate) struct Surrounding {
    pub(crate) triangles: Vec<[V3; 3]>,
    pub(crate) nodes: Vec<TreeNode>,
    moments: Vec<Moment>,
}

/// A group of triangles this many times farther away than it is wide counts as one
const FAR_VIEW: f64 = 3.0;

impl Surrounding {
    /// Takes a tree over the triangles of the solid
    pub(crate) fn of(s: &Solid, tree: &BoxTree) -> Self {
        Self::over(tree, |t| s.triangle(Triangle::new(t)))
    }

    /// Takes any triangles, by their numbers in a tree over them
    pub(crate) fn over(tree: &BoxTree, triangle: impl Fn(usize) -> [V3; 3]) -> Self {
        let triangles: Vec<_> = tree.order.iter().map(|&t| triangle(t as usize)).collect();
        let blank = Moment {
            center: ORIGIN,
            normal: ORIGIN,
            area: 0.0,
            radius: 0.0,
        };
        let mut moments = vec![blank; tree.nodes.len()];
        // the children of a node come after it
        for (i, node) in tree.nodes.iter().enumerate().rev() {
            let (mut normal, mut sum, mut area) = (ORIGIN, ORIGIN, 0.0);
            match node.kind {
                TreeKind::Leaf { first, count } => {
                    for &[a, b, c] in &triangles[TreeKind::leaf(first, count)] {
                        let n = (b - a).cross(c - a) * 0.5;
                        normal = normal + n;
                        sum = sum + (a + b + c) * (n.len() / 3.0);
                        area += n.len();
                    }
                }
                TreeKind::Branch { right } => {
                    for m in [moments[i + 1], moments[right as usize]] {
                        normal = normal + m.normal;
                        sum = sum + m.center * m.area;
                        area += m.area;
                    }
                }
            }
            let room = node.bounds;
            let center = if area > 0.0 {
                sum * (1.0 / area)
            } else {
                room.center()
            };
            moments[i] = Moment {
                center,
                normal,
                area,
                radius: (center - room.low).high(room.high - center).len(),
            };
        }
        Self {
            triangles,
            nodes: tree.nodes.clone(),
            moments,
        }
    }

    /// The winding number of a place: 1 inside and 0 outside of a closed surface that faces out.
    /// Far groups of triangles count as one
    pub(crate) fn winding(&self, p: V3, stack: &mut Vec<u32>) -> f64 {
        let mut sum = 0.0;
        stack.clear();
        stack.push(0);
        while let Some(i) = stack.pop() {
            let m = &self.moments[i as usize];
            let d = m.center - p;
            let far = d.len();
            if far > FAR_VIEW * m.radius {
                sum += m.normal.dot(d) / (far * far * far);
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
        sum / (4.0 * PI)
    }
}
