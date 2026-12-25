//! Sorts loops into outlines with their holes

use crate::bounds::{Bounds, Bounds2};
use crate::budget::step;
use crate::curve::by_place;
use crate::error::{ShapeError, ShapeErrorKind::Unclear};
use crate::path::Loop;
use crate::profile::Profile;
use crate::tree::BoxTree;
use crate::vector::V2;

/// Finds the loops whose boxes hold a point
pub(super) struct LoopFinder {
    tree: BoxTree,
    stack: Vec<u32>,
    found: Vec<u32>,
}

impl LoopFinder {
    pub(super) fn new<'a>(loops: impl Iterator<Item = &'a Loop>) -> Self {
        Self {
            tree: BoxTree::new(loops.map(|l| l.bounds().flat()).collect()),
            stack: Vec::new(),
            found: Vec::new(),
        }
    }

    /// Their numbers in the order of the tree
    pub(super) fn around(&mut self, p: V2) -> &mut [u32] {
        let place: Bounds = Bounds2::around(p).flat();
        self.found.clear();
        self.tree.collect(place, &mut self.stack, &mut self.found);
        &mut self.found
    }
}

/// Sorts loops into outlines with their holes. Outlines run counterclockwise and holes clockwise
pub(super) fn gather_profiles(loops: Vec<Loop>) -> Result<Vec<Profile>, ShapeError> {
    /// An outline with its number among the loops
    struct Outline {
        area: f64,
        at: usize,
        outline: Loop,
        holes: Vec<Loop>,
    }
    let mut outlines = Vec::new();
    let mut holes = Vec::new();
    for (at, outline) in loops.into_iter().enumerate() {
        let area = outline.area();
        if area > 0.0 {
            outlines.push(Outline {
                area,
                at,
                outline,
                holes: Vec::new(),
            });
        } else {
            holes.push(outline);
        }
    }
    // the smallest outline around a hole is the one it belongs to
    outlines.sort_by(|a, b| by_place(&a.area, &b.area));
    let mut finder = LoopFinder::new(outlines.iter().map(|o| &o.outline));
    for h in holes {
        let p = h.curves()[0].at(0.5);
        let around = finder.around(p);
        around.sort_unstable();
        let mut home = None;
        for &k in around.iter() {
            let outline = &outlines[k as usize].outline;
            step(outline.curves().len())?;
            if outline.winds_around(p)? != 0 {
                home = Some(k as usize);
                break;
            }
        }
        let home = home.ok_or(Unclear.in_sketch(p))?;
        outlines[home].holes.push(h);
    }
    // in the order in which the outlines were found, which follows the operands
    outlines.sort_by_key(|o| o.at);
    outlines
        .into_iter()
        .map(|o| Profile::with_holes(o.outline, o.holes))
        .collect()
}
