//! Rods with steps and cones, as a drill needs them

use super::Soup;
use super::walls::turned_surface;
use crate::curve::Curve;
use crate::error::ShapeError;
use crate::ids::{Id, PointId};
use crate::path::Loop;
use crate::profile::Profile;
use crate::region::Region;
use crate::solid::Solid;
use crate::tolerance::Tolerance;
use crate::vector::{V2, v2, v3};

/// A rod around the z axis with steps and cones, from an outline that begins and ends on the axis
///
/// Each of its rings is that of a [`cylinder`](crate::cylinder) with that radius, where
/// [`revolve`](crate::revolve) gives all as many points as the widest one needs. So a drill of the
/// same radius as a hole that is there already takes nothing from its wall
pub(crate) fn stepped_rod(side: &[V2], tolerance: Tolerance) -> Result<Solid, ShapeError> {
    let mut soup = Soup::default();
    let rings = side
        .iter()
        .map(|&p| ring(&mut soup, p, tolerance))
        .collect::<Result<Vec<_>, _>>()?;
    for (ends, places) in rings.windows(2).zip(side.windows(2)) {
        let ([a, b], &[from, to]) = (ends, places) else {
            continue;
        };
        soup.begin(turned_surface(Curve::Line { from, to }));
        if a.len() > 1 && b.len() > 1 && from.y == to.y {
            step(&mut soup, a, b, to.x < from.x)?;
        } else {
            wall(&mut soup, a, b);
        }
    }
    soup.into_solid()
}

/// The points around the axis at one place of the outline, or the one on it
fn ring(soup: &mut Soup, p: V2, tolerance: Tolerance) -> Result<Vec<PointId>, ShapeError> {
    if p.x == 0.0 {
        return Ok(vec![soup.points.push(v3(0.0, 0.0, p.y))]);
    }
    let round = Profile::new(Loop::circle(p.x)?)?.faceted(tolerance)?.shape;
    Ok(round.loops()[0]
        .iter()
        .map(|q| soup.points.push(v3(q.x, q.y, p.y)))
        .collect())
}

/// A flat ring between two circles, which may have different numbers of points
fn step(soup: &mut Soup, a: &[PointId], b: &[PointId], is_up: bool) -> Result<(), ShapeError> {
    // the inner one is a hole
    let (outer, inner) = if is_up { (a, b) } else { (b, a) };
    let inner: Vec<PointId> = inner.iter().rev().copied().collect();
    let flat = |ids: &[PointId]| -> Vec<V2> {
        ids.iter()
            .map(|&k| v2(soup.points[k].x, soup.points[k].y))
            .collect()
    };
    let shape = Region::new(vec![flat(outer), flat(&inner)])?;
    let ids = [outer, &inner].concat();
    for t in shape.triangles()? {
        let [p, q, r] = t.map(|k| ids[k.row()]);
        soup.triangle(if is_up { [p, q, r] } else { [p, r, q] });
    }
    Ok(())
}

/// The wall between two rings, or between a ring and a point on the axis
fn wall(soup: &mut Soup, a: &[PointId], b: &[PointId]) {
    let (n, m) = (a.len(), b.len());
    let count = |len: usize| if len > 1 { len } else { 0 };
    let (mut i, mut k) = (0, 0);
    while i < count(n) || k < count(m) {
        // the ring that is behind goes on
        if m == 1 || k == m || n > 1 && i < n && (i + 1) * m <= (k + 1) * n {
            soup.triangle([a[i], a[(i + 1) % n], b[k % m]]);
            i += 1;
        } else {
            soup.triangle([a[i % n], b[(k + 1) % m], b[k]]);
            k += 1;
        }
    }
}
