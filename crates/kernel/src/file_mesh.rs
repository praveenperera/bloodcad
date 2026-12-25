//! The triangles of solids as a file for a slicer holds them

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::budget::Limit;
use crate::facet::Facet;
use crate::fold::fold_in_file;
use crate::ids::{Id, Side, Table, Triangle};
use crate::in_file::{JoinedInFile, PlaceOrder, grain, join_in_file, round32};
use crate::solid::{Solid, shells_of};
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
    /// A triangle whose corners lie on one line once coordinates are rounded to 32 bits, or a solid
    /// of which nothing is left then
    FlatTriangle,
    /// A solid whose surface lies on itself or passes through itself once coordinates are rounded
    /// to 32 bits, or has no volume left. It has a wall, a gap or an edge too thin for the file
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

/// What happens with a triangle whose corners rounding puts into one place
#[derive(Clone, Copy, PartialEq, Eq)]
enum Vanishing {
    /// The file does without it, as it covers nothing
    LeftOut,
    Refused,
}

/// Triangles the way a slicer reads them: points rounded to 32 bits, with one number for each place
///
/// Every edge has exactly two triangles, and no triangle is flat. No surface lies on itself, and no
/// triangle passes through another one of the same solid. A triangle that rounding took away is left
/// out, as in every other file of a part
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
        Self::checked(&solids, Vanishing::LeftOut)
    }

    fn checked(solids: &[&Solid], vanishing: Vanishing) -> Result<Self, FileError> {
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
        } = joined(solids);
        if kept.len() < count && vanishing == Vanishing::Refused {
            return Err(FileError::FlatTriangle);
        }
        let mut edges: HashSet<(u32, u32)> = HashSet::with_capacity(3 * triangles.len());
        let sides = triangles
            .iter()
            .flat_map(|&[a, b, c]| [(a, b), (b, c), (c, a)]);
        for side in sides {
            if !edges.insert(side) {
                return Err(FileError::TouchingSurfaces);
            }
        }
        drop(edges);
        let mut normals = Vec::with_capacity(triangles.len());
        let (mut start, mut left) = (0, (&triangles[..], &kept[..]));
        for s in solids {
            let end = start + s.triangle_count();
            let count = left.1.partition_point(|&k| k < end);
            let (own, own_kept) = (&left.0[..count], &left.1[..count]);
            left = (&left.0[count..], &left.1[count..]);
            let first = start;
            let own_kept = own_kept.iter().map(|&k| Triangle::new(k - first));
            start = end;
            if own.is_empty() {
                return Err(FileError::FlatTriangle);
            }
            let pair = if own.len() == s.triangle_count() {
                Cow::Borrowed(s.pair())
            } else {
                Cow::Owned(paired(own))
            };
            let places: Vec<[V3; 3]> = own.iter().map(|t| t.map(|p| points[p as usize])).collect();
            if fold_in_file(&places, &pair)?.is_some() {
                return Err(FileError::FoldedTriangles);
            }
            let facets: Table<Triangle, Facet> = places
                .iter()
                .map(|&t| Facet::new(t, SPECK.max(grain(&t))))
                .collect();
            if facets.iter().any(|f| f.normal.len() == 0.0) {
                return Err(FileError::FlatTriangle);
            }
            if facet_flaws(&facets, &pair)?.tangled || !keeps_insides(s, &places, &pair, own_kept) {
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
        const TITLE: &[u8] = b"FerusCAD, millimeters";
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

/// The other side of each edge of a solid that some of its triangles are gone from, where no edge
/// has more than two sides
///
/// Each of them has one still: a triangle with two corners at one place has a third that it goes to
/// and comes back from, so it takes a side away on both sides of an edge or on none
fn paired(triangles: &[[u32; 3]]) -> Table<Side, Side> {
    let ends = || {
        let of = |&[a, b, c]: &[u32; 3]| [(a, b), (b, c), (c, a)];
        triangles.iter().flat_map(of)
    };
    let sides: HashMap<(u32, u32), Side> = ends().zip((0..).map(Side::new)).collect();
    ends().map(|(from, to)| sides[&(to, from)]).collect()
}

/// Whether each surface still has a volume, on the side where it was before rounding
///
/// A body that rounding presses flat can consist of needles only, which no search for folds sees.
/// `kept` has the triangle of the solid that each of the places comes from
fn keeps_insides(
    s: &Solid,
    places: &[[V3; 3]],
    pair: &Table<Side, Side>,
    kept: impl Iterator<Item = Triangle>,
) -> bool {
    let shells = shells_of(pair);
    let mut insides = vec![[Inside::default(); 2]; shells.count];
    for ((&shell, &place), t) in shells.of.iter().zip(places).zip(kept) {
        let [before, after] = &mut insides[shell.row()];
        before.add(s.triangle(t));
        after.add(place);
    }
    insides
        .iter()
        .all(|[before, after]| after.side().is_some_and(|side| before.side() == Some(side)))
}

/// Six times the volume that a surface goes around, summed up from its first corner
#[derive(Clone, Copy, Default)]
struct Inside {
    from: Option<V3>,
    size: f64,
    noise: f64,
}

impl Inside {
    fn add(&mut self, [a, b, c]: [V3; 3]) {
        let from = *self.from.get_or_insert(a);
        let part = (a - from).dot((b - from).cross(c - from));
        self.size += part;
        self.noise += part.abs() * 1e-12;
    }

    /// Whether it is that of a body and not of a cavity. None when it has no volume
    fn side(self) -> Option<bool> {
        (self.size.abs() > self.noise).then_some(self.size > 0.0)
    }
}

impl Solid {
    /// Whether a file holds every triangle of this solid, closed and free of crossings
    ///
    /// Stricter than [`FileMesh::new`], which leaves out a triangle that rounding takes away. A part
    /// can be written then, but a step that still has a choice looks for a shape without such
    /// slivers
    pub(crate) fn keeps_every_triangle_in_file(&self) -> bool {
        FileMesh::checked(&[self], Vanishing::Refused).is_ok()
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
