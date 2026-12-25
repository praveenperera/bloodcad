//! Where the walls of a sweep pass through each other, for the error that says so

use super::{Rings, sides_of};
use crate::bounds::Bounds;
use crate::budget::{CURVES, Limit, step};
use crate::facet::{DEEP, Facet, are_folded};
use crate::tolerance::{JOIN, SPECK};
use crate::tree::BoxTree;
use crate::vector::V3;

/// Two shares of a path
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::sweep) struct MeetingPlaces {
    /// The one closer to the start
    pub(in crate::sweep) near: f64,
    pub(in crate::sweep) far: f64,
}

/// A triangle of the walls and the gap between two rings that it lies in
struct WallFacet {
    facet: Facet,
    gap: usize,
}

impl Rings {
    /// The triangles between the rings. The seam of a closed path is left out, as its two rings can
    /// be turned against each other
    fn wall_facets(&self) -> Vec<WallFacet> {
        let mut out = Vec::new();
        for (gap, w) in self.places.windows(2).enumerate() {
            for (i, j) in sides_of(&self.outline) {
                let [a, b, c, d] = [w[0][i], w[0][j], w[1][j], w[1][i]];
                let is_short = (a - c).len() <= (b - d).len();
                let both = if is_short {
                    [[a, b, c], [a, c, d]]
                } else {
                    [[a, b, d], [b, c, d]]
                };
                out.extend(both.map(|t| WallFacet {
                    facet: Facet::new(t, DEEP),
                    gap,
                }));
            }
        }
        out
    }

    /// Two shares of the path at which the walls pass through each other or fold back, if a search
    /// finds such a place. `shares` holds that of every ring
    pub(in crate::sweep) fn meeting(&self, shares: &[f64]) -> Result<Option<MeetingPlaces>, Limit> {
        let walls = self.wall_facets();
        let middle = |f: &WallFacet| (shares[f.gap] + shares[f.gap + 1]) / 2.0;
        let boxes = walls.iter().map(|w| Bounds::of(&w.facet.at)).collect();
        let tree = BoxTree::new(boxes);
        let mut stack = Vec::new();
        let mut found = Vec::new();
        for (own, &room) in walls.iter().zip(&tree.boxes) {
            found.clear();
            tree.collect(room, &mut stack, &mut found);
            step(CURVES + found.len())?;
            let pierced = found
                .iter()
                .map(|&o| &walls[o as usize])
                .find(|o| o.facet.is_pierced_by(&own.facet));
            if let Some(other) = pierced {
                let (p, q) = (middle(own), middle(other));
                return Ok(Some(MeetingPlaces {
                    near: p.min(q),
                    far: p.max(q),
                }));
            }
        }
        let shared = |a: &[V3; 3], b: &[V3; 3]| {
            let meets = |p: &V3| b.iter().filter(|&&q| (*p - q).len() <= JOIN).count();
            a.iter().map(meets).sum::<usize>()
        };
        for (t, own) in walls.iter().enumerate() {
            found.clear();
            tree.collect(tree.boxes[t], &mut stack, &mut found);
            step(CURVES + found.len())?;
            let folds = found.iter().any(|&o| {
                let other = &walls[o as usize].facet.at;
                (o as usize) < t
                    && shared(&own.facet.at, other) == 2
                    && are_folded(own.facet.at, *other, SPECK)
            });
            if folds {
                return Ok(Some(MeetingPlaces {
                    near: middle(own),
                    far: middle(own),
                }));
            }
        }
        Ok(None)
    }
}
