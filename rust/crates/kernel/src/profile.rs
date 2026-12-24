//! The area inside an outline and outside of its holes

use crate::affine::Affine2;
use crate::bounds::{Bounds, Bounds2};
use crate::budget::{CURVES, step};
use crate::curve::{Curve, MEET};
use crate::error::{
    Excess, ShapeError,
    ShapeErrorKind::{SelfCrossing, StrayHole, TooFine, TooManyPoints},
};
use crate::path::Loop;
use crate::region::Region;
use crate::tolerance::{MOST_DRAWN, MOST_POINTS, Tolerance};
use crate::tree::BoxTree;
use crate::vector::V2;

/// An outline with holes. The outline runs counterclockwise and holes clockwise
///
/// The loops do not cross or touch when curves are cut into facets by the standard tolerance. Where
/// such facets cross but the curves do not, up to 32 times as many are tried, so thin strips
/// between curves work. Curves that cross by less than the 0.01 mm chord can still pass where their
/// facets do not. A sweep looks again with its own tolerance, and fails with `SelfCrossing` instead
/// of building a damaged solid
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    loops: Vec<Loop>,
}

/// How many facets each curve of each loop gets
pub(crate) type FacetCounts = Vec<Vec<usize>>;

/// A region, and how many facets each curve got in it. A thin strip gets more than
/// `Profile::facets` says
pub(crate) struct Faceted {
    pub(crate) shape: Region,
    pub(crate) facets: FacetCounts,
}

impl Profile {
    /// The area inside an outline
    pub fn new(outline: Loop) -> Result<Self, ShapeError> {
        Self::with_holes(outline, Vec::new())
    }

    /// The area inside an outline and outside of its holes. The direction of the loops does not
    /// matter
    pub fn with_holes(outline: Loop, holes: Vec<Loop>) -> Result<Self, ShapeError> {
        let outline = if outline.area() < 0.0 {
            outline.reversed()
        } else {
            outline
        };
        let holes = holes
            .into_iter()
            .map(|h| if h.area() > 0.0 { h.reversed() } else { h });
        let p = Self {
            loops: std::iter::once(outline).chain(holes).collect(),
        };
        p.region(Tolerance::STANDARD)?;
        Ok(p)
    }

    /// The same loops started elsewhere, or in another order, which needs no new proof
    pub(crate) fn of_loops(loops: Vec<Loop>) -> Self {
        Self { loops }
    }

    /// The outline, followed by the holes
    pub fn loops(&self) -> &[Loop] {
        &self.loops
    }

    /// The same outline with its holes filled
    pub fn without_holes(&self) -> Self {
        Self {
            loops: vec![self.loops[0].clone()],
        }
    }

    /// Exact area
    pub fn area(&self) -> f64 {
        self.loops.iter().map(Loop::area).sum()
    }

    /// The smallest box around the outline
    pub fn bounds(&self) -> Bounds2 {
        self.loops[0].bounds()
    }

    /// Changes the outline and each hole, and proves the result again
    fn changed(
        &self,
        change: impl Fn(&Loop, bool) -> Result<Loop, ShapeError>,
    ) -> Result<Self, ShapeError> {
        let holes = self.loops[1..]
            .iter()
            .map(|l| change(l, true))
            .collect::<Result<_, _>>()?;
        Self::with_holes(change(&self.loops[0], false)?, holes)
    }

    /// Moves, turns, mirrors or stretches the profile
    pub fn moved(&self, m: Affine2) -> Result<Self, ShapeError> {
        self.changed(|l, _| l.moved(m))
    }

    /// Moves the outline and every hole edge into the material by `distance`
    pub fn inset(&self, distance: f64) -> Result<Self, ShapeError> {
        self.changed(|l, is_hole| l.inset(if is_hole { -distance } else { distance }))
    }

    pub(crate) fn facets(&self, tolerance: Tolerance) -> FacetCounts {
        self.loops.iter().map(|l| l.facets(tolerance)).collect()
    }

    pub(crate) fn region(&self, tolerance: Tolerance) -> Result<Region, ShapeError> {
        Ok(self.faceted(tolerance)?.shape)
    }

    pub(crate) fn faceted(&self, tolerance: Tolerance) -> Result<Faceted, ShapeError> {
        let facets = self.facets(tolerance);
        let build = |times| {
            let facets = self.finer(&facets, times);
            Ok(Faceted {
                shape: self.region_with(&facets)?,
                facets,
            })
        };
        facets_apart(|| loops_meet(&self.loops), build)
    }

    pub(crate) fn finer(&self, facets: &FacetCounts, times: usize) -> FacetCounts {
        self.loops
            .iter()
            .zip(facets)
            .map(|(l, own)| l.finer(own, times))
            .collect()
    }

    pub(crate) fn region_with(&self, facets: &FacetCounts) -> Result<Region, ShapeError> {
        count_points(facets.iter().flatten().copied())?;
        Region::new(
            self.loops
                .iter()
                .zip(facets)
                .map(|(l, own)| l.sample(own))
                .collect(),
        )
    }
}

/// Raises every number of facets to at least that of `own`
pub(crate) fn raise_facets(facets: &mut FacetCounts, own: &FacetCounts) {
    for (all, own) in facets.iter_mut().zip(own) {
        for (most, &n) in all.iter_mut().zip(own) {
            *most = n.max(*most);
        }
    }
}

/// Fails when a curve, or all curves together, need too many facets
pub(crate) fn count_points(facets: impl Iterator<Item = usize>) -> Result<(), ShapeError> {
    let mut count = 0;
    for n in facets {
        if n > MOST_POINTS {
            return Err(TooFine.into());
        }
        count += n;
    }
    if count > MOST_DRAWN {
        Err(TooManyPoints(Excess {
            count,
            most: MOST_DRAWN,
        })
        .into())
    } else {
        Ok(())
    }
}

/// How many times the usual facets a strip thinner than the chord may get
pub(crate) const FACET_TIMES: [usize; 6] = [1, 2, 4, 8, 16, 32];

/// Builds with more and more facets until they stay apart, as those of a strip thinner than the
/// chord cross
///
/// `meet` tells whether the curves themselves touch or cross. More facets could only hide that
pub(crate) fn facets_apart<T>(
    meet: impl Fn() -> Result<bool, ShapeError>,
    build: impl Fn(usize) -> Result<T, ShapeError>,
) -> Result<T, ShapeError> {
    let mut first: Option<ShapeError> = None;
    for times in FACET_TIMES {
        let e = match build(times) {
            Ok(made) => return Ok(made),
            Err(e) => first.unwrap_or(e),
        };
        let can_be_finer = matches!(e.kind, SelfCrossing | StrayHole);
        if !can_be_finer || first.is_none() && meet()? {
            return Err(e);
        }
        first = Some(e);
    }
    Err(first.unwrap_or(SelfCrossing.into()))
}

/// One curve of several loops
#[derive(Clone, Copy)]
struct LoopCurve {
    of: usize,
    index: usize,
    curve: Curve,
}

/// Whether two curves of the loops touch or cross anywhere but at the corner that joins them
pub(crate) fn loops_meet(loops: &[Loop]) -> Result<bool, ShapeError> {
    Ok(loops_meeting(loops, true)?.is_some())
}

/// A place where loops touch or cross. Without `own`, only curves of different loops count
pub(crate) fn loops_meeting(loops: &[Loop], own: bool) -> Result<Option<V2>, ShapeError> {
    let mut all = Vec::new();
    // the box of a whole circle would hold everything inside it, so every curve has a box per piece
    let mut boxes: Vec<Bounds> = Vec::new();
    let mut of_piece = Vec::new();
    for (of, l) in loops.iter().enumerate() {
        for (index, &c) in l.curves().iter().enumerate() {
            let n = match c {
                Curve::Line { .. } => 1,
                Curve::Arc { sweep, .. } => 1 + (sweep.abs() * 8.0 / std::f64::consts::PI) as u32,
                Curve::Bezier { .. } => 4,
            };
            for j in 0..n {
                let step = |j: u32| f64::from(j) / f64::from(n);
                let b = if n == 1 {
                    c.bounds()
                } else {
                    c.piece(step(j), step(j + 1)).bounds()
                };
                let mut room = b.flat().grown(MEET);
                (room.low.z, room.high.z) = (0.0, 0.0);
                boxes.push(room);
                of_piece.push(all.len());
            }
            all.push(LoopCurve {
                of,
                index,
                curve: c,
            });
        }
    }
    let tree = BoxTree::new(boxes);
    let mut stack = Vec::new();
    let mut near = Vec::new();
    let mut piece = 0;
    // the last curve that was compared with each one
    let mut seen = vec![all.len(); all.len()];
    for (x, a) in all.iter().enumerate() {
        near.clear();
        while of_piece.get(piece) == Some(&x) {
            tree.collect(tree.boxes[piece], &mut stack, &mut near);
            piece += 1;
        }
        step(1 + near.len())?;
        for &found in &near {
            let y = of_piece[found as usize];
            let b = &all[y];
            let is_same = a.of == b.of;
            if y <= x || seen[y] == x || is_same && !own {
                continue;
            }
            seen[y] = x;
            step(CURVES)?;
            for p in a.curve.meeting(b.curve).points {
                let l = &loops[a.of];
                let is_after = is_same
                    && l.leads_to(a.index, b.index)
                    && a.curve.is_same_until(b.curve, p.s, 1.0);
                let is_before = is_same
                    && l.leads_to(b.index, a.index)
                    && a.curve.is_same_until(b.curve, p.s, 0.0);
                if !is_after && !is_before {
                    return Ok(Some(a.curve.at(p.s)));
                }
            }
        }
    }
    Ok(None)
}

impl Loop {
    /// Whether curve `m` starts where curve `k` ends, or behind edges that are too short to keep
    /// the two apart
    fn leads_to(&self, k: usize, m: usize) -> bool {
        let n = self.curves().len();
        let mut between = 0.0;
        let mut i = (k + 1) % n;
        while i != m && between <= 2.0 * MEET {
            between += self.curves()[i].length();
            i = (i + 1) % n;
        }
        between <= 2.0 * MEET
    }
}

#[cfg(test)]
mod tests;
