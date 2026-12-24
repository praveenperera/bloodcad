//! The faces, edges and corners of a solid

mod curvature;
mod edges;
mod faces;
pub(crate) mod finder;
mod found;
mod loops;
mod near;
pub(crate) mod short;
mod summary;

use crate::budget::check_budget;
use crate::chosen::{ChosenEdges, ChosenFaces, FacesFrom, Mark, sorted_once};
use crate::gap::{point_segment_gap2, point_triangle_gap2};
use crate::ids::{Table, Triangle, id};
use crate::inspect_error::{
    InspectError,
    InspectErrorKind::{BadNumber, Empty, Foreign},
};
use crate::nearest::closest_on_triangle;
use crate::plane::Direction;
use crate::solid::Solid;
use crate::surface::Surface;
use crate::tolerance::REACH;
use crate::trig::atan2;
use crate::vector::V3;

pub(crate) use faces::FACE_FLAT;
use faces::FaceGroups;

pub use curvature::Curvature;
pub use edges::{Edge, EdgeKind, Vertex};
pub use faces::Face;
pub use finder::{
    EdgeFinder, EdgeRule, EdgeShape, FaceFinder, FaceRule, FaceShape, Finder, FinderOrder,
    LoopFinder, LoopRule, Rule, SIZE_SLACK, Test, VertexFinder, VertexRule,
};
pub use found::Found;
pub use loops::{FaceLoop, Outlines};
pub use near::{Miss, NearMiss, Size, SizeGap};
pub use summary::SolidSummary;

id! {
    /// A face of a [`Topology`]
    FaceId
}
id! {
    /// An edge of a [`Topology`]
    EdgeId
}
id! {
    /// A corner of a [`Topology`]
    VertexId
}

/// Where a face, edge or corner comes from: the solid, the face that each triangle went to, and the
/// edges between them
///
/// The same triangles in other groups have other faces or edges, so those are foreign too
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Grouping {
    solid: Mark,
    groups: Mark,
}

impl Grouping {
    /// The solid that it groups
    pub(crate) fn solid(self) -> Mark {
        self.solid
    }
}

/// The faces, edges and corners of one solid
///
/// A part that was built knows the surface behind each triangle. Triangles that touch and lie on
/// one and the same surface are one face. The border between two faces is an edge. It ends at a
/// corner, where three or more borders meet or where it turns by more than 30 degrees
///
/// Faces, edges and corners belong to the solid that they came from. Every call that takes one
/// refuses those of another solid with `Foreign`, and those of the same one when its triangles fall
/// into other faces or its faces meet in other edges
#[derive(Clone, Debug)]
pub struct Topology<'s> {
    solid: &'s Solid,
    of: Grouping,
    faces: Table<FaceId, Face>,
    edges: Table<EdgeId, Edge>,
    vertices: Table<VertexId, Vertex>,
    face_of: Table<Triangle, FaceId>,
    /// The edges around each face, in rising order
    rims: Table<FaceId, Vec<EdgeId>>,
}

/// Where a point lies in relation to a face
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaceSpot {
    /// On the face and not on its border
    Inside,
    /// On the border of the face
    Border,
    /// Off the face
    Off,
}

/// The angle between two vectors in radians, accurate near zero too
pub(crate) fn angle_between(a: V3, b: V3) -> f64 {
    atan2(a.cross(b).len(), a.dot(b))
}

impl Solid {
    /// Groups the triangles into faces and finds the edges between them
    pub fn topology(&self) -> Result<Topology<'_>, InspectError> {
        check_budget()?;
        let FaceGroups {
            all: groups,
            face_of,
        } = self.group_faces()?;
        check_budget()?;
        let traced = edges::Borders::new(self, &groups, &face_of).trace();
        // the same faces can have other edges between them, when their surfaces are known in one
        // case only
        let by_face = face_of.iter().fold(Mark::START, |d, &f| d.with(f));
        let end = self.corners().len() as u64;
        let by_edge = traced.edges.iter().fold(by_face, |d, e| {
            e.sides.iter().fold(d, |d, &h| d.with(h)).stirred(end)
        });
        let of = Grouping {
            solid: self.mark(),
            groups: by_edge,
        };
        let faces: Table<FaceId, Face> = groups
            .numbered()
            .map(|(id, g)| self.measure_face(of, id, g))
            .collect();
        let edges: Table<EdgeId, Edge> = traced
            .edges
            .numbered()
            .map(|(id, e)| Edge::new(self, of, id, e, &face_of))
            .collect();
        let vertices = traced
            .tips
            .numbered()
            .map(|(id, &point)| Vertex::new(self, of, id, point))
            .collect();
        let mut rims = Table::filled(faces.len(), Vec::new());
        for (id, e) in edges.numbered() {
            for f in e.face_ids() {
                rims[f].push(id);
            }
        }
        Ok(Topology {
            solid: self,
            of,
            faces,
            edges,
            vertices,
            face_of,
            rims,
        })
    }
}

impl<'s> Topology<'s> {
    /// All faces, in the order of their first triangle
    pub fn faces(&self) -> &Table<FaceId, Face> {
        &self.faces
    }

    /// All edges
    pub fn edges(&self) -> &Table<EdgeId, Edge> {
        &self.edges
    }

    /// All corners
    pub fn vertices(&self) -> &Table<VertexId, Vertex> {
        &self.vertices
    }

    /// The solid that was grouped
    pub fn solid(&self) -> &'s Solid {
        self.solid
    }

    pub(crate) fn grouping(&self) -> Grouping {
        self.of
    }

    /// The face that each triangle went to
    pub(crate) fn face_of(&self) -> &Table<Triangle, FaceId> {
        &self.face_of
    }

    /// The edges around each face
    pub(crate) fn rims(&self) -> &Table<FaceId, Vec<EdgeId>> {
        &self.rims
    }

    pub(crate) fn own_face(&self, f: &Face) -> Result<FaceId, InspectError> {
        self.own(f.grouping(), f.id())
    }

    pub(crate) fn own_edge(&self, e: &Edge) -> Result<EdgeId, InspectError> {
        self.own(e.grouping(), e.id())
    }

    pub(crate) fn own_vertex(&self, c: &Vertex) -> Result<VertexId, InspectError> {
        self.own(c.grouping(), c.id())
    }

    pub(crate) fn own_loop(&self, l: &FaceLoop) -> Result<FaceId, InspectError> {
        self.own(l.grouping(), l.face())
    }

    fn own<I>(&self, of: Grouping, id: I) -> Result<I, InspectError> {
        if of == self.of {
            Ok(id)
        } else {
            Err(Foreign.into())
        }
    }

    /// The edges around a face. A whole sphere has none
    pub fn edges_of(&self, f: &Face) -> Result<Found<&Edge>, InspectError> {
        let f = self.own_face(f)?;
        Ok(self.rims[f].iter().map(|&e| &self.edges[e]).collect())
    }

    /// The faces on both sides of an edge
    pub fn faces_of(&self, e: &Edge) -> Result<[&Face; 2], InspectError> {
        self.own_edge(e)?;
        Ok(e.face_ids().map(|f| &self.faces[f]))
    }

    /// The faces that share an edge with a face. Faces that only touch at a corner do not count
    pub fn neighbors_of(&self, f: &Face) -> Result<Found<&Face>, InspectError> {
        let f = self.own_face(f)?;
        let beyond = self.rims[f].iter().map(|&e| self.edges[e].beyond(f));
        Ok(self.faces_in(beyond.collect()))
    }

    /// The edges between two faces
    pub fn edges_between(&self, a: &Face, b: &Face) -> Result<Found<&Edge>, InspectError> {
        let (a, b) = (self.own_face(a)?, self.own_face(b)?);
        let both = [a.min(b), a.max(b)];
        let rim = self.rims[a].iter().map(|&e| &self.edges[e]);
        Ok(rim.filter(|e| e.face_ids() == both).collect())
    }

    /// The corners on the border of a face
    pub fn vertices_of(&self, f: &Face) -> Result<Found<&Vertex>, InspectError> {
        let f = self.own_face(f)?;
        let ends = self.rims[f].iter().filter_map(|&e| self.edges[e].end_ids());
        let ids = sorted_once(ends.flatten().collect());
        Ok(ids.into_iter().map(|v| &self.vertices[v]).collect())
    }

    /// The corners at the start and end of an edge. `None` when it closes without a corner
    pub fn ends_of(&self, e: &Edge) -> Result<Option<[&Vertex; 2]>, InspectError> {
        self.own_edge(e)?;
        Ok(e.end_ids().map(|ends| ends.map(|v| &self.vertices[v])))
    }

    fn edges_ending_at(&self, c: VertexId) -> impl Iterator<Item = &Edge> {
        let ends_here = move |e: &&Edge| e.end_ids().is_some_and(|ends| ends.contains(&c));
        self.edges.iter().filter(ends_here)
    }

    /// The edges that end at a corner
    pub fn edges_at(&self, c: &Vertex) -> Result<Found<&Edge>, InspectError> {
        let c = self.own_vertex(c)?;
        Ok(self.edges_ending_at(c).collect())
    }

    /// The faces around a corner
    pub fn faces_at(&self, c: &Vertex) -> Result<Found<&Face>, InspectError> {
        let c = self.own_vertex(c)?;
        let around = self.edges_ending_at(c).flat_map(Edge::face_ids);
        Ok(self.faces_in(around.collect()))
    }

    fn faces_in(&self, ids: Vec<FaceId>) -> Found<&Face> {
        sorted_once(ids)
            .into_iter()
            .map(|f| &self.faces[f])
            .collect()
    }

    /// Several faces as one selection for operations such as shelling
    pub fn pick_faces<'a>(
        &self,
        faces: impl IntoIterator<Item = &'a Face>,
    ) -> Result<ChosenFaces, InspectError> {
        let mut triangles = Vec::new();
        for f in faces {
            self.own_face(f)?;
            triangles.extend_from_slice(f.triangles());
        }
        ChosenFaces::new(self.of.solid, triangles, FacesFrom::Faces).map_err(|_| Empty.into())
    }

    /// Several edges as one selection for operations such as rounding
    pub fn pick_edges<'a>(
        &self,
        edges: impl IntoIterator<Item = &'a Edge>,
    ) -> Result<ChosenEdges, InspectError> {
        let mut sides = Vec::new();
        for e in edges {
            self.own_edge(e)?;
            sides.extend_from_slice(e.leaders());
        }
        ChosenEdges::new(self.of.solid, sides).map_err(|_| Empty.into())
    }

    /// Whether a point lies on a face, on its border, or off it by more than `slack` mm
    pub fn spot_on(&self, f: &Face, p: V3, slack: f64) -> Result<FaceSpot, InspectError> {
        if !(0.0..=REACH).contains(&slack) {
            return Err(BadNumber.into());
        }
        let id = self.own_face(f)?;
        if (self.nearest_on(f, p)? - p).len() > slack {
            return Ok(FaceSpot::Off);
        }
        let is_on_rim = self.rims[id]
            .iter()
            .any(|&e| self.edges[e].distance_to(p) <= slack);
        Ok(if is_on_rim {
            FaceSpot::Border
        } else {
            FaceSpot::Inside
        })
    }

    /// The point of a face that is closest to `p`
    pub fn nearest_on(&self, f: &Face, p: V3) -> Result<V3, InspectError> {
        self.closest_triangle(f, p).map(|(_, at)| at)
    }

    /// The direction away from the material at the point of a face closest to `p`
    ///
    /// It is the direction of the surface that the facets follow. On a `Free` face, and at the tip
    /// of a cone, it is that of the facet, which is off by up to half a facet's turn
    pub fn outward_at(&self, f: &Face, p: V3) -> Result<Direction, InspectError> {
        let (facet, at) = self.closest_triangle(f, p)?;
        // the tip has no direction of its own
        let is_tip =
            matches!(f.surface(), Surface::Cone { axis, .. } if axis.away(at).len() <= 1e-6);
        let known = if is_tip {
            None
        } else {
            f.surface().outward_beside(at)
        };
        Ok(known.unwrap_or_else(|| Direction::of_unit(self.solid.normal(facet).unit())))
    }

    fn closest_triangle(&self, f: &Face, p: V3) -> Result<(Triangle, V3), InspectError> {
        self.own_face(f)?;
        if !p.is_in_reach() {
            return Err(BadNumber.into());
        }
        let size = |t: Triangle| self.solid.normal(t).len();
        let mut best = f64::INFINITY;
        let mut found = (f.triangles()[0], p);
        for &t in f.triangles() {
            let q = closest_on_triangle(p, self.solid.triangle(t));
            let gap = (q - p).dot(q - p);
            // equally near triangles share the point, and the larger one has the better direction
            if gap < best || gap == best && size(t) > size(found.0) {
                best = gap;
                found = (t, q);
            }
        }
        Ok(found)
    }

    /// The corners of all triangles of a face
    fn corners_of(&self, f: &Face) -> impl Iterator<Item = V3> {
        f.triangles().iter().flat_map(|&t| self.solid.triangle(t))
    }

    /// How far a point is from the nearest place of a face
    pub(crate) fn face_distance(&self, f: &Face, p: V3) -> f64 {
        f.triangles()
            .iter()
            .map(|&t| point_triangle_gap2(p, self.solid.triangle(t)))
            .fold(f64::INFINITY, f64::min)
            .sqrt()
    }
}

impl Edge {
    /// How far a point is from the nearest place of the edge
    pub fn distance_to(&self, p: V3) -> f64 {
        self.pieces()
            .map(|piece| point_segment_gap2(p, piece))
            .fold(f64::INFINITY, f64::min)
            .sqrt()
    }
}
