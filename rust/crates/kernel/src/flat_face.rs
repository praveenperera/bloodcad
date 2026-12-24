//! Flat faces with many corners, as other programs write them, and solids of such faces

use crate::error::{
    ShapeError,
    ShapeErrorKind::{BadSize, Degenerate, InsideOut, NotFlat, OutOfReach, StrayCorner},
};
use crate::ids::{Id, PointId, Table};
use crate::plane::{Direction, Plane};
use crate::region::Region;
use crate::solid::Solid;
use crate::tolerance::{REACH, SPECK};
use crate::vector::{ORIGIN, V3};

/// How far a corner may lie off the plane of its face, as a share of the size of the face
const OFF_PLANE: f64 = 1e-4;

/// Cuts a flat face into triangles, as three numbers of its corners each
///
/// The face may have dents, and its triangles face the way of the outline. Fails with `Degenerate`
/// when it covers nothing, with `NotFlat` when it is bent, and with `SelfCrossing` when the outline
/// crosses or touches itself. The search for crossings takes time that grows with the number of
/// corners, so a caller has to limit it
pub fn triangles_of_face(corners: &[V3]) -> Result<Vec<[usize; 3]>, ShapeError> {
    let &[first, .., _, _] = corners else {
        return Err(Degenerate.into());
    };
    if corners.len() == 3 {
        return Ok(vec![[0, 1, 2]]);
    }
    // the sum over all sides is twice the area along the normal, for any flat outline
    let sum = corners[1..].windows(2).fold(ORIGIN, |sum, pair| {
        sum + (pair[0] - first).cross(pair[1] - first)
    });
    let size = corners
        .iter()
        .fold(0f64, |size, &p| size.max((p - first).len()));
    let n = sum.unit();
    if n.len() == 0.0 {
        return Err(Degenerate.at(first));
    }
    let is_off = |p: &&V3| (**p - first).dot(n).abs() > OFF_PLANE * size;
    if let Some(&p) = corners.iter().find(is_off) {
        return Err(NotFlat.at(p));
    }
    let plane = Plane::facing(first, Direction::new(n)?)?;
    let flat = corners.iter().map(|&p| plane.to_local(p)).collect();
    let triangles = Region::new(vec![flat])?.triangles()?;
    Ok(triangles
        .into_iter()
        .map(|t| t.map(|corner| corner.row()))
        .collect())
}

impl Solid {
    /// A solid from points and flat faces with any number of corners each
    ///
    /// Every face lists its corners counterclockwise seen from outside, or all of them the other
    /// way. Faces may have dents. Fails with `NotFlat` where a corner is more than `flatness` off
    /// the plane of its face, with `StrayCorner` for a corner that `points` does not have, and like
    /// any mesh where the faces do not close
    pub fn polyhedron(
        points: &Table<PointId, V3>,
        faces: &[Vec<PointId>],
        flatness: f64,
    ) -> Result<Self, ShapeError> {
        if !(0.0..=REACH).contains(&flatness) {
            return Err(BadSize.into());
        }
        if points.len() < 4 || faces.len() < 4 {
            return Err(Degenerate.into());
        }
        if let Some(&p) = points.iter().find(|p| !p.is_in_reach()) {
            return Err(OutOfReach.at(p));
        }
        let mut triangles = Vec::new();
        for f in faces {
            triangles.extend(triangles_of_ring(points, f, flatness)?);
        }
        let made = match Self::from_triangles(points.clone(), triangles.clone(), None) {
            Err(e) if e.kind == InsideOut => {
                for t in &mut triangles {
                    t.swap(1, 2);
                }
                Self::from_triangles(points.clone(), triangles, None)?
            }
            made => made?,
        };
        made.proven()
    }
}

/// Cuts one face of a polyhedron into triangles
fn triangles_of_ring(
    points: &Table<PointId, V3>,
    ring: &[PointId],
    flatness: f64,
) -> Result<Vec<[PointId; 3]>, ShapeError> {
    if ring.iter().any(|&c| points.get(c).is_none()) {
        return Err(StrayCorner.into());
    }
    let &[first, .., _, _] = ring else {
        return Err(Degenerate.into());
    };
    let first = points[first];
    // twice the area as a vector, which also holds for faces with dents
    let twice = ring[1..].windows(2).fold(ORIGIN, |sum, pair| {
        sum + (points[pair[0]] - first).cross(points[pair[1]] - first)
    });
    let has_area = twice.len() > SPECK * SPECK;
    if !has_area {
        return Err(Degenerate.at(first));
    }
    let up = twice.unit();
    let is_off = |c: &&PointId| (points[**c] - first).dot(up).abs() > flatness;
    if let Some(&c) = ring.iter().find(is_off) {
        return Err(NotFlat.at(points[c]));
    }
    if let &[a, b, c] = ring {
        return Ok(vec![[a, b, c]]);
    }
    let flat = ring
        .iter()
        .map(|&c| points[c].without_axis_of(up))
        .collect();
    let triangles = Region::new(vec![flat])?.triangles()?;
    Ok(triangles
        .into_iter()
        .map(|t| t.map(|corner| ring[corner.row()]))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ShapeErrorKind::{self, SelfCrossing};
    use crate::vector::v3;

    fn area(corners: &[V3]) -> Result<V3, ShapeErrorKind> {
        let twice = |[a, b, c]: [V3; 3]| (b - a).cross(c - a);
        triangles_of_face(corners)
            .map(|all| {
                all.iter()
                    .fold(ORIGIN, |sum, t| sum + twice(t.map(|i| corners[i])))
            })
            .map_err(|e| e.kind)
    }

    #[test]
    fn a_face_with_a_dent_keeps_its_area_and_side() {
        // an L of 7 mm² in the plane y = 1, which looks along -y
        let l = [(0, 0), (4, 0), (4, 1), (1, 1), (1, 4), (0, 4)]
            .map(|(x, z)| v3(f64::from(x), 1.0, f64::from(z)));
        assert_eq!(triangles_of_face(&l).unwrap().len(), 4);
        assert!((area(&l).unwrap() - v3(0.0, -14.0, 0.0)).len() < 1e-12);
        let mut back = l;
        back.reverse();
        assert!((area(&back).unwrap() - v3(0.0, 14.0, 0.0)).len() < 1e-12);
    }

    #[test]
    fn faces_that_are_no_flat_outline_are_refused() {
        let square = |z: f64| {
            [
                ORIGIN,
                v3(2.0, 0.0, 0.0),
                v3(2.0, 2.0, z),
                v3(0.0, 2.0, 0.0),
            ]
        };
        assert_eq!(area(&square(0.0)), Ok(v3(0.0, 0.0, 8.0)));
        assert_eq!(area(&square(0.1)), Err(NotFlat));
        let [a, b, c, d] = square(0.0);
        assert_eq!(area(&[a, b]), Err(Degenerate));
        // there and back
        assert_eq!(area(&[a, b, c, b]), Err(Degenerate));
        assert_eq!(area(&[a, c, b, d]), Err(Degenerate));
        assert_eq!(area(&[a, c, b, v3(0.0, 3.0, 0.0)]), Err(SelfCrossing));
    }
}
