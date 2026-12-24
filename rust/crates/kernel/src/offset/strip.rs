//! Covers the layer over a tight round with as few convex pieces as it takes

use std::collections::HashSet;

use crate::ids::{Side, Triangle};
use crate::offset::error::OffsetError;
use crate::offset::layer::Layer;
use crate::offset::plan::LayerPlan;
use crate::solid::Solid;

/// A piece is done when this many triangles beside it did not fit in a row
const MOST_MISSES: usize = 12;

/// A piece with this many triangles does not grow any more
///
/// To measure a hull takes about as long as its number of triangles squared, since all of them are
/// equally far from the middle of the round. Joining two pieces is faster
const ENOUGH_IN_STRIP: usize = 64;

/// The neighbors that a piece may grow to
struct Growth<'a> {
    left: &'a HashSet<Triangle>,
    /// Those that did not fit into this piece
    refused: &'a HashSet<Triangle>,
    /// Sides that must not be crossed
    walls: Option<&'a HashSet<Side>>,
}

impl Layer<'_> {
    /// Covers the triangles of a patch
    ///
    /// A strip across the round is a wedge, however many triangles it has. So a piece grows from
    /// triangle to triangle until its hull would bridge a hollow. `share` is the part of the depth
    /// that the pieces reach
    pub(super) fn strips(
        self,
        p: &LayerPlan,
        patch: &[Triangle],
        share: f64,
        out: &mut Vec<Solid>,
    ) -> Result<(), OffsetError> {
        if let Some(made) = self.convex_over(p, patch, share) {
            out.push(made);
            return Ok(());
        }
        let mut left: HashSet<Triangle> = patch.iter().copied().collect();
        let along = self.along_round(p, patch, share);
        for &first in patch {
            if !left.remove(&first) {
                continue;
            }
            let mut row = vec![first];
            let Some(mut made) = self.convex_over(p, &row, share) else {
                self.narrow_slab(p, first, out);
                continue;
            };
            let mut refused = HashSet::new();
            // each hull costs as much as the whole piece, so as many triangles as fitted last time
            // come at once
            let mut step = 1;
            // first only across the round. Most neighbors along it do not fit, and each would take
            // a hull to find out
            let mut walls = Some(&along);
            let mut misses = 0;
            while misses < MOST_MISSES && row.len() < ENOUGH_IN_STRIP {
                let growth = Growth {
                    left: &left,
                    refused: &refused,
                    walls,
                };
                let more = self.beside(&row, &growth, step);
                if more.is_empty() {
                    if walls.is_none() {
                        break;
                    }
                    walls = None;
                    step = 1;
                    misses = 0;
                    continue;
                }
                let had = row.len();
                row.extend(&more);
                if let Some(larger) = self.convex_over(p, &row, share) {
                    made = larger;
                    for t in &more {
                        left.remove(t);
                    }
                    step *= 2;
                    misses = 0;
                } else {
                    row.truncate(had);
                    if let &[one] = &more[..] {
                        refused.insert(one);
                        misses += 1;
                    }
                    step = (more.len() / 2).max(1);
                }
            }
            out.push(made);
        }
        Ok(())
    }

    /// The sides whose other triangle lies farther along the round, and not across it
    pub(super) fn along_round(
        self,
        p: &LayerPlan,
        patch: &[Triangle],
        share: f64,
    ) -> HashSet<Side> {
        let is_along = |&h: &Side| {
            self.is_joined(h)
                && (self.folds(p, h, share) || self.folds(p, self.solid.pair()[h], share))
        };
        let sides = patch.iter().flat_map(|t| t.sides());
        sides.filter(is_along).collect()
    }

    /// Whether a side loses more of its length up to a share of the depth than the other two sides
    /// of its triangle
    ///
    /// The triangles beyond it lie farther along the round, and the ones over the other sides
    /// across it
    fn folds(self, p: &LayerPlan, h: Side, share: f64) -> bool {
        let left = self.length_left(p, h, share);
        left < self.length_left(p, h.after(), share)
            && left < self.length_left(p, h.before(), share)
    }

    /// The length of a side at a share of the depth, over the one it has on the surface
    fn length_left(self, p: &LayerPlan, h: Side, share: f64) -> f64 {
        let s = self.solid;
        let up = (p.far[p.at_end(h)] - p.far[p.at_start(h)]) * share;
        let side = s.corner(h.after()) - s.corner(h);
        (side + up).len() / side.len()
    }

    /// Up to `most` triangles that lie next to a row of them, the closest to its start first
    fn beside(self, row: &[Triangle], growth: &Growth<'_>, most: usize) -> Vec<Triangle> {
        let mut work = row.to_vec();
        let mut known = HashSet::new();
        let mut at = 0;
        while let Some(&t) = work.get(at) {
            at += 1;
            for h in t.sides() {
                let next = self.beyond(h);
                if !self.is_joined(h)
                    || !growth.left.contains(&next)
                    || growth.refused.contains(&next)
                    || growth.walls.is_some_and(|walls| walls.contains(&h))
                    || !known.insert(next)
                {
                    continue;
                }
                work.push(next);
                if work.len() == row.len() + most {
                    return work.split_off(row.len());
                }
            }
        }
        work.split_off(row.len())
    }

    /// The layer over some triangles as one convex piece, if it is one
    pub(super) fn convex_over(self, p: &LayerPlan, row: &[Triangle], share: f64) -> Option<Solid> {
        let s = self.solid;
        let mut ends = Vec::new();
        // triangles around a point share its corners
        let (mut near, mut far) = (HashSet::new(), HashSet::new());
        for h in row.iter().flat_map(|t| t.sides()) {
            let place = p.place(h);
            if near.insert(place) {
                ends.push(s.corner(h) + p.near[place]);
            }
            for place in [p.at_start(h), p.at_end(h.before())] {
                if far.insert(place) {
                    ends.push(s.corner(h) + p.far[place] * share);
                }
            }
        }
        let base: Vec<_> = row.iter().map(|&t| s.triangle(t)).collect();
        self.spec.convex_piece(&ends, &base)
    }
}
