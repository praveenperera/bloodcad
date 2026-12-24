//! Places where a surface lies on itself or on another one, as far as a file can tell

mod place;
mod sides;
mod spot;
mod wall;

use crate::budget::Limit;
use crate::error::{ShapeError, ShapeErrorKind};
use crate::facet::Facet;
use crate::ids::{Id, Side, Table, Triangle};
use crate::in_file::grain;
use crate::solid::{Shells, Solid, Weaving, shells_of};
use crate::tolerance::SPECK;
use crate::vector::V3;

pub(crate) use place::{PLACE, Patch};
pub(crate) use sides::Sides;
pub(crate) use spot::{FoldSpot, Origin, Spotted, Surfaces};
pub(crate) use wall::WallSearch;

/// Rounding can turn a triangle any way that is lower than this many times what a file cannot tell
/// apart
pub(crate) const NEEDLE_IN_FILE: f64 = 1.5;

/// Two faces count as back to back when the product of their directions is not above this, at 8
/// degrees
const OPPOSITE: f64 = -0.99;

/// Whether a wall, a gap or an edge is too thin for a file, and where, for triangles that somebody
/// else rounded to 32 bits
///
/// `pair` has the other side of each edge. Fails with `Open` unless it joins every side to exactly
/// one other. [`FileMesh`](crate::FileMesh) does all of this for solids
pub fn find_fold(at: &[[V3; 3]], pair: &Table<Side, Side>) -> Result<Option<V3>, ShapeError> {
    let meets = |(h, &other): (Side, &Side)| other != h && pair.get(other) == Some(&h);
    if at.is_empty() || pair.len() != 3 * at.len() || !pair.numbered().all(meets) {
        return Err(ShapeErrorKind::Open.into());
    }
    Ok(fold_in_file(at, pair)?)
}

/// Whether a wall, a gap or an edge is too thin for a file, and where
///
/// Rounding to 32 bits can close a thin wall, gap or wedge, and slicers then lose it or fill the
/// wrong side. `at` has the triangles with rounded corners, and `pair` the other side of each edge.
/// The triangles of one connected surface must not lie on each other, and those of two only where
/// they belong to different bodies, which may touch
///
/// A wedge below 0.1 degrees is close to itself over more than `PLACE`. It passes as long as its
/// triangles reach into the thicker part, so there it depends on how the faces are cut into
/// triangles
///
/// Two neighbors that lie on each other are a fold when both are higher than `PLACE`. A lower one
/// only tells where to look, since rounding can turn a needle any way, and a sliver along a sharp
/// edge is within the limit of its neighbor however far the edge is open. It is a fold only if its
/// surface lies on itself somewhere. A face that consists of nothing but needles is missed
pub(crate) fn fold_in_file(at: &[[V3; 3]], pair: &Table<Side, Side>) -> Result<Option<V3>, Limit> {
    let own = (0..at.len()).map(Id::new).collect();
    fold_among(at, pair, &FoldSpot::whole(&own))
}

/// The same for folds that at least one of the triangles marked in `fresh` takes part in
pub(crate) fn fold_of_new(
    at: &[[V3; 3]],
    pair: &Table<Side, Side>,
    fresh: Table<Spotted, bool>,
) -> Result<Option<V3>, Limit> {
    if !fresh.iter().any(|&is| is) {
        return Ok(None);
    }
    let own = (0..at.len()).map(Id::new).collect();
    let origins = fresh.map(|&is| if is { Origin::New } else { Origin::First });
    fold_among(at, pair, &FoldSpot::new(&own, fresh, || origins))
}

fn fold_among(
    at: &[[V3; 3]],
    pair: &Table<Side, Side>,
    spot: &FoldSpot<'_>,
) -> Result<Option<V3>, Limit> {
    let facets = file_facets(at);
    let shells = shells_of(pair);
    let mut sides = Sides::of(&facets);
    let mut surfaces = Surfaces::known(shells.clone());
    match spot.fold(&facets, pair, NEEDLE_IN_FILE, &mut surfaces, &mut sides)? {
        Some(place) => Ok(Some(place)),
        None => lost_wall_between(at, pair, &shells, &facets, spot, &mut sides),
    }
}

/// Where the wall between a cavity and the surface around it is too thin for a file
///
/// This is the part of [`fold_in_file`] for one surface that may lie on itself
pub(crate) fn lost_wall(at: &[[V3; 3]], pair: &Table<Side, Side>) -> Result<Option<V3>, Limit> {
    let shells = shells_of(pair);
    if shells.count == 1 {
        return Ok(None);
    }
    let facets = file_facets(at);
    let own: Table<Spotted, Triangle> = (0..at.len()).map(Id::new).collect();
    let spot = FoldSpot::whole(&own);
    lost_wall_between(at, pair, &shells, &facets, &spot, &mut Sides::of(&facets))
}

fn file_facets(at: &[[V3; 3]]) -> Table<Spotted, Facet> {
    at.iter()
        .map(|&t| Facet::new(t, SPECK.max(grain(&t))))
        .collect()
}

fn lost_wall_between(
    at: &[[V3; 3]],
    pair: &Table<Side, Side>,
    shells: &Shells,
    facets: &Table<Spotted, Facet>,
    spot: &FoldSpot<'_>,
    sides: &mut Sides,
) -> Result<Option<V3>, Limit> {
    let whole = || {
        let corners = (0..pair.len()).map(Id::new).collect();
        let points = at.iter().flatten().copied().collect();
        Solid::from_sides(
            &points,
            Weaving {
                corners,
                pair: pair.clone(),
            },
            None,
        )
    };
    let place = |t: Triangle| at[t.row()];
    WallSearch::new(shells, place, 1.0, whole).lost_wall(spot, facets, sides)
}
