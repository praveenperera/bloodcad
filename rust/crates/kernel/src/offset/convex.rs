//! Pieces of a layer that are the hull of their corners

use crate::bounds::Bounds;
use crate::field::facets::{box_gap2, facet_gap2};
use crate::offset::layer::LayerSpec;
use crate::solid::Solid;
use crate::tolerance::Tolerance;
use crate::tree::{BoxTree, TreeKind};
use crate::vector::{ORIGIN, V3};
use crate::winding::Surrounding;

/// How far a piece may bridge a hollow of the surface, as a share of the tolerance
const BRIDGE: f64 = 0.2;

/// A triangle is split at most this often before it counts as too far off. One that lies flat
/// across many others takes the most, up to 80,000 in a housing of 90 mm
const MOST_SPLITS: usize = 200_000;

impl LayerSpec {
    /// The hull of some points, if it reaches no farther from the triangles of `base` than the
    /// points themselves
    ///
    /// One that bridges a hollow of the surface would leave a thicker wall there, and one around a
    /// whole body would fill it
    pub(super) fn convex_piece(self, points: &[V3], base: &[[V3; 3]]) -> Option<Solid> {
        if wraps(base) {
            return None;
        }
        let made = Solid::hull_of_points(points).ok()?;
        let tree = BoxTree::new(base.iter().map(Bounds::of).collect());
        let facets = Surrounding::over(&tree, |t| base[t]);
        let Tolerance { chord, .. } = self.tolerance;
        // smooth faces meet in a corner point that is a little farther away than their planes
        let (widest, bridge) = (self.depth * 1.02 + chord, BRIDGE * chord);
        // most hulls of many triangles are too far off in any case, and this finds out with the
        // first point that is
        if !made.stays_near(&facets, widest + bridge) {
            return None;
        }
        let mut stack = Vec::new();
        let most = points.iter().fold(self.depth, |most, &p| {
            most.max(facets.nearest2(p, widest * widest, &mut stack).sqrt())
        });
        made.stays_near(&facets, most + bridge).then_some(made)
    }
}

/// Whether triangles reach so far around a body that some face away from most of the others
fn wraps(base: &[[V3; 3]]) -> bool {
    let ways: Vec<V3> = base
        .iter()
        .map(|&[a, b, c]| (b - a).cross(c - a).unit())
        // an edge stands for a triangle without an area
        .filter(|n| n.len() > 0.0)
        .collect();
    if ways.is_empty() {
        return false;
    }
    let sum = ways.iter().fold(ORIGIN, |sum, &n| sum + n);
    // the last tenth leaves room for a half round and the triangles beside it
    sum.len() < 1e-6 * ways.len() as f64 || ways.iter().any(|w| w.dot(sum) < -0.1 * sum.len())
}

impl Surrounding {
    /// Whether one of the triangles is within a squared distance of all these places
    fn reaches(&self, at: &[V3], limit: f64, stack: &mut Vec<u32>) -> bool {
        stack.clear();
        stack.push(0);
        while let Some(i) = stack.pop() {
            let node = self.nodes[i as usize];
            if at.iter().any(|&p| box_gap2(node.bounds, p) > limit) {
                continue;
            }
            match node.kind {
                TreeKind::Leaf { first, count } => {
                    let row = &self.triangles[TreeKind::leaf(first, count)];
                    let is_near = |t: &[V3; 3]| at.iter().all(|&p| facet_gap2(p, *t) <= limit);
                    if row.iter().any(is_near) {
                        return true;
                    }
                }
                TreeKind::Branch { right } => stack.extend([right, i + 1]),
            }
        }
        false
    }
}

impl Solid {
    /// Whether every place of the surface is at most this far from some facets
    ///
    /// The distance to a single facet is largest at a corner of a triangle. So a triangle with all
    /// corners close to the same facet is proven, and any other one is split
    pub(crate) fn stays_near(&self, facets: &Surrounding, most: f64) -> bool {
        let mut stack = Vec::new();
        let limit = most * most * (1.0 + 1e-9);
        // the first point that is too far off decides, and most often one of these is
        if self
            .points()
            .iter()
            .any(|&p| !facets.reaches(&[p], limit, &mut stack))
        {
            return false;
        }
        let mut work = Vec::new();
        for own in self.places() {
            work.push(own);
            let mut splits = 0;
            while let Some(x) = work.pop() {
                if facets.reaches(&x, limit, &mut stack) {
                    continue;
                }
                let [ab, bc, ca] = [0, 1, 2].map(|i| (x[(i + 1) % 3] - x[i]).len());
                let i = if ab >= bc && ab >= ca {
                    0
                } else if bc >= ca {
                    1
                } else {
                    2
                };
                let (from, to, tip) = (x[i], x[(i + 1) % 3], x[(i + 2) % 3]);
                let middle = (from + to) * 0.5;
                splits += 1;
                if splits > MOST_SPLITS || !facets.reaches(&[middle], limit, &mut stack) {
                    return false;
                }
                work.extend([[from, middle, tip], [middle, to, tip]]);
            }
        }
        true
    }
}
