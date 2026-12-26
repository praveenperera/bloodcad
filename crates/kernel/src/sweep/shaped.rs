//! Lofts between outlines that need not look alike, with straight or smooth walls and tips

use super::error::SweepError;
use super::joined::TurnedSections;
use super::rings::{RingEnds, Rings, ruled_rows};
use super::shares::{MatchedOutline, matched_loops};
use super::smooth::SmoothWalls;
use super::{Section, any_meet, loft};
use crate::affine::Affine;
use crate::budget::Limit;
use crate::bulge::{Bulge, LOFT_BULGE, LoftReach, Ring};
use crate::error::{ShapeError, ShapeErrorKind::OutOfReach};
use crate::profile::facets_apart;
use crate::region::Region;
use crate::solid::Solid;
use crate::tolerance::Tolerance;
use crate::vector::V3;

/// How the walls of a loft run through its sections
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LoftCourse {
    /// Straight from section to section
    Ruled,
    /// On smooth curves through all of them
    ///
    /// Between two sections of one size a smooth wall swells before it leans in to the next one
    Smooth {
        /// How far the walls may leave the range of the sections, in mm: wider or narrower than all
        /// of them, farther to the side, or past the first or the last one
        bulge: f64,
    },
}

impl LoftCourse {
    /// Smooth walls that leave the range of the sections by no more than 0.1 mm
    pub const SMOOTH: Self = Self::Smooth { bulge: LOFT_BULGE };
}

/// What `loft_shaped` does between and beyond its sections
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoftOptions {
    /// How the walls run
    pub course: LoftCourse,
    /// A tip before the first section
    pub start_point: Option<V3>,
    /// A tip after the last section
    pub end_point: Option<V3>,
    /// How closely facets follow the walls
    pub tolerance: Tolerance,
}

impl Default for LoftOptions {
    fn default() -> Self {
        Self {
            course: LoftCourse::Ruled,
            start_point: None,
            end_point: None,
            tolerance: Tolerance::STANDARD,
        }
    }
}

/// Solid through sections with any outlines, straight or smooth, with an optional tip at either end
///
/// Outlines with the same kinds of edges join edge by edge. Others join by the share of the way
/// around, and keep all of their corners. So do those whose edges fit badly. Either way every
/// outline and hole turns to where it fits best to the one before, whichever corner it was drawn
/// from. So a section can turn by less than half of the angle between two edges, and a larger twist
/// needs sections in between, or a sweep. All sections need the same number of holes, in the same
/// order. [`loft`](crate::loft) is the plain form, which joins the edges as they were drawn.
///
/// Fails with `Bulges` where smooth walls leave the range of the sections by more than `bulge`.
/// [`FreeSurface::loft`](crate::FreeSurface::loft) can also be told in which direction the walls
/// leave the first and the last outline
pub fn loft_shaped(sections: &[Section], options: &LoftOptions) -> Result<Solid, SweepError> {
    TurnedSections::new(sections)?.lofted(options)
}

/// The same through sections whose loops go with each other in order, with walls that are known to be
/// flat or round where every edge runs straight to its own next one
pub(crate) fn loft_paired(
    sections: &[Section],
    options: &LoftOptions,
) -> Result<Solid, SweepError> {
    let turned = TurnedSections::new(sections)?;
    let is_plain = options.course == LoftCourse::Ruled
        && options.start_point.is_none()
        && options.end_point.is_none();
    if is_plain && turned.is_edge_to_edge() {
        Ok(loft(&turned.sections, options.tolerance)?)
    } else {
        turned.lofted(options)
    }
}

/// Sections with the same number of points in each loop
pub(super) struct MatchedRings {
    /// The rings in space
    pub(super) rows: Vec<Vec<V3>>,
    /// The same rings in their sketch planes
    pub(super) flats: Vec<Region>,
    /// Drawn corners and common facet counts for each loop
    pub(super) outlines: Vec<MatchedOutline>,
}

impl TurnedSections {
    /// The solid through the sections
    pub(super) fn lofted(&self, options: &LoftOptions) -> Result<Solid, SweepError> {
        let tips = [options.start_point, options.end_point];
        let tip_count = tips.iter().flatten().count();
        if self.sections.len() + tip_count < 2 {
            return Err(SweepError::Mismatch);
        }
        if let LoftCourse::Smooth { bulge } = options.course {
            let is_usable = bulge >= 0.0;
            if !is_usable {
                return Err(SweepError::BadSize);
            }
        }
        if let Some(&p) = tips.iter().flatten().find(|p| !p.is_in_reach()) {
            return Err(OutOfReach.at(p).into());
        }
        let MatchedRings {
            rows: own,
            flats,
            outlines,
        } = self.matched(options.tolerance)?;
        let outline = flats[0].outline();
        // a hole has no way to end in the tip
        if tip_count > 0 && outline.len() > 1 {
            return Err(SweepError::Mismatch);
        }
        let as_ring = |p: V3| vec![p; own[0].len()];
        let rows: Vec<Vec<V3>> = tips[0]
            .map(as_ring)
            .into_iter()
            .chain(own.iter().cloned())
            .chain(tips[1].map(as_ring))
            .collect();
        let (places, smooth_strips) = match options.course {
            LoftCourse::Smooth { bulge } if rows.len() > 2 => {
                let walls = SmoothWalls::through(rows)?;
                if let Some(b) = self.bulge(&outline, &walls, tips.map(|t| t.is_some()), bulge)? {
                    return Err(SweepError::Bulges { at: b.at, by: b.by });
                }
                let places = walls.rows(&outline, options.tolerance)?;
                let strips = if tip_count == 0 {
                    Some(walls.smooth_patches(&outlines, &self.sections, options.tolerance))
                } else {
                    None
                };
                (places, strips)
            }
            LoftCourse::Smooth { .. } | LoftCourse::Ruled => {
                (ruled_rows(&outline, &rows, options.tolerance)?.places, None)
            }
        };
        let orig_outline = outline.clone();
        let mut rings = Rings { outline, places };
        let pieces = rings.split_sides(options.tolerance)?;
        let cap = |flat: &Region, tip: Option<V3>| match tip {
            Some(_) => Ok(Vec::new()),
            None => flat.triangles_split(&pieces),
        };
        let first = cap(&flats[0], tips[0])?;
        let last = cap(&flats[flats.len() - 1], tips[1])?;
        let ends = RingEnds::Capped { first, last };
        if let Some(strips) = smooth_strips
            && let Some(solid) = rings.solid_smooth_loft(&ends, &orig_outline, &pieces, strips)?
        {
            return Ok(solid);
        }
        rings.solid(&ends)
    }

    /// Where smooth walls leave the range of the sections by more than `allowed`
    fn bulge(
        &self,
        outline: &[usize],
        walls: &SmoothWalls,
        [start_tip, end_tip]: [bool; 2],
        allowed: f64,
    ) -> Result<Option<Bulge>, Limit> {
        let last = walls.rings.len() - 1;
        let is_tip = |k: usize| k == 0 && start_tip || k == last && end_tip;
        let rings: Vec<Ring<'_>> = walls
            .rings
            .iter()
            .enumerate()
            .map(|(k, points)| Ring {
                points,
                is_tip: is_tip(k),
            })
            .collect();
        let normals: Vec<V3> = self
            .sections
            .iter()
            .map(|s| s.place.x.cross(s.place.y))
            .collect();
        let mut reach = LoftReach::new(outline, &rings, &normals, &[]);
        for k in 0..last {
            let poles = walls.poles(k);
            let beside_tip = is_tip(k) || is_tip(k + 1);
            reach.look(poles.each_ref().map(Vec::as_slice), beside_tip, allowed)?;
        }
        Ok(reach.beyond(allowed))
    }

    /// Samples every section with the same number of points per loop
    pub(super) fn matched(&self, tolerance: Tolerance) -> Result<MatchedRings, ShapeError> {
        let meet = || any_meet(&self.sections);
        facets_apart(meet, |times| self.regions(tolerance, times))
    }

    /// The sections with the same number of points in each loop, and `times` as many facets as usual
    fn regions(&self, tolerance: Tolerance, times: usize) -> Result<MatchedRings, ShapeError> {
        let places: Vec<Affine> = self.sections.iter().map(|s| s.place).collect();
        let counts: Vec<_> = self
            .sections
            .iter()
            .map(|s| {
                let usual = s.profile.facets(tolerance.shrunk(s.stretch()));
                s.profile.finer(&usual, times)
            })
            .collect();
        let mut flats = vec![Vec::with_capacity(self.walls.len()); self.sections.len()];
        let mut outlines = Vec::with_capacity(self.walls.len());
        for (i, walls) in self.walls.iter().enumerate() {
            let chain: Vec<_> = self
                .sections
                .iter()
                .map(|s| &s.profile.loops()[i])
                .collect();
            let facets = counts.iter().map(|c| c[i].clone()).collect();
            let matched = matched_loops(&chain, facets, walls, &places)?;
            outlines.push(matched.outline);
            for (flat, own) in flats.iter_mut().zip(matched.rings) {
                flat.push(own);
            }
        }
        let flats = flats
            .into_iter()
            .map(Region::new)
            .collect::<Result<Vec<_>, _>>()?;
        let rows = flats
            .iter()
            .zip(&self.sections)
            .map(|(r, s)| r.placed(s.place))
            .collect();
        Ok(MatchedRings {
            rows,
            flats,
            outlines,
        })
    }
}
