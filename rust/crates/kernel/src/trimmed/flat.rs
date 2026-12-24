//! The triangles between outlines that lie flat

use super::error::TrimmedErrorKind::{self, BadOutlines};
use crate::faces::FaceNumber;
use crate::ids::{Id, PointId, Table};
use crate::plane::Direction;
use crate::region::{Region, polygon_area};
use crate::vector::{V2, V3, v2};

/// The triangles of a flat face between its outlines
pub(super) fn flat_triangles(
    (through, outward): (V3, Direction),
    face: FaceNumber,
    rings: &[Vec<PointId>],
    points: &Table<PointId, V3>,
) -> Result<Vec<[PointId; 3]>, TrimmedErrorKind> {
    // an outline that only runs along a line and back has nothing inside
    if rings.is_empty() {
        return Ok(Vec::new());
    }
    let (x, y) = outward.sides();
    let place = |&i: &PointId| {
        let d = points[i] - through;
        v2(d.dot(x), d.dot(y))
    };
    let loops = rings
        .iter()
        .map(|r| r.iter().map(place).collect())
        .collect();
    let ids = rings.concat();
    let corners = triangles_between(loops, face)?;
    Ok(corners
        .into_iter()
        .map(|t| t.map(|c| ids[c.row()]))
        .collect())
}

/// The triangles between outlines in a plane, as numbers of their points counted over all of them
pub(super) fn triangles_between(
    loops: Vec<Vec<V2>>,
    face: FaceNumber,
) -> Result<Vec<[PointId; 3]>, TrimmedErrorKind> {
    let area = loops.iter().fold(0.0, |sum, l| sum + polygon_area(l));
    let goes_around = area > 0.0;
    if !goes_around {
        return Err(BadOutlines { face });
    }
    let flat = loops.concat();
    let corners = Region::unchecked(loops).triangles()?;
    // outlines that cross leave triangles that are turned over
    let covered = corners.iter().fold(0.0, |sum, t| {
        let [a, b, c] = t.map(|c| flat[c.row()]);
        sum + (b - a).cross(c - a).abs() / 2.0
    });
    if covered - area > 1e-6 * (area + 1e-3) + 1e-9 {
        return Err(BadOutlines { face });
    }
    Ok(corners)
}
