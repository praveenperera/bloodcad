//! Bodies as CAD programs store them: exact surfaces, each cut out along edges that it shares with
//! its neighbors
//!
//! Every edge becomes places along its curve that both of its faces use. So the triangles of two
//! faces always meet, also where the edge misses one of the surfaces a little

mod curve;
mod detail;
mod edge_spline;
pub(crate) mod error;
mod facets;
mod fill;
pub(crate) mod fit;
mod flat;
mod knots;
mod rings;
mod roll;
mod sew;
mod sheet;
mod simplest;
mod surface;
mod swept;
#[cfg(test)]
mod tests;
mod unroll;
mod way;
mod work;

pub use curve::EdgeCurve;
pub use edge_spline::EdgeSpline;
pub use surface::{SplineQuery, SurfaceSpline, TrimmedSurface};
pub use swept::SweptSpline;

use crate::bounds::Bounds;
use crate::faces::FaceNumber;
use crate::ids::{PointId, Table, id};
use crate::solid::Solid;
use crate::surface::Surface;
use crate::tolerance::Tolerance;
use crate::vector::{V2, V3};
use error::{
    TrimmedError,
    TrimmedErrorKind::{BrokenOutline, NoCorner, NoPlainSurface, OpenEdge},
};
use rings::without_edge_seams;

id! {
    /// A corner of a [`TrimmedBody`]
    CornerNumber
}
id! {
    /// An edge of a [`TrimmedBody`]
    EdgeNumber
}

/// A body as CAD programs store it: exact surfaces, each cut out along edges that it shares with its
/// neighbors
///
/// [`to_solid`](Self::to_solid) proves that it is one. Until then the numbers in it may lead nowhere
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrimmedBody {
    /// Where the edges start and end
    pub corners: Table<CornerNumber, V3>,
    /// The lines between the faces
    pub edges: Table<EdgeNumber, TrimmedEdge>,
    /// The pieces of surfaces that enclose the material
    pub faces: Table<FaceNumber, TrimmedFace>,
}

/// An edge from one corner to another. A closed one has the same corner twice
#[derive(Clone, Debug, PartialEq)]
pub struct TrimmedEdge {
    /// Where it starts
    pub from: CornerNumber,
    /// Where it ends
    pub to: CornerNumber,
    /// The way between them
    pub curve: EdgeCurve,
    /// The curve runs from `to` to `from`
    pub reversed: bool,
}

/// An edge as a part of an outline
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EdgeUse {
    /// The edge
    pub edge: EdgeNumber,
    /// Whether the outline runs from the first corner of the edge to its second
    pub forward: bool,
}

/// A piece of a surface, which says on which side the material is
#[derive(Clone, Debug, PartialEq)]
pub struct TrimmedFace {
    /// The whole surface
    pub surface: TrimmedSurface,
    /// Where the piece ends. Seen from outside the material, the face lies to the left of its
    /// outlines, so the outer one runs counterclockwise and a hole clockwise. A whole ball or ring
    /// needs no outline. An outline may run along a seam and back
    pub outlines: Vec<Vec<EdgeUse>>,
    /// Nobody knows on which side of the surface the material is, and what `surface` says is a
    /// guess. Then the body has to tell, see [`SweptSpline`]
    pub is_open_side: bool,
}

impl EdgeUse {
    /// The same edge the other way
    #[must_use]
    pub fn turned(self) -> Self {
        Self {
            forward: !self.forward,
            ..self
        }
    }
}

impl Surface {
    /// The distance of a place from a surface with a formula, and 0 for any other
    fn distance(self, p: V3) -> f64 {
        self.round_gap(p).map_or(0.0, |gap| gap.off.abs())
    }
}

impl TrimmedBody {
    /// The solid with a facet for every piece of a round face that `tolerance` asks for
    ///
    /// Every plain face keeps its exact surface, and any other is [`Free`](Surface::Free). Pieces
    /// that touch and lie on one surface are one face, as the two halves of a hole. Where facets of
    /// a thin wall would cross each other, all of them get finer, up to 16 times or to 200,000
    /// triangles. Where the edges of a face would, as at the thin end of a bent sheet, only these
    /// edges get finer, up to 256 times
    pub fn to_solid(&self, tolerance: Tolerance) -> Result<Solid, TrimmedError> {
        self.check_edges()?;
        self.with_sides_told(tolerance)
    }

    /// How far the places along the edges are from the surfaces beside them at most, in mm
    pub fn off(&self, tolerance: Tolerance) -> Result<f64, TrimmedError> {
        self.check_edges()?;
        let places = self
            .edges
            .iter()
            .map(|e| {
                let mut way = e.between(&self.corners, tolerance)?;
                way.extend([self.corners[e.from], self.corners[e.to]]);
                Ok(way)
            })
            .collect::<Result<Table<EdgeNumber, Vec<V3>>, TrimmedError>>()?;
        let mut most = 0.0f64;
        for (face, f) in self.faces.numbered() {
            let sheet = f.surface.sheet(tolerance);
            let mut near: Option<V2> = None;
            for &p in f.outlines.iter().flatten().flat_map(|u| &places[u.edge]) {
                let far = match &sheet {
                    // 0 would say that the edges fit
                    None => f
                        .surface
                        .record()
                        .round_gap(p)
                        .ok_or(NoPlainSurface { face }.at(p))?
                        .off
                        .abs(),
                    Some(s) => {
                        let uv = s.nearest(p, near);
                        near = Some(uv);
                        s.at(uv).at.distance_to(p)
                    }
                };
                // `max` leaves out what is no number, which would pass for a gap of nothing
                most = most.max(if far.is_nan() { f64::INFINITY } else { far });
            }
        }
        Ok(most)
    }

    /// The box around the edges, also when they do not make a solid. A round face can reach beyond
    /// it
    ///
    /// An edge whose curve does not lead to its corners counts with its corners only. None when there
    /// is no edge
    pub fn span(&self) -> Option<Bounds> {
        let mut places = Vec::new();
        for e in self.edges.iter() {
            let ends = self.corners.get(e.from).zip(self.corners.get(e.to));
            if let Some((&from, &to)) = ends {
                places.extend([from, to]);
                places.extend(
                    e.between(&self.corners, Tolerance::STANDARD)
                        .unwrap_or_default(),
                );
            }
        }
        (!places.is_empty()).then(|| Bounds::of(&places))
    }

    /// The first corner of the outlines of a face, to say where it is
    fn place_of(&self, face: FaceNumber) -> Option<V3> {
        let u = self.faces[face].outlines.iter().flatten().next()?;
        self.corners.get(self.edges.get(u.edge)?.from).copied()
    }

    /// The corner where an edge ends on its way
    fn last_of(&self, u: EdgeUse) -> CornerNumber {
        let e = &self.edges[u.edge];
        if u.forward { e.to } else { e.from }
    }

    /// Every outline is closed, and every edge has a face on each side
    fn check_edges(&self) -> Result<(), TrimmedError> {
        for (edge, e) in self.edges.numbered() {
            if self.corners.get(e.from).is_none() || self.corners.get(e.to).is_none() {
                return Err(NoCorner { edge }.into());
            }
        }
        // how often an edge is there forward, less how often it is there backward
        let mut uses: Table<EdgeNumber, i64> = Table::filled(self.edges.len(), 0);
        for (face, f) in self.faces.numbered() {
            let broken = || TrimmedError::from(BrokenOutline { face }).or_at(self.place_of(face));
            if f.outlines
                .iter()
                .flatten()
                .any(|u| self.edges.get(u.edge).is_none())
            {
                return Err(broken());
            }
            // two faces may meet right on the seam of a third one, so seams do not count
            for o in without_edge_seams(&f.outlines) {
                for (i, &u) in o.iter().enumerate() {
                    let next = o[(i + 1) % o.len()];
                    if self.last_of(u) != self.last_of(next.turned()) {
                        return Err(broken());
                    }
                    uses[u.edge] += if u.forward { 1 } else { -1 };
                }
            }
        }
        match uses.numbered().find(|(_, n)| **n != 0) {
            Some((edge, _)) => Err(OpenEdge.at(self.corners[self.edges[edge].from])),
            None => Ok(()),
        }
    }

    /// The number of the point that stands for a corner while faces become triangles
    fn point_of(corner: CornerNumber) -> PointId {
        use crate::ids::Id;
        PointId::new(corner.row())
    }
}
