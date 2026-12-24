//! The space between two heights over a patch that a drawing covers, with straight sides

use std::collections::HashMap;

use super::super::error::{DetailError, DetailErrorKind};
use super::super::project::Patch;
use super::super::tool::{LEAST_AREA, Tool};
use crate::drawing::Drawing;
use crate::error::ShapeErrorKind::Nothing;
use crate::faces::{END_FACE, FaceNumber, START_FACE};
use crate::ids::{Id, PointId, Side, Table};
use crate::mesh::height_and_normal;
use crate::plane::Plane;
use crate::skin::Span;
use crate::tolerance::{SPECK, Tolerance};
use crate::vector::V3;

/// How often thin triangles of a floor may swap sides with their neighbors
const FLOOR_PASSES: usize = 8;

/// How much the depth may differ from the one asked for, as a share. The facets of a smooth face stay
/// below
const DEPTH_SLACK: f64 = 0.04;

/// The points of a patch, or those of its floor
type Points = Table<PointId, V3>;

/// Twice the area of a triangle between numbered points, along its normal
fn normal_of(points: &Points, [a, b, c]: [PointId; 3]) -> V3 {
    (points[b] - points[a]).cross(points[c] - points[a])
}

impl Patch {
    /// Where the points of the patch go at a depth
    pub(super) fn floor(&self, depth: f64) -> Points {
        let points = self.points.iter().zip(&self.ways);
        points
            .map(|(&p, &way)| p - way * depth)
            .collect::<Vec<_>>()
            .into()
    }

    /// Where a triangle has no floor at the depth, or one that is turned over because the surface
    /// bends more tightly than the depth
    pub(super) fn floor_flaw(&self, floor: &Points, t: [PointId; 3]) -> Option<V3> {
        let [a, b, c] = t.map(|p| self.points[p]);
        let (height, normal) = height_and_normal(a, b, c);
        // the corners may be off by a speck, so a sliver has no direction
        if height <= 50.0 * SPECK {
            return None;
        }
        let is_uneven = |p: PointId| (self.ways[p].dot(normal) - 1.0).abs() > DEPTH_SLACK;
        let is_over = normal_of(floor, t).dot(normal) <= 0.0;
        let flaw = t.into_iter().find(|&p| is_uneven(p));
        flaw.or(is_over.then_some(t[0])).map(|p| self.points[p])
    }

    /// Turns the long side of thin triangles that a floor at `depth` would fold
    ///
    /// A corner that lies this close to the side across from it can move over it on the way down, as
    /// neighbors do not go quite the same way
    pub(super) fn unfold(&mut self, depth: f64) {
        let floor = self.floor(depth);
        for _ in 0..FLOOR_PASSES {
            if !self.unfold_once(&floor) {
                return;
            }
        }
    }

    /// The side of a triangle that is the longest. The first one of those as long
    fn longest_side(&self, t: [PointId; 3]) -> usize {
        let length = |k: usize| (self.points[t[(k + 1) % 3]] - self.points[t[k]]).len();
        (1..3).fold(0, |most, k| if length(k) > length(most) { k } else { most })
    }

    /// One pass over all triangles, in which each turns at most once. Tells whether any did
    fn unfold_once(&mut self, floor: &Points) -> bool {
        let mut sides: HashMap<[PointId; 2], Side> =
            HashMap::with_capacity(3 * self.triangles.len());
        for (t, &[a, b, c]) in self.triangles.iter().enumerate() {
            for (k, side) in [[a, b], [b, c], [c, a]].into_iter().enumerate() {
                sides.insert(side, Side::new(3 * t + k));
            }
        }
        let mut has_moved = vec![false; self.triangles.len()];
        let mut any = false;
        for t in 0..self.triangles.len() {
            if has_moved[t] {
                continue;
            }
            let corners = self.triangles[t];
            let longest = self.longest_side(corners);
            let [a, b, c] = [0, 1, 2].map(|k| corners[(longest + k) % 3]);
            let Some(&across) = sides.get(&[b, a]) else {
                continue;
            };
            let other = across.triangle().row();
            if has_moved[other] {
                continue;
            }
            let far = across.before();
            let d = self.triangles[other][far.row() % 3];
            // the direction of a thin triangle says nothing, but the one beside it lies on the same
            // face
            let normal =
                (normal_of(&self.points, [b, a, d]) + normal_of(&self.points, [a, b, c])).unit();
            let looks_out = |points: &Points, t| normal_of(points, t).dot(normal) > 0.0;
            if looks_out(floor, [a, b, c]) {
                continue;
            }
            let turned = [[a, d, c], [d, b, c]];
            let fits = turned
                .iter()
                .all(|&t| looks_out(floor, t) && looks_out(&self.points, t));
            if fits {
                [self.triangles[t], self.triangles[other]] = turned;
                has_moved[t] = true;
                has_moved[other] = true;
                any = true;
            }
        }
        any
    }

    /// The part of the space between two heights over the patch that a drawing covers, with straight
    /// sides
    pub(super) fn column(
        &self,
        drawing: &Drawing,
        plane: Plane,
        heights: Span,
        tolerance: Tolerance,
    ) -> Result<Tool, DetailError> {
        let slab = self.swept(heights)?;
        if let Some(at) = slab.self_crossing()? {
            return Err(DetailErrorKind::TooDeep.at(at));
        }
        let n = plane.normal().vector();
        let reach = Span::of(slab.points().iter().map(|&q| (q - plane.origin()).dot(n)));
        let foot = Plane::new(
            plane.origin() + n * (reach.low - 1.0),
            plane.x(),
            plane.normal(),
        )?;
        let column = drawing
            .clone()
            .on(foot)
            .extrude(reach.high - reach.low + 2.0, tolerance)?;
        let first = self.points.as_slice()[0];
        let solid = slab.intersect(&column).map_err(|e| {
            if e.kind == Nothing {
                DetailErrorKind::OffFace.at(first)
            } else {
                e.into()
            }
        })?;
        // the slab has a face on each side and one around it, which only shows where the floor ends
        // before the drawing
        let rim = [FaceNumber::wall(0)];
        if solid.area_of_faces(&rim) > LEAST_AREA {
            return Err(DetailErrorKind::TooDeep.at(solid.spot_on(&rim).unwrap_or(first)));
        }
        Ok(Tool {
            solid,
            lows: vec![START_FACE],
            highs: vec![END_FACE],
        })
    }
}
