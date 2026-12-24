//! The triangles of solids as a file for a slicer holds them

use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::budget::Limit;
use crate::facet::Facet;
use crate::fold::fold_in_file;
use crate::ids::{Table, Triangle};
use crate::in_file::{grain, point_in_file, round32};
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
        let mut seen: HashMap<[u32; 3], u32> = HashMap::new();
        let mut points: Vec<[f32; 3]> = Vec::new();
        let mut triangles: Vec<[u32; 3]> = Vec::new();
        let count: usize = solids.iter().map(|s| s.triangle_count()).sum();
        if count == 0 {
            return Err(FileError::Empty);
        }
        if u32::try_from(count).is_err() {
            return Err(FileError::TooLarge);
        }
        for s in &solids {
            let mut numbers = Table::with_capacity(s.points().len());
            for p in s.points() {
                let at = [round32(p.x), round32(p.y), round32(p.z)];
                let next = u32::try_from(points.len()).map_err(|_| FileError::TooLarge)?;
                let number = *seen.entry(at.map(f32::to_bits)).or_insert_with(|| {
                    points.push(at);
                    next
                });
                numbers.push(number);
            }
            triangles.extend(
                s.triangles()
                    .map(|t| t.sides().map(|h| numbers[s.corners()[h]])),
            );
        }
        let mut edges: HashSet<(u32, u32)> = HashSet::with_capacity(3 * count);
        for &[a, b, c] in &triangles {
            for (from, to) in [(a, b), (b, c), (c, a)] {
                if from == to {
                    return Err(FileError::FlatTriangle);
                }
                if !edges.insert((from, to)) {
                    return Err(FileError::TouchingSurfaces);
                }
            }
        }
        drop(edges);
        let mut normals = Vec::with_capacity(count);
        for s in &solids {
            let places: Vec<[V3; 3]> = s.places().map(|t| t.map(point_in_file)).collect();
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
        Ok(Self {
            points,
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

#[cfg(test)]
mod tests;
