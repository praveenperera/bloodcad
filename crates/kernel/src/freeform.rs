//! Smooth surfaces through or near points, between outlines and across loops, and the solids that
//! they become
//!
//! A free surface has no thickness, so it is no solid yet. It bends as its points or curves ask, and
//! refuses with the place where it would have no side, run into itself or swell past its outlines

mod controls;
pub(crate) mod error;
mod fold;
mod grid;
mod loft;
pub(crate) mod mesh;
mod near;
pub(crate) mod net;
mod patch;
mod plate;
mod sheet;
mod tight;
mod wall;
pub(crate) mod web;

pub(crate) use grid::stops_after;
pub(crate) use loft::broken_poles;

pub use controls::ControlOptions;
pub use loft::{GuidedLoftOptions, LoftEnd};
pub use patch::{FreePatch, PatchOptions};
pub use wall::WallSide;

use crate::plane::Direction;
use crate::vector::{ORIGIN, V3};
use error::{
    FreeformError,
    FreeformErrorKind::{BadSize, Pinched},
};
use net::{End, Lines, Net, Shares, Spot, spot_at};

/// Most points or control points of one free surface
pub(crate) const MOST_SPOTS: usize = 1_000_000;

/// How a row or a column of a free surface ends
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineEnds {
    /// At its first and its last point
    #[default]
    Open,
    /// It is a ring, and its last point goes on smoothly to its first. Do not repeat the first point
    Ring,
}

impl LineEnds {
    pub(crate) fn is_ring(self) -> bool {
        self == Self::Ring
    }
}

/// How the ends of the rows and columns of a free surface meet
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SurfaceOptions {
    /// How every row ends
    pub rows: LineEnds,
    /// How every column ends
    pub columns: LineEnds,
}

/// A smooth surface through or near a grid of points, or pulled by control points
///
/// It has no thickness, so it is no solid yet. [`with_thickness`](Self::with_thickness) makes a
/// plate or a wall of it, [`down_to`](Self::down_to) a block that stands on a plane, and
/// [`filled`](Self::filled) a solid of a closed one
///
/// The front is the side from which columns run to the right and rows run up. So points
/// `v3(x, y, height)` with x growing along a row, and y from row to row, have their front on top
#[derive(Clone, Debug, PartialEq)]
pub struct FreeSurface {
    pub(crate) net: Net,
    pub(crate) ends: SurfaceOptions,
    /// Whether two of its pieces may meet in a sharp edge
    pub(crate) may_crease: bool,
}

/// A place on a free surface and the direction that points away from its front
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceSpot {
    /// The place
    pub at: V3,
    /// The direction in front of it
    pub front: Direction,
}

impl FreeSurface {
    /// The place at shares of the way along the rows and the columns, from 0 to 1
    ///
    /// `along` grows within a row, `up` from row to row
    pub fn spot(&self, along: f64, up: f64) -> Result<SurfaceSpot, FreeformError> {
        let shares = 0.0..=1.0;
        if !(shares.contains(&along) && shares.contains(&up)) {
            return Err(BadSize.into());
        }
        let n = &self.net;
        let row = spot_at(&n.stops_up, up);
        let column = spot_at(&n.stops_along, along);
        let l = n.line(&Shares::new(n.degree_up, row.piece, row.way)).look(
            n.degree_along,
            &Shares::new(n.degree_along, column.piece, column.way),
        );
        let front = match l.front() {
            Some(f) => f,
            None => self.front_at_tip(row, column, l.at)?,
        };
        Ok(SurfaceSpot {
            at: l.at,
            front: Direction::of_unit(front),
        })
    }

    /// The direction in front of a tip, where a whole border is one point: the mean of those around
    /// it
    fn front_at_tip(&self, up: Spot, along: Spot, at: V3) -> Result<V3, FreeformError> {
        let n = &self.net;
        let mut sum = ORIGIN;
        let mut count = 0;
        // the places just beside a tip that is asked for
        let beside = |spot: Spot, pieces: usize, lines: Lines| {
            let is_first = spot.piece == 0 && spot.way == 0.0;
            let is_last = spot.piece + 1 == pieces && spot.way == 1.0;
            let is_tip =
                is_first && n.is_tip(lines, End::First) || is_last && n.is_tip(lines, End::Last);
            is_tip.then_some(if is_first { 1e-3 } else { 1.0 - 1e-3 })
        };
        let quarters = |pieces: usize| {
            (0..pieces).flat_map(|i| [0.25, 0.75].map(|way| Spot { piece: i, way }))
        };
        if let Some(way) = beside(up, n.pieces_up(), Lines::Rows) {
            let l = n.line(&Shares::new(n.degree_up, up.piece, way));
            for s in quarters(n.pieces_along()) {
                let shares = Shares::new(n.degree_along, s.piece, s.way);
                let look = l.look(n.degree_along, &shares);
                sum = sum + look.front().unwrap_or(ORIGIN);
                count += 1;
            }
        }
        if let Some(way) = beside(along, n.pieces_along(), Lines::Columns) {
            let shares = Shares::new(n.degree_along, along.piece, way);
            for s in quarters(n.pieces_up()) {
                let l = n.line(&Shares::new(n.degree_up, s.piece, s.way));
                let look = l.look(n.degree_along, &shares);
                sum = sum + look.front().unwrap_or(ORIGIN);
                count += 1;
            }
        }
        // around a needle the sides look every way, so nothing tells where its front is
        let has_side = sum.len() > 0.1 * f64::from(count);
        if has_side {
            Ok(sum.unit())
        } else {
            Err(Pinched.at(at))
        }
    }
}
