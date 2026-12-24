//! The ends of a wall, between its outer and its inner loop

use super::super::error::{SweepError, in_hundredths};
use super::super::frames::across;
use super::super::rings::{RingEnds, Rings};
use super::super::stations::Station;
use super::WallSide;
use super::ring::is_convex;
use crate::error::{ShapeError, ShapeErrorKind::Degenerate};
use crate::ids::{Id, PointId};
use crate::region::Region;
use crate::tolerance::{JOIN, Tolerance};
use crate::vector::{V2, V3, v2};

/// Cuts the sides of a tube as its twist needs and closes both of its ends
pub(in super::super) fn capped_ends(
    rings: &mut Rings,
    stops: &[Station],
    side: WallSide,
    length: f64,
    tolerance: Tolerance,
) -> Result<RingEnds, SweepError> {
    let sides = rings.outline[0];
    let pieces = rings.split_sides(tolerance)?;
    let cap = |k: usize| {
        let (ring, normal) = (&rings.places[k], stops[k].before);
        let (outer, inner) = ring.split_at(rings.outline[0]);
        // the strip between two loops without dents never folds
        if is_convex(outer, normal) && is_convex(inner, normal * -1.0) {
            return Ok(strip_cap(sides, &pieces));
        }
        wall_cap(ring, &rings.outline, normal).map_err(|_| SweepError::NoRoom {
            along: in_hundredths(stops[k].share * length),
            wall: side.wall(),
        })
    };
    Ok(RingEnds::Capped {
        first: cap(0)?,
        last: cap(stops.len() - 1)?,
    })
}

/// The first ring in which the wall has closed the passage
pub(in super::super) fn closing_ring(rings: &Rings, stops: &[Station]) -> Option<usize> {
    rings
        .places
        .iter()
        .zip(stops)
        .position(|(ring, stop)| wall_cap(ring, &rings.outline, stop.normal()).is_err())
}

/// The triangles of the end of a wall, over the points of its outer and its inner loop
///
/// Fails if the wall has closed the passage somewhere
fn wall_cap(ring: &[V3], outline: &[usize], normal: V3) -> Result<Vec<[PointId; 3]>, ShapeError> {
    let (right, up) = across(normal).ok_or(Degenerate)?;
    let mut loops = Vec::with_capacity(outline.len());
    let mut ids: Vec<PointId> = Vec::with_capacity(ring.len());
    let mut start = 0;
    for n in outline {
        let mut points: Vec<V2> = Vec::with_capacity(*n);
        for (i, &p) in ring.iter().enumerate().skip(start).take(*n) {
            let off = p - ring[0];
            let p = v2(off.dot(right), off.dot(up));
            // sides without room have left their points in one place
            let is_here = |q: Option<&V2>| q.is_some_and(|&q| (p - q).len() <= JOIN);
            if is_here(points.last()) || is_here(points.first()) {
                continue;
            }
            points.push(p);
            ids.push(PointId::new(i));
        }
        loops.push(points);
        start += n;
    }
    let triangles = Region::new(loops)?.triangles()?;
    Ok(triangles.iter().map(|t| t.map(|p| ids[p.row()])).collect())
}

/// The first point of each side of a loop once its sides are cut, and the number of all points
fn starts_of(pieces: &[usize]) -> Vec<usize> {
    let mut sum = 0;
    let after = pieces.iter().map(|&n| {
        sum += n;
        sum
    });
    std::iter::once(0).chain(after).collect()
}

/// The triangles between two loops of `n` sides that lie side by side, the outer one first and then
/// the inner one, which runs the other way around
///
/// `pieces` says how often each side was cut, for all sides of both loops
fn strip_cap(n: usize, pieces: &[usize]) -> Vec<[PointId; 3]> {
    let (own, other) = pieces.split_at(n);
    let (outer, inner) = (starts_of(own), starts_of(other));
    let on_outer = |i: usize| PointId::new(i % outer[n]);
    let on_inner = |i: usize| PointId::new(outer[n] + i % inner[n]);
    let mut out = Vec::with_capacity(outer[n] + inner[n]);
    for i in 0..n {
        // side `i` of the outer loop has side `n - 1 - i` of the inner one beside it, which runs
        // back
        let k = n - 1 - i;
        let (a, b) = (own[i], other[k]);
        let (mut j, mut l) = (0, 0);
        while j < a || l < b {
            let from = on_outer(outer[i] + j);
            // the loop whose next cut comes first goes on
            out.push(if l == b || j < a && (j + 1) * b <= (l + 1) * a {
                j += 1;
                [from, on_outer(outer[i] + j), on_inner(inner[k] + b - l)]
            } else {
                l += 1;
                [
                    from,
                    on_inner(inner[k] + b - l),
                    on_inner(inner[k] + b - l + 1),
                ]
            });
        }
    }
    out
}
