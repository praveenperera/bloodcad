//! Heights at which the material between the sides of a solid is thinnest, seen from above
//!
//! A level cut shows how wide a wall is at one height. This finds the heights where that is worth a
//! look, from the solid itself. For two faces the least distance between their slices is a convex
//! function of the height, as each face is convex. So it falls to one lowest height and rises after
//! it, and that height is found without steps that could miss it

mod between;
mod extent;
mod rod;
mod sides;
mod valley;

use std::collections::HashMap;

use crate::bounds::Bounds;
use crate::budget::{Limit, step};
use crate::ids::{Id, Side, Triangle};
use crate::solid::Solid;
use crate::tree::{BoxTree, TreeKind};
use crate::vector::{V2, V3, v3};

use between::Between;
use sides::{Sides, Wall};

/// Sides face each other when their slices are parallel within 15 degrees, as for the strokes of a
/// [`Drawing`](crate::Drawing)
const FACING: f64 = 0.965_925_826_289_068_3;

/// How far the unit normals of such sides are from being opposite at most, which is twice the sine
/// of 7.5 degrees. A little more, as it only sorts out
const NEARLY_OPPOSITE: f64 = 0.2611;

/// Two sides that part by less than this for each mm of height are those of a wall, and others end
/// in a tip or a neck. These are 8 degrees between them
const WALL: f64 = 0.14;

/// Widths closer than this are the same, in mm
const SAME: f64 = 1e-6;

/// So many pairs of sides are kept. A part with more is too thin all over
const MOST_PAIRS: usize = 1_000_000;

/// What the sides of a [`Pinch`] do at the height where they are closest
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinchKind {
    /// Both stand upright, so that no height is thinner than another
    Upright,
    /// The material is wider above and below, or goes on into something else
    Waist,
    /// The edge of a blade. They close to nothing, with only air beyond, by at most 0.14 mm for each mm
    /// of height
    Edge,
    /// The edge of a ridge. They close to nothing, with only air beyond, and open by more than 0.14 mm
    /// for each mm of height. That holds for all of its `reach`, as what opens more slowly is a wall
    /// with a pinch of its own
    Tip,
    /// Two faces of a floor, roof or inlay that lean by less than 45 degrees from level, one looking up
    /// and one down
    Floor,
}

/// Material between two sides at the height where it is thinnest
#[derive(Clone, Debug, PartialEq)]
pub struct Pinch {
    /// The least distance between the sides, seen from above. A stroke between them is at least this
    /// wide, and at most 1 percent wider
    pub width: f64,
    /// Where that is, for a cut. It can be a little beside the thinnest height, where a cut meets no
    /// corner
    pub place: ThinPlace,
    /// The thinnest places at the heights beside it that were asked for, nearest first, as far as the same
    /// material is still too thin there. None for a [`PinchKind::Tip`]
    pub beside: Vec<ThinPlace>,
    /// The heights around it at which the same material stays thinner than what was asked for
    pub reach: [f64; 2],
    /// What its sides do there
    pub kind: PinchKind,
    /// How far the thin material around it goes on
    pub extent: ThinExtent,
}

/// How far thin material goes on around a [`Pinch`]. All of it counts that is thinner than what was
/// asked for and that one can reach from there without a wider place on the way
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ThinExtent {
    /// It is higher than what was asked for, or it gets wide both above and below. So is each pinch for which
    /// that makes no difference: an upright one, a rod, or a [`PinchKind::Tip`] that gets wide
    Wall,
    /// It is only between these two heights, which are closer than what was asked for. One way from there
    /// it gets wide or stands on something, and the other way is only air
    Crest([f64; 2]),
    /// The same, but the other way it stands on something or hangs from it, as a rod that lies on a
    /// plate
    Foot([f64; 2]),
    /// It gets wide nowhere, and stands on nothing that is. This is its widest place
    Whole(ThinPlace),
}

/// A place in thin material
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThinPlace {
    /// How wide the material is there, seen from above
    pub width: f64,
    /// The middle of it
    pub at: V3,
    /// What it ends at in a level cut there
    pub ends: ThinEnds,
}

/// What thin material ends at in a level cut
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ThinEnds {
    /// Two sides that face each other, by the ends of each. Both ends of a corner are one place
    Between([[V2; 2]; 2]),
    /// The outline of a slim rod, no farther than this from the middle
    Around(f64),
}

/// What [`Solid::pinches`] looks for
#[derive(Clone, Copy, Debug)]
pub struct PinchSearch<'a> {
    /// Material whose sides are closer than this is thin, in mm
    pub below: f64,
    /// Nothing under this height counts
    pub from: f64,
    /// So far above and below the thinnest height of each material it is looked at again, from near to
    /// far, in mm
    pub beside: &'a [f64],
    /// Thin material that is less high than this can be a [`ThinExtent::Crest`] or a
    /// [`ThinExtent::Foot`], in mm
    pub rim: f64,
}

/// All that [`Solid::pinches`] finds
#[derive(Clone, Debug, PartialEq)]
pub struct Pinches {
    /// From the thinnest on
    pub all: Vec<Pinch>,
    /// Whether the search looked everywhere. Without that nobody can say that a part has no thin
    /// wall
    pub is_whole: bool,
}

impl Solid {
    /// The heights at which level cuts have to look for thin material
    ///
    /// **What it promises**, when `is_whole` is true. Take any height and any stroke in the level
    /// cut there whose width w is less than `below`, as
    /// [`Drawing::stroke_below`](crate::Drawing::stroke_below) finds them. Then one can go up or
    /// down from it, always between two sides of which each touches the one before, and never
    /// getting wider, to the height of a [`Pinch`] whose `width` is not above w + 0.00001 mm and
    /// whose `reach` holds the height of the stroke. For heights from `from` on this holds because
    ///
    /// - such a stroke lies between two faces that face each other within 15 degrees, or between a
    ///   corner that points into the material and a face. All pairs of both kinds are looked at
    /// - the distance of a pair is convex over the heights that both have. A pair that is lowest at
    ///   the end of a face goes on in the pair of the next face, which is no wider there
    /// - a pair that parts by less than 0.14 mm for each mm of height is a wall, and goes on only
    ///   into another wall. So a wall below a sharp ridge is not lost with the ridge
    /// - an area with no two sides that face each other, as the cut through a rod with three sides,
    ///   has the largest circle in it as its stroke. The radius of that is a concave function of
    ///   the height between two corners, so it is least at one of them. It is asked 0.0001 mm beside
    ///   each corner
    ///
    /// Not in it are
    ///
    /// - the sharp ends of a stroke within the cut, where two faces meet along an edge that goes
    ///   up, since a drawing does not count them either
    /// - the last 0.7 mm of a point in which no two sides face each other. It is asked how wide it
    ///   is that far from its end
    /// - faces within a millionth of level, which are no sides
    /// - how thick a level sheet, a floor or a web that lies flat is. Nothing here looks at that
    pub fn pinches(&self, search: PinchSearch<'_>) -> Result<Pinches, Limit> {
        let below = search.below;
        let t0 = std::time::Instant::now();
        let sides = Sides::of(self, search.from);
        let mut found = PairSearch {
            sides: &sides,
            below,
            pairs: HashMap::new(),
            is_whole: true,
        };
        found.faces()?;
        let t1 = std::time::Instant::now();
        found.corners()?;
        let t2 = std::time::Instant::now();
        let n = found.pairs.len();
        let mut all = valley::bottoms(&sides, found.pairs, search)?;
        let t3 = std::time::Instant::now();
        let is_whole = rod::pinches(&sides, below, &mut all)? && found.is_whole;
        if std::env::var("RIMDEBUG").is_ok() {
            let ms = |a: std::time::Instant, b: std::time::Instant| (b - a).as_secs_f64() * 1e3;
            println!(
                "SEARCH pairs {n} faces {:.1} corners {:.1} valleys {:.1} rods {:.1}",
                ms(t0, t1),
                ms(t1, t2),
                ms(t2, t3),
                t3.elapsed().as_secs_f64() * 1e3
            );
        }
        all.sort_by(|a, b| {
            a.width
                .total_cmp(&b.width)
                .then(a.place.at.z.total_cmp(&b.place.at.z))
        });
        Ok(Pinches { all, is_whole })
    }
}

/// Looks for pairs of sides with thin material between them
struct PairSearch<'a> {
    sides: &'a Sides<'a>,
    below: f64,
    pairs: HashMap<[Wall; 2], Between>,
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
            if sides.level(a).dot(sides.level(b)) <= -FACING && !sides.share_rising_edge(a, b) {
                step(20)?;
                self.add([Wall::Face(a), Wall::Face(b)]);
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
                let is_own = t == h.triangle() || t == sides.solid.pair()[h].triangle();
                if !is_own && sides.normals[t].is_some() {
                    self.add([Wall::Corner(h), Wall::Face(t)]);
                }
            }
        }
        Ok(())
    }

    fn add(&mut self, walls: [Wall; 2]) {
        if let Some(pair) = Between::of(self.sides, walls, self.below) {
            if self.pairs.len() >= MOST_PAIRS {
                self.is_whole = false;
                return;
            }
            self.pairs.insert(pair.walls, pair);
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
