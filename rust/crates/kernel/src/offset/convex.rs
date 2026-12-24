//! Pieces of a layer that are the hull of their corners

use crate::bounds::Bounds;
use crate::budget::{Limit, step};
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

/// How many steps of the budget a place in the tree over the facets counts as
const NODE: usize = 4;

impl LayerSpec {
    /// The hull of some points, if it reaches no farther from the triangles of `base` than the
    /// points themselves
    ///
    /// One that bridges a hollow of the surface would leave a thicker wall there, and one around a
    /// whole body would fill it
    pub(super) fn convex_piece(
        self,
        points: &[V3],
        base: &[[V3; 3]],
    ) -> Result<Option<Solid>, Limit> {
        if wraps(base) {
            return Ok(None);
        }
        let Ok(made) = Solid::hull_of_points(points) else {
            return Ok(None);
        };
        let tree = BoxTree::new(base.iter().map(Bounds::of).collect());
        let facets = Surrounding::over(&tree, |t| base[t]);
        let Tolerance { chord, .. } = self.tolerance;
        // smooth faces meet in a corner point that is a little farther away than their planes
        let (widest, bridge) = (self.depth * 1.02 + chord, BRIDGE * chord);
        // most hulls of many triangles are too far off in any case, and this finds out with the
        // first point that is
        if !made.stays_near(&facets, widest + bridge)? {
            return Ok(None);
        }
        let mut stack = Vec::new();
        let most = points.iter().fold(self.depth, |most, &p| {
            most.max(facets.nearest2(p, widest * widest, &mut stack).sqrt())
        });
        let is_near = made.stays_near(&facets, most + bridge)?;
        Ok(is_near.then_some(made))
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
    fn reaches(&self, at: &[V3], limit: f64, stack: &mut Vec<u32>) -> Result<bool, Limit> {
        stack.clear();
        stack.push(0);
        while let Some(i) = stack.pop() {
            step(NODE)?;
            let node = self.nodes[i as usize];
            if at.iter().any(|&p| box_gap2(node.bounds, p) > limit) {
                continue;
            }
            match node.kind {
                TreeKind::Leaf { first, count } => {
                    let row = &self.triangles[TreeKind::leaf(first, count)];
                    let is_near = |t: &[V3; 3]| at.iter().all(|&p| facet_gap2(p, *t) <= limit);
                    if row.iter().any(is_near) {
                        return Ok(true);
                    }
                }
                TreeKind::Branch { right } => stack.extend([right, i + 1]),
            }
        }
        Ok(false)
    }
}

impl Solid {
    /// Whether every place of the surface is at most this far from some facets
    ///
    /// The distance to a single facet is largest at a corner of a triangle. So a triangle with all
    /// corners close to the same facet is proven, and any other one is split
    pub(crate) fn stays_near(&self, facets: &Surrounding, most: f64) -> Result<bool, Limit> {
        let mut stack = Vec::new();
        let limit = most * most * (1.0 + 1e-9);
        // the first point that is too far off decides, and most often one of these is
        for &p in self.points().iter() {
            if !facets.reaches(&[p], limit, &mut stack)? {
                return Ok(false);
            }
        }
        let mut work = Vec::new();
        for own in self.places() {
            work.push(own);
            let mut splits = 0;
            while let Some(x) = work.pop() {
                if facets.reaches(&x, limit, &mut stack)? {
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
                if splits > MOST_SPLITS || !facets.reaches(&[middle], limit, &mut stack)? {
                    return Ok(false);
                }
                work.extend([[from, middle, tip], [middle, to, tip]]);
            }
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::wraps;
    use crate::ids::{Id, Triangle};
    use crate::offset::layer::{Layer, LayerSide, LayerSpec};
    use crate::primitive::{BoxPosition, RingOptions, RoundOptions, block, cylinder, sphere};
    use crate::tolerance::Tolerance;
    use crate::vector::{ORIGIN, v3};

    #[test]
    fn a_piece_around_a_whole_body_does_not_fill_it() {
        let ball = sphere(10.0, RingOptions::default()).unwrap();
        let kept = ball.all_kept();
        let spec = LayerSpec::new(LayerSide::Inside, 2.0, Tolerance::STANDARD).unwrap();
        let l = Layer::new(&ball, &kept, spec).unwrap();
        let p = l.plan();
        // the surface of the hull is close to the ball everywhere, but its middle is 10 mm deep
        let all: Vec<Triangle> = ball.triangles().collect();
        assert!(l.convex_over(&p, &all, 1.0).unwrap().is_none());
        // the one over a single facet is fine
        assert!(
            l.convex_over(&p, &[Triangle::new(0)], 1.0)
                .unwrap()
                .is_some()
        );
        // facets on both sides that cancel each other out exactly
        let part = block(v3(10.0, 10.0, 10.0), BoxPosition::Corner(ORIGIN)).unwrap();
        let over = |least: f64| -> Vec<_> {
            let row = part.triangles().filter(|&t| part.normal(t).z > least);
            row.map(|t| part.triangle(t)).collect()
        };
        assert!(wraps(&over(f64::NEG_INFINITY)) && !wraps(&over(0.0)));
    }

    #[test]
    fn no_piece_over_a_round_is_so_large_that_measuring_it_takes_longer_than_joining() {
        let tolerance = Tolerance::new(0.01, 8.0).unwrap();
        let options = RoundOptions {
            at: v3(20.0, 15.0, -1.0),
            tolerance,
            ..RoundOptions::default()
        };
        let drilled = block(v3(40.0, 30.0, 12.0), BoxPosition::Corner(ORIGIN))
            .unwrap()
            .cut(&cylinder(6.0, 14.0, options).unwrap())
            .unwrap();
        let rim = drilled.edges_at(&[v3(26.0, 15.0, 12.0)]).unwrap();
        let part = drilled.fillet(&rim, 1.5, tolerance).unwrap();
        let kept = part.all_kept();
        let spec = LayerSpec::new(LayerSide::Inside, 2.0, tolerance).unwrap();
        let pieces = Layer::new(&part, &kept, spec).unwrap().pieces().unwrap();
        let most = pieces.iter().map(|piece| piece.triangle_count()).max();
        assert!(most.is_some_and(|most| most < 1000), "{most:?}");
    }

    #[test]
    fn a_facet_is_near_others_only_if_all_of_it_is() {
        let part = block(v3(10.0, 10.0, 10.0), BoxPosition::Corner(ORIGIN)).unwrap();
        // away from the corners, middles and centers of the two facets on top
        let notch = block(v3(1.5, 1.5, 2.0), BoxPosition::Corner(v3(1.0, 6.0, 9.0))).unwrap();
        let notched = part.cut(&notch).unwrap();
        // the middle of the opening is 0.75 mm from its rim
        assert!(!part.stays_near(&notched.facets(), 0.7).unwrap());
        assert!(part.stays_near(&notched.facets(), 0.76).unwrap());
        assert!(notched.stays_near(&part.facets(), 1.01).unwrap());
        assert!(!notched.stays_near(&part.facets(), 0.99).unwrap());
    }
}
