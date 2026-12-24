//! The triangles of solids as a file for a slicer holds them

use std::collections::HashSet;
use std::fmt;

use crate::budget::Limit;
use crate::facet::Facet;
use crate::fold::fold_in_file;
use crate::ids::{Table, Triangle};
use crate::in_file::{JoinedInFile, PlaceOrder, grain, join_in_file, round32};
use crate::solid::Solid;
use crate::tangle::facet_flaws;
use crate::tolerance::SPECK;
use crate::vector::V3;

/// Why shapes cannot be written to a file
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileError {
    /// No solids to write
    Empty,
    /// Too many triangles for the 32-bit count
    TooLarge,
    /// A triangle that has no area once coordinates are rounded to 32 bits
    FlatTriangle,
    /// A solid whose surface lies on itself or passes through itself once coordinates are rounded
    /// to 32 bits. It has a wall, a gap or an edge too thin for the file
    FoldedTriangles,
    /// Surfaces that touch, so an edge no longer has exactly two triangles in the file
    TouchingSurfaces,
    /// The budget of the run is used up
    OverBudget(Limit),
}

impl From<Limit> for FileError {
    fn from(limit: Limit) -> Self {
        Self::OverBudget(limit)
    }
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Empty => "there is no solid to write",
            Self::TooLarge => "it has more triangles than a file can count",
            Self::FlatTriangle => "a triangle has no area once its corners are rounded to 32 bits",
            Self::FoldedTriangles => {
                "a wall, a gap or an edge is too thin for the 32-bit numbers of a file"
            }
            Self::TouchingSurfaces => "surfaces touch along an edge or in a point",
            Self::OverBudget(limit) => return limit.fmt(f),
        })
    }
}

impl std::error::Error for FileError {}

/// Triangles the way a slicer reads them: points rounded to 32 bits, with one number for each place
///
/// Every edge has exactly two triangles, and no triangle is flat. No surface lies on itself, and no
/// triangle passes through another one of the same solid
#[derive(Clone, Debug, PartialEq)]
pub struct FileMesh {
    points: Vec<[f32; 3]>,
    triangles: Vec<[u32; 3]>,
    normals: Vec<V3>,
}

impl FileMesh {
    /// Checks the triangles of all solids by rounded position
    ///
    /// Different solids may overlap, as parts do in the view of an assembly
    pub fn new<'a>(solids: impl IntoIterator<Item = &'a Solid>) -> Result<Self, FileError> {
        let solids: Vec<&Solid> = solids.into_iter().collect();
        let count: usize = solids.iter().map(|s| s.triangle_count()).sum();
        if count == 0 {
            return Err(FileError::Empty);
        }
        let point_count: usize = solids.iter().map(|s| s.points().len()).sum();
        if u32::try_from(count.max(point_count)).is_err() {
            return Err(FileError::TooLarge);
        }
        let JoinedInFile {
            points,
            triangles,
            kept,
        } = joined(&solids);
        if kept.len() < count {
            return Err(FileError::FlatTriangle);
        }
        let mut edges: HashSet<(u32, u32)> = HashSet::with_capacity(3 * count);
        let sides = triangles
            .iter()
            .flat_map(|&[a, b, c]| [(a, b), (b, c), (c, a)]);
        for side in sides {
            if !edges.insert(side) {
                return Err(FileError::TouchingSurfaces);
            }
        }
        drop(edges);
        let mut places = triangles.iter().map(|t| t.map(|p| points[p as usize]));
        let mut normals = Vec::with_capacity(count);
        for s in &solids {
            let places: Vec<[V3; 3]> = places.by_ref().take(s.triangle_count()).collect();
            if fold_in_file(&places, s.pair())?.is_some() {
                return Err(FileError::FoldedTriangles);
            }
            let facets: Table<Triangle, Facet> = places
                .iter()
                .map(|&t| Facet::new(t, SPECK.max(grain(&t))))
                .collect();
            if facets.iter().any(|f| f.normal.len() == 0.0) {
                return Err(FileError::FlatTriangle);
            }
            if facet_flaws(&facets, s.pair())?.tangled {
                return Err(FileError::FoldedTriangles);
            }
            normals.extend(facets.iter().map(|f| f.normal));
        }
        let in_32 = |p: &V3| [p.x, p.y, p.z].map(round32);
        Ok(Self {
            points: points.iter().map(in_32).collect(),
            triangles,
            normals,
        })
    }

    /// The places, each of them once
    pub fn points(&self) -> &[[f32; 3]] {
        &self.points
    }

    /// The numbers of the three points of each triangle, seen from outside against the clock
    pub fn triangles(&self) -> &[[u32; 3]] {
        &self.triangles
    }

    /// The direction that each triangle faces
    pub fn normals(&self) -> &[V3] {
        &self.normals
    }

    /// Binary STL in millimeters
    ///
    /// The file cannot tell the solids apart. They may overlap, and only a check of the fit says
    /// whether they do
    pub fn to_stl(&self) -> Vec<u8> {
        const TITLE: &[u8] = b"BloodCAD, millimeters";
        let count = u32::try_from(self.triangles.len()).expect("`new` counted the triangles");
        let mut out = Vec::with_capacity(84 + 50 * self.triangles.len());
        out.extend_from_slice(TITLE);
        out.resize(80, 0);
        out.extend_from_slice(&count.to_le_bytes());
        for (t, n) in self.triangles.iter().zip(&self.normals) {
            let normal = [round32(n.x), round32(n.y), round32(n.z)];
            let corners = t.iter().flat_map(|&p| self.points[p as usize]);
            for x in normal.into_iter().chain(corners) {
                out.extend_from_slice(&x.to_le_bytes());
            }
            out.extend_from_slice(&[0, 0]);
        }
        out
    }
}

/// The triangles of all solids with one number for each place, in the order of the points of the
/// solids. Those have to fit into the numbers of a file
fn joined(solids: &[&Solid]) -> JoinedInFile {
    let points = solids.iter().flat_map(|s| s.points()).copied();
    let mut first = 0;
    let triangles = solids.iter().flat_map(|s| {
        let start = first;
        first += s.points().len();
        s.triangles()
            .map(move |t| t.sides().map(|h| (start + s.corners()[h].row()) as u32))
    });
    join_in_file(points, triangles, PlaceOrder::Given)
}

#[cfg(test)]
mod tests;
