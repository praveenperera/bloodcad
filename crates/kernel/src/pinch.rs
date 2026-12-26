//! Places where two sides of a solid come close, seen from above
//!
//! A level cut shows how wide a wall is at one height. This finds candidate starting places from
//! the solid itself without judging whether a place is a wall, a tip, or a rib. For two faces the
//! least distance between their slices is a convex function of the height, as each face is convex,
//! so its minimum height interval is found without steps that could miss it

mod between;
mod rod;
mod sides;
mod valley;

use std::collections::BTreeMap;

use crate::bounds::Bounds;
use crate::budget::{Limit, step};
use crate::ids::{Id, Side, Triangle};
use crate::solid::Solid;
use crate::tree::{BoxTree, TreeKind};
use crate::vector::{V2, V3, v3};

use between::{Between, Pair};
use sides::{Sides, Wall};

/// Sides face each other when their slices are parallel within 15 degrees, as for the strokes of a
/// [`Drawing`](crate::Drawing)
const FACING: f64 = 0.965_925_826_289_068_3;

/// How far the unit normals of such sides are from being opposite at most, which is twice the sine
/// of 7.5 degrees. A little more, as it only sorts out
const NEARLY_OPPOSITE: f64 = 0.2611;

/// Widths closer than this are the same, in mm
const SAME: f64 = 1e-6;

/// So many pairs of sides are kept. A part with more is too thin all over
const MOST_PAIRS: usize = 300_000;

/// Which boundary elements of a solid produced a candidate [`ThinStart`]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ThinOrigin {
    /// Two opposing faces (sorted triangle indices)
    Faces([Triangle; 2]),
    /// An inward-pointing rising edge facing a face
    CornerFace {
        /// Sorted triangle indices adjacent to the inward-pointing edge
        corner: [Triangle; 2],
        /// Triangle index of the opposing face
        face: Triangle,
    },
    /// A closed slim cross-section loop
    Section {
        /// Representative triangle index on this closed section
        face: Triangle,
    },
}

/// A candidate thin place found in a solid, seen from above
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThinStart {
    /// A lower bound on the local pair or rod width at this place, in mm
    pub width: f64,
    /// The seed of a level cut, which can lie in air if another surface intervenes
    pub at: V3,
    /// The valid height interval `[low, high]` where this candidate exists
    pub heights: [f64; 2],
    /// The boundary elements of the solid that define this candidate
    pub origin: ThinOrigin,
}

/// All candidate thin places that [`Solid::thin_starts`] found
#[derive(Clone, Debug, PartialEq)]
pub struct ThinStarts {
    /// Sorted deterministically from narrowest to widest
    pub starts: Vec<ThinStart>,
    /// Whether the search looked everywhere without hitting a cap
    pub is_whole: bool,
}

impl Solid {
    /// Candidate places where level cuts have to look for thin material
    ///
    /// Searches for opposing faces, inward corners and slim sections below the given width, in mm,
    /// at heights of at least `from`. A start is a candidate for measurement. An incomplete search
    /// can still give starts, but an empty result then says nothing about the width
    ///
    /// Excluded are
    ///
    /// - faces within a millionth of level, which are no sides
    /// - pairs of floor or roof faces leaning less than 45 degrees from level, one up and one down
    pub fn thin_starts(&self, below: f64, from: f64) -> Result<ThinStarts, Limit> {
        let sides = Sides::of(self, from);
        let mut found = PairSearch {
            sides: &sides,
            below,
            max_pairs: MOST_PAIRS,
            pairs: BTreeMap::new(),
            is_whole: true,
        };
        found.faces()?;
        found.corners()?;
        let mut raw = valley::raw(&sides, found.pairs, below)?;
        let rod_whole = rod::starts(&sides, below, &mut raw)?;
        let starts = valley::dedup(raw);
        Ok(ThinStarts {
            starts,
            is_whole: found.is_whole && rod_whole,
        })
    }
}

/// Looks for pairs of sides with thin material between them
struct PairSearch<'a> {
    sides: &'a Sides<'a>,
    below: f64,
    max_pairs: usize,
    pairs: BTreeMap<Pair, Between>,
    is_whole: bool,
}

impl PairSearch<'_> {
    /// Pairs of faces that face each other
    fn faces(&mut self) -> Result<(), Limit> {
        let sides = self.sides;
        // each grown by half of the width, and only along the level, where it counts
        let half = 0.5 * self.below;
        let (faces, boxes): (Vec<Triangle>, Vec<Bounds>) = sides
            .solid
            .triangles()
            .filter(|&t| sides.normals[t].is_some())
            .map(|t| (t, spread(&sides.solid.triangle(t), half)))
            .unzip();
        let tree = BoxTree::new(boxes);
        let normals = normals_below(&tree, |i| sides.level(faces[i]));
        let is_apart = |i: usize, j: usize| {
            let (a, b) = (normals[i], normals[j]);
            let back = Bounds {
                low: b.high * -1.0,
                high: b.low * -1.0,
            };
            !a.grown(NEARLY_OPPOSITE).touches(back)
        };
        tree.any_meeting_unless(is_apart, |i, j| {
            let (a, b) = (faces[i], faces[j]);
            if sides.level(a).dot(sides.level(b)) <= -FACING {
                step(20)?;
                self.add(Pair(a.min(b), Wall::Face(a.max(b))));
            }
            Ok(!self.is_whole)
        })?;
        Ok(())
    }

    /// Edges that point into the material, with the faces beside them
    ///
    /// Only those that bend by more than 15 degrees seen from above. With less, one of the two
    /// faces at the edge is within 7.5 degrees of what is across, so it is in a pair of its own
    fn corners(&mut self) -> Result<(), Limit> {
        if !self.is_whole {
            return Ok(());
        }
        let sides = self.sides;
        let corners: Vec<Side> = sides.sharp_corners().collect();
        if corners.is_empty() {
            return Ok(());
        }
        let tree = BoxTree::new(sides.solid.places().map(|t| Bounds::of(&t)).collect());
        let (mut stack, mut near) = (Vec::new(), Vec::new());
        for h in corners {
            let ends = [sides.solid.corner(h), sides.solid.corner(h.after())];
            tree.neighbors(spread(&ends, self.below), &mut stack, &mut near);
            step(20 * near.len())?;
            for t in near.iter().map(|&t| Triangle::new(t as usize)) {
                if !self.is_whole {
                    return Ok(());
                }
                let is_own = t == h.triangle() || t == sides.solid.pair()[h].triangle();
                if !is_own && sides.normals[t].is_some() {
                    self.add(Pair(t, Wall::Corner(h)));
                }
            }
        }
        Ok(())
    }

    fn add(&mut self, walls: Pair) {
        if let Some(pair) = Between::of(self.sides, walls, self.below) {
            if self.pairs.len() >= self.max_pairs {
                self.is_whole = false;
                return;
            }
            self.pairs.insert(walls, pair);
        }
    }
}

/// A box around points that is larger by so much along the level
fn spread(points: &[V3], by: f64) -> Bounds {
    let b = Bounds::of(points);
    let by = v3(by, by, 0.0);
    Bounds {
        low: b.low - by,
        high: b.high + by,
    }
}

/// The box around the level normals of all faces below each node of a tree
fn normals_below(tree: &BoxTree, normal: impl Fn(usize) -> V2) -> Vec<Bounds> {
    let mut out = vec![Bounds::NONE; tree.nodes.len()];
    // the children of a node have higher numbers
    for (i, node) in tree.nodes.iter().enumerate().rev() {
        out[i] = match node.kind {
            TreeKind::Branch { right } => out[i + 1].join(out[right as usize]),
            TreeKind::Leaf { first, count } => tree.order[TreeKind::leaf(first, count)]
                .iter()
                .fold(Bounds::NONE, |b, &t| {
                    b.with(normal(t as usize).at_height(0.0))
                }),
        };
    }
    out
}

#[cfg(test)]
mod tests;
