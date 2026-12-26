//! From a body of trimmed faces to a solid, with finer facets where they help

use std::collections::HashSet;
use std::sync::Arc;

use super::error::{
    TrimmedError,
    TrimmedErrorKind::{BadOutlines, BadSeam, EitherSide, Shape, Tangled},
};
use super::facets::Facets;
use super::fill::{FaceShape, INNER_SLACK};
use super::work::Work;
use super::{EdgeNumber, TrimmedBody};
use crate::budget::{Limit, step};
use crate::error::ShapeErrorKind::{Nothing, TooFine};
use crate::faces::{FaceGeometry, FaceNumber, Faces, SmoothPatch, SurfaceAccuracy, root_of};
use crate::ids::{PointId, Table};
use crate::nearest::closest_on_triangle;
use crate::solid::{Draft, Solid};
use crate::tolerance::{LEVEL, SPECK, Tolerance};
use crate::vector::V3;

/// Each more doubles the number of bodies to try
const MOST_OPEN_SIDES: usize = 4;

/// A body of more triangles than this is not tried with finer ones. A thin wall of it would have
/// come out well by then
const MOST_RETRIED: usize = 200_000;

/// Edges with more points than this do not get finer to come apart. Those that nearly touch in a
/// real part belong to a few faces
const MOST_RETRIED_POINTS: usize = 20_000;

/// A seam this many times the tolerance away from the triangles of its face lies on another part of
/// the surface
const SEAM_SLACK: f64 = 4.0;

/// What the seams of a face, which are the edges that it has twice, say about its side
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Seam {
    /// It has none that lies on its surface, or never became triangles
    #[default]
    Silent,
    /// The triangles of the face reach it
    Covered,
    /// It lies on another part of the surface than the triangles
    Missed,
}

type Seams = Table<FaceNumber, Seam>;

/// How the last try to make a solid ended
struct Outcome {
    made: Result<Solid, TrimmedError>,
    seams: Seams,
    /// It failed, but more triangles than are allowed might have made one. So the failure does not
    /// show that the faces are wrong
    is_cut_short: bool,
}

/// How many times finer than asked for the facets of a body and those of its edges are
struct Detail {
    body: f64,
    edges: Table<EdgeNumber, f64>,
}

/// What became finer
#[derive(Clone, Copy, PartialEq, Eq)]
enum More {
    /// Edges around the crossed faces
    Edges,
    /// The whole body, as those edges are as fine as they get
    Body,
    Nothing,
}

/// What came out of making facets, also when they do not make a solid
struct Try {
    /// The number of triangles
    count: usize,
    /// The number of points along the edges, if it got that far
    points: Option<usize>,
    /// The faces whose edges cross
    crossed: Vec<FaceNumber>,
    seams: Seams,
}

impl Detail {
    /// Asks for more detail around the crossed faces, and for more everywhere when that is used up
    fn refine(&mut self, b: &TrimmedBody, crossed: &[FaceNumber]) -> More {
        let own: HashSet<EdgeNumber> = crossed
            .iter()
            .flat_map(|&f| b.faces[f].outlines.iter().flatten())
            .map(|u| u.edge)
            .filter(|&e| self.edges[e] < 256.0)
            .collect();
        if !own.is_empty() {
            for e in own {
                self.edges[e] *= 4.0;
            }
            return More::Edges;
        }
        if self.body >= 16.0 {
            return More::Nothing;
        }
        self.body *= 4.0;
        More::Body
    }
}

impl Tolerance {
    fn finer(self, times: f64) -> Self {
        Self {
            chord: (self.chord / times).max(SPECK),
            step: self.step / times.sqrt(),
        }
    }
}

impl TrimmedBody {
    /// The solid, with the material on the side of each open face that makes one
    pub(super) fn with_sides_told(&self, tolerance: Tolerance) -> Result<Solid, TrimmedError> {
        let open: Vec<FaceNumber> = self
            .faces
            .numbered()
            .filter(|(_, f)| f.is_open_side)
            .map(|(i, _)| i)
            .collect();
        let mut first = self.refined(tolerance);
        if open.is_empty() {
            return first.made;
        }
        // a seam lies on its face, which tells the side of most
        let mut sides = self.clone();
        let wrong: Vec<FaceNumber> = open
            .iter()
            .copied()
            .filter(|&f| first.seams[f] == Seam::Missed)
            .collect();
        if !wrong.is_empty() {
            for f in wrong {
                sides.turn_over(f);
            }
            first = sides.refined(tolerance);
        }
        // and for the others only one way makes a solid. If both do, nobody knows what is meant
        let left: Vec<FaceNumber> = open
            .into_iter()
            .filter(|&f| first.seams[f] != Seam::Covered)
            .collect();
        let Some(&unknown) = left.first() else {
            return first.made;
        };
        let either =
            || Err(TrimmedError::from(EitherSide { face: unknown }).or_at(self.place_of(unknown)));
        if left.len() > MOST_OPEN_SIDES {
            return either();
        }
        // a way that a limit stopped may have made one as well, so no other wins against it unless
        // seams say so
        let mut is_any_cut_short = first.is_cut_short;
        let mut is_sure = false;
        let mut made = first.made;
        for way in 1..1usize << left.len() {
            let mut other = sides.clone();
            for (i, &f) in left.iter().enumerate() {
                if way >> i & 1 == 1 {
                    other.turn_over(f);
                }
            }
            let tried = other.refined(tolerance);
            is_any_cut_short |= tried.is_cut_short;
            if tried.made.is_err() {
                continue;
            }
            if made.is_ok() {
                return either();
            }
            made = tried.made;
            is_sure = left.iter().all(|&f| tried.seams[f] == Seam::Covered);
        }
        if is_any_cut_short && !is_sure && made.is_ok() {
            return Err(TooFine.into());
        }
        made
    }

    /// Puts the material on the other side of a face
    fn turn_over(&mut self, face: FaceNumber) {
        let f = &mut self.faces[face];
        f.surface = f.surface.other_side();
    }

    /// The solid as the faces say, with finer facets where they help
    fn refined(&self, tolerance: Tolerance) -> Outcome {
        let mut work = Detail {
            body: 1.0,
            edges: Table::filled(self.edges.len(), 1.0),
        };
        let mut crossed: Option<TrimmedError> = None;
        // the last outlines still crossed with the finest edges, so they do for good
        let mut is_settled = false;
        loop {
            let mut tried = Try {
                count: 0,
                points: None,
                crossed: Vec::new(),
                seams: Table::filled(self.faces.len(), Seam::Silent),
            };
            let done = self.faceted(tolerance, &work, &mut tried);
            let problem = done.as_ref().err().map(|e| e.kind);
            // each time takes about four times as many triangles, or twice as many points along the
            // edges
            let (may_help, is_too_large) = match problem {
                Some(Tangled) => (true, tried.count > MOST_RETRIED / 4),
                Some(BadOutlines { .. }) => (true, tried.points.unwrap_or(0) > MOST_RETRIED_POINTS),
                _ => (false, false),
            };
            let more = if may_help {
                work.refine(self, &tried.crossed)
            } else {
                More::Nothing
            };
            // a try whose edges take too many points has no outlines, and says nothing new about
            // them
            if tried.points.is_some() {
                is_settled = matches!(problem, Some(BadOutlines { .. })) && more != More::Edges;
            }
            let is_too_fine = problem == Some(Shape(TooFine));
            if more == More::Nothing || is_too_large {
                let is_stopped = is_too_large && more != More::Nothing;
                return Outcome {
                    // that edges cannot get any finer is not what is wrong with the body
                    made: match crossed {
                        Some(e) if is_too_fine => Err(e),
                        _ => done,
                    },
                    seams: tried.seams,
                    is_cut_short: !is_settled && (is_stopped || is_too_fine),
                };
            }
            if matches!(problem, Some(BadOutlines { .. })) {
                crossed = done.err();
            }
        }
    }

    /// The points along all edges
    fn work(&self, tolerance: Tolerance, detail: &Detail) -> Result<Work, TrimmedError> {
        let mut w = Work {
            points: self.corners.iter().copied().collect(),
            ways: Table::with_capacity(self.edges.len()),
            tolerance,
        };
        // an edge without length is one corner, whatever the file calls its two ends
        let mut same: Table<PointId, PointId> = w.points.ids().collect();
        for e in self.edges.iter() {
            let ends = [e.from, e.to].map(|c| root_of(&same, Self::point_of(c)));
            let long = self.corners[e.from].distance_to(self.corners[e.to]);
            if ends[0] != ends[1] && long <= LEVEL && e.is_short(&self.corners) {
                same[ends[0].max(ends[1])] = ends[0].min(ends[1]);
            }
        }
        for (i, e) in self.edges.numbered() {
            let ends = [e.from, e.to].map(|c| root_of(&same, Self::point_of(c)));
            let mut way = vec![ends[0]];
            if e.from == e.to || ends[0] != ends[1] {
                let places = e.between(&self.corners, tolerance.finer(detail.edges[i]))?;
                way.extend(places.into_iter().map(|p| w.points.push(p)));
            }
            way.push(ends[1]);
            w.ways.push(way);
        }
        Ok(w)
    }

    fn faceted(
        &self,
        wanted: Tolerance,
        detail: &Detail,
        tried: &mut Try,
    ) -> Result<Solid, TrimmedError> {
        let asked = wanted.finer(detail.body);
        // so that nothing misses by more than somebody asked for
        let tolerance = Tolerance {
            chord: asked.chord / INNER_SLACK,
            step: asked.step,
        };
        let mut w = self.work(tolerance, detail)?;
        tried.points = Some(w.points.len());
        // a face that needs one more point on an edge gets it before anybody uses that edge
        let mut shapes: Vec<FaceShape> = Vec::with_capacity(self.faces.len());
        for face in self.faces.ids() {
            match self.rolled(face, &mut w) {
                Ok(shape) => shapes.push(shape),
                Err(BadOutlines { .. }) => tried.crossed.push(face),
                Err(e) => return Err(TrimmedError::from(e).or_at(self.place_of(face))),
            }
        }
        self.check_crossed(tried)?;
        let mut facets = Facets::default();
        for (face, shape) in self.faces.ids().zip(&shapes) {
            let rings = self.rings(face, &w);
            let made = match shape.triangles(face, &rings, &mut w) {
                Ok(made) => made,
                Err(e) if matches!(e.kind, BadOutlines { .. }) => {
                    tried.crossed.push(face);
                    continue;
                }
                Err(e) => return Err(e.or_at(self.place_of(face))),
            };
            if !rings.is_empty() {
                tried.seams[face] = self.seam_of(face, &made, &w, SEAM_SLACK * wanted.chord)?;
            }
            for t in made {
                let [a, b, c] = t;
                // the tip of a cone is one point for every angle, so a triangle between two of them
                // is a line
                if a != b && b != c && c != a {
                    facets.push(t, face);
                }
            }
        }
        self.check_crossed(tried)?;
        if let Some((face, _)) = tried.seams.numbered().find(|(_, s)| **s == Seam::Missed) {
            return Err(TrimmedError::from(BadSeam { face }).or_at(self.place_of(face)));
        }
        tried.count = facets.of.len();
        facets.part_doubled(&mut w.points);
        facets.part_sheets(&mut w.points);
        // two sheets can still hang together at both ends of a line where the body touches itself
        if facets.split_touching(&mut w.points) {
            facets.part_sheets(&mut w.points);
        }
        let (points, triangles) = facets.used(&w.points);
        let geometries = self.faces.map(|face| match &face.surface {
            super::TrimmedSurface::Spline { spline, outward } => {
                let mut seen_edges = HashSet::new();
                let mut boundaries = Vec::new();
                for u in face.outlines.iter().flatten() {
                    if !seen_edges.insert(u.edge) {
                        continue;
                    }
                    let edge = &self.edges[u.edge];
                    if edge.from != edge.to && edge.is_short(&self.corners) {
                        continue;
                    }
                    boundaries.push(edge.curve.clone());
                }
                FaceGeometry::Spline(Box::new(
                    SmoothPatch::new(Arc::new(spline.clone()), *outward, SurfaceAccuracy::Exact)
                        .with_boundaries(boundaries),
                ))
            }
            _ => FaceGeometry::Plain(face.surface.record()),
        });
        let faces = Faces::with_geometries(facets.of, geometries);
        let mut s = Solid::from_triangles(points, triangles, Some(faces))?;
        // where a body touches itself along a line, two points lie at one place, and a triangle can
        // lead from one to the other
        let is_short = |&[a, b, c]: &[V3; 3]| {
            [(a, b), (b, c), (c, a)]
                .iter()
                .any(|(p, q)| (*q - *p).len() <= SPECK)
        };
        if s.places().any(|t| is_short(&t)) {
            s = cleaned(s)?;
        }
        if s.self_crossing()?.is_some() {
            // two edges that nearly run along each other leave a sliver, which may cross its
            // neighbors
            s = cleaned(s)?;
            if let Some(p) = s.self_crossing()? {
                return Err(Tangled.at(p));
            }
        }
        Ok(s.with_flush_faces_joined())
    }

    /// Fails with the first face whose outlines cross
    fn check_crossed(&self, tried: &Try) -> Result<(), TrimmedError> {
        match tried.crossed.first() {
            Some(&face) => Err(TrimmedError::from(BadOutlines { face }).or_at(self.place_of(face))),
            None => Ok(()),
        }
    }

    /// Whether the edges that a face has twice lie on its triangles
    ///
    /// The outlines without them do not tell on which side of them a ball goes on, if the surface
    /// points the wrong way
    fn seam_of(
        &self,
        face: FaceNumber,
        made: &[[PointId; 3]],
        w: &Work,
        slack: f64,
    ) -> Result<Seam, Limit> {
        let f = &self.faces[face];
        let mut seen = HashSet::new();
        let mut out = Seam::Silent;
        for u in f.outlines.iter().flatten() {
            if seen.insert(u.edge) {
                continue;
            }
            step(made.len())?;
            let way = &w.ways[u.edge];
            // a place in the middle, as its ends touch the outlines
            let middle = match way.as_slice() {
                [a, b] => (w.points[*a] + w.points[*b]) * 0.5,
                more => w.points[more[more.len() / 2]],
            };
            let near = made
                .iter()
                .map(|t| closest_on_triangle(middle, t.map(|i| w.points[i])))
                .fold(f64::INFINITY, |near, q| near.min(middle.distance_to(q)));
            if near <= slack {
                out = Seam::Covered;
                continue;
            }
            // some files have a straight line there on a bent surface, which tells nothing
            let miss = match f.surface.sheet(w.tolerance) {
                Some(sheet) => sheet.at(sheet.nearest(middle, None)).at.distance_to(middle),
                None => f.surface.record().distance(middle),
            };
            if miss <= slack {
                return Ok(Seam::Missed);
            }
        }
        Ok(out)
    }
}

/// The solid without slivers and lines
fn cleaned(s: Solid) -> Result<Solid, TrimmedError> {
    let all = Table::filled(s.triangle_count(), true);
    let out = Draft::from(s)
        .cleaned(&all, SPECK)?
        .ok_or(TrimmedError::from(Nothing))?;
    Ok(out.solid)
}
