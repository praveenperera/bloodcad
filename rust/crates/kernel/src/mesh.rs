//! Triangles as a file or a calculation gives them

pub(crate) mod alike;
pub(crate) mod edges;

use std::collections::HashMap;

use crate::bounds::Bounds;
use crate::error::{
    ShapeError,
    ShapeErrorKind::{Nothing, OutOfReach, StrayCorner, Tangled},
};
use crate::ids::{Id, PointId, Table};
use crate::solid::Solid;
use crate::vector::V3;

/// Triangles that may be open, doubled, inside out or none at all
///
/// Readers return a `Mesh` and repairs work on one. [`Mesh::to_solid`] is the only way from here to
/// a [`Solid`], so nothing else has to ask whether a surface is closed
#[derive(Clone, Debug, PartialEq)]
pub struct Mesh {
    points: Table<PointId, V3>,
    triangles: Vec<[PointId; 3]>,
}

/// Smallest height and unit normal of a triangle
#[inline]
pub(crate) fn height_and_normal(a: V3, b: V3, c: V3) -> (f64, V3) {
    let n = (b - a).cross(c - a);
    let longest = (b - a).len().max((c - b).len()).max((a - c).len());
    if longest == 0.0 {
        (0.0, n)
    } else {
        (n.len() / longest, n.unit())
    }
}

/// The volume that some triangles go around, below zero when they face inward
///
/// Measuring from a point `o` on the surface keeps the sum accurate far from the origin
pub(crate) fn volume_inside(triangles: impl Iterator<Item = [V3; 3]>, o: V3) -> f64 {
    six_volumes(triangles, o) / 6.0
}

/// Six times that volume
pub(crate) fn six_volumes(triangles: impl Iterator<Item = [V3; 3]>, o: V3) -> f64 {
    triangles.fold(0.0, |six, t| {
        let [a, b, c] = t.map(|p| p - o);
        six + a.dot(b.cross(c))
    })
}

impl Mesh {
    /// Takes three point numbers per triangle, counterclockwise from outside
    ///
    /// Fails when a point is out of reach or a number has no point
    pub fn new(points: Vec<V3>, triangles: Vec<[u32; 3]>) -> Result<Self, ShapeError> {
        if let Some(p) = points.iter().find(|p| !p.is_in_reach()) {
            return Err(if p.is_finite() {
                OutOfReach.at(*p)
            } else {
                OutOfReach.into()
            });
        }
        if triangles
            .iter()
            .flatten()
            .any(|&c| c as usize >= points.len())
        {
            return Err(StrayCorner.into());
        }
        let triangles = triangles
            .into_iter()
            .map(|t| t.map(|c| PointId::new(c as usize)))
            .collect();
        Ok(Self {
            points: points.into(),
            triangles,
        })
    }

    /// Takes the corners of every triangle, as an STL file stores them. Equal places become one
    /// point
    pub fn from_places(triangles: &[[V3; 3]]) -> Result<Self, ShapeError> {
        let mut seen = HashMap::new();
        let mut points = Vec::new();
        let mut id = |p: V3| {
            *seen.entry(p.key()).or_insert_with(|| {
                points.push(p);
                points.len() as u32 - 1
            })
        };
        let corners = triangles.iter().map(|t| t.map(&mut id)).collect();
        Self::new(points, corners)
    }

    pub(crate) fn of_parts(points: Table<PointId, V3>, triangles: Vec<[PointId; 3]>) -> Self {
        Self { points, triangles }
    }

    /// The places of all points
    pub fn points(&self) -> &Table<PointId, V3> {
        &self.points
    }

    /// Three point numbers per triangle
    pub fn triangles(&self) -> &[[PointId; 3]] {
        &self.triangles
    }

    /// The corners of each triangle
    pub fn places(&self) -> impl ExactSizeIterator<Item = [V3; 3]> {
        self.triangles.iter().map(|t| t.map(|p| self.points[p]))
    }

    /// The volume that the triangles go around, in mm³
    ///
    /// Below zero when they face inward, as those of a cavity do, and meaningless while the mesh is
    /// open
    pub fn volume(&self) -> f64 {
        self.places()
            .next()
            .map_or(0.0, |first| volume_inside(self.places(), first[0]))
    }

    /// The box around all triangles. Fails with `Nothing` without any
    pub fn bounds(&self) -> Result<Bounds, ShapeError> {
        if self.triangles.is_empty() {
            return Err(Nothing.into());
        }
        Ok(self.places().flatten().fold(Bounds::NONE, Bounds::with))
    }

    /// Proves that the triangles enclose a volume
    ///
    /// Every edge must join exactly two triangles in opposite directions, and the surface must face
    /// outward without passing through itself
    pub fn to_solid(self) -> Result<Solid, ShapeError> {
        let s = Solid::from_triangles(self.points, self.triangles, None)?;
        match s.self_crossing()? {
            Some(place) => Err(Tangled.at(place)),
            None => Ok(s),
        }
    }

    /// Splits the mesh into its separate bodies, each a solid with its cavities
    ///
    /// A surface that faces inward is a cavity of the innermost body around it. Every body must be
    /// closed, face outward and not pass through itself, as far as the 32-bit numbers of a file can
    /// tell. Bodies may still overlap each other
    ///
    /// Points at one place are one point, so nothing says which sides of an edge belong together
    /// when two bodies share only that edge. Such a mesh fails with `Open`, and one with more than
    /// 50,000 separate surfaces with `TooManySurfaces`
    pub fn to_solids(self) -> Result<Vec<Solid>, ShapeError> {
        Solid::bodies_of(&self.points, self.triangles)
    }
}
