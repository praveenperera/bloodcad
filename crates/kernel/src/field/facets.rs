//! Distances from a place to the triangles of a surface

use crate::bounds::Bounds;
use crate::error::ShapeError;
use crate::field::grid::Grid;
use crate::mesh::Mesh;
use crate::solid::Solid;
use crate::threads::fill_rows;
use crate::tree::{BoxTree, TreeKind};
use crate::vector::V3;
use crate::winding::Surrounding;

impl Solid {
    /// The triangles in the order of a tree over them
    pub(crate) fn facets(&self) -> Surrounding {
        Surrounding::of(self, &self.tree(0.0))
    }
}

impl Mesh {
    /// The triangles in the order of a tree over them
    pub(crate) fn facets(&self) -> Surrounding {
        let triangles: Vec<_> = self.places().collect();
        let boxes = triangles.iter().map(Bounds::of).collect();
        Surrounding::over(&BoxTree::new(boxes), |t| triangles[t])
    }
}

/// The square of the distance from a place to a box, zero inside
#[inline]
pub(crate) fn box_gap2(b: Bounds, p: V3) -> f64 {
    let x = (b.low.x - p.x).max(p.x - b.high.x).max(0.0);
    let y = (b.low.y - p.y).max(p.y - b.high.y).max(0.0);
    let z = (b.low.z - p.z).max(p.z - b.high.z).max(0.0);
    x * x + y * y + z * z
}

/// The square of the distance to a triangle, by the part of it that is nearest (Ericson, Real-Time
/// Collision Detection, 5.1.5)
#[inline]
pub(crate) fn facet_gap2(p: V3, [a, b, c]: [V3; 3]) -> f64 {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return ap.dot(ap);
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return bp.dot(bp);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let e = ap - ab * (d1 / (d1 - d3));
        return e.dot(e);
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return cp.dot(cp);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let e = ap - ac * (d2 / (d2 - d6));
        return e.dot(e);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        let e = bp - (ac - ab) * ((d4 - d3) / (d4 - d3 + d5 - d6));
        return e.dot(e);
    }
    let n = ab.cross(ac);
    let h = ap.dot(n);
    h * h / n.dot(n)
}

impl Surrounding {
    /// Whether a triangle is less than `far` away from a place
    pub(crate) fn is_within(&self, p: V3, far: f64) -> bool {
        far > 0.0 && self.nearest2(p, far * far, &mut Vec::new()) < far * far
    }

    /// The square of the distance to the nearest triangle, or `limit` if none is nearer
    pub(crate) fn nearest2(&self, p: V3, limit: f64, stack: &mut Vec<(f64, u32)>) -> f64 {
        self.near_first(p, limit, stack, |t, best| {
            facet_gap2(p, self.triangles[t]).min(best)
        })
    }

    /// Looks at the triangles near a place, those in the nearest boxes first, as long as their boxes
    /// are nearer than the best square of a distance so far
    ///
    /// `look` takes a triangle and that best one, and returns the new one. The last of them comes
    /// back
    #[inline]
    pub(crate) fn near_first(
        &self,
        p: V3,
        limit: f64,
        stack: &mut Vec<(f64, u32)>,
        mut look: impl FnMut(usize, f64) -> f64,
    ) -> f64 {
        let mut best = limit;
        stack.clear();
        stack.push((0.0, 0));
        while let Some((gap, i)) = stack.pop() {
            if gap >= best {
                continue;
            }
            match self.nodes[i as usize].kind {
                TreeKind::Leaf { first, count } => {
                    for t in TreeKind::leaf(first, count) {
                        best = look(t, best);
                    }
                }
                TreeKind::Branch { right } => {
                    let gap = |k: u32| (box_gap2(self.nodes[k as usize].bounds, p), k);
                    let (a, b) = (gap(i + 1), gap(right));
                    // the nearer half comes off the stack first, so the other one is often skipped
                    let (far, near) = if a.0 <= b.0 { (b, a) } else { (a, b) };
                    stack.extend([far, near].into_iter().filter(|half| half.0 < best));
                }
            }
        }
        best
    }

    /// Finds all triangles up to a squared distance of `limit`. Stops with `false` once there are
    /// more than `most`
    pub(crate) fn collect_near(
        &self,
        p: V3,
        limit: f64,
        most: usize,
        stack: &mut Vec<u32>,
        found: &mut Vec<usize>,
    ) -> bool {
        stack.clear();
        stack.push(0);
        while let Some(i) = stack.pop() {
            let node = self.nodes[i as usize];
            if box_gap2(node.bounds, p) > limit {
                continue;
            }
            match node.kind {
                TreeKind::Leaf { first, count } => {
                    let row = TreeKind::leaf(first, count);
                    found.extend(row.filter(|&t| facet_gap2(p, self.triangles[t]) <= limit));
                    if found.len() > most {
                        return false;
                    }
                }
                TreeKind::Branch { right } => stack.extend([right, i + 1]),
            }
        }
        true
    }

    /// The distance to the nearest triangle at every place of a grid. Places farther away than
    /// `far` get `far`, which is much faster
    pub(crate) fn distances_on(&self, grid: Grid, far: f64) -> Result<Vec<f32>, ShapeError> {
        let mut values = vec![0f32; grid.samples()];
        fill_rows(&mut values, grid.count[0], |r, out| {
            let mut stack = Vec::new();
            let mut last = f64::INFINITY;
            for (value, p) in out.iter_mut().zip(grid.row(r)) {
                // one step along the row can add no more than its length
                let most = ((last + grid.cell) * 1.000001).min(far);
                last = self.nearest2(p, most * most, &mut stack).sqrt();
                *value = last as f32;
            }
        })?;
        Ok(values)
    }
}
