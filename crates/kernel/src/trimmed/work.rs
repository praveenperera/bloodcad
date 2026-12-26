//! The points of a body while its faces become triangles, and the ways along its edges

use super::{EdgeNumber, TrimmedBody};
use crate::faces::FaceNumber;
use crate::ids::{PointId, Table};
use crate::tolerance::Tolerance;
use crate::vector::V3;

/// The points so far, and the numbers of those along each edge
///
/// The first points are the corners of the body
pub(super) struct Work {
    pub(super) points: Table<PointId, V3>,
    pub(super) ways: Table<EdgeNumber, Vec<PointId>>,
    pub(super) tolerance: Tolerance,
}

/// A step between two neighbors on the outline of a face, and a place for a point between them
#[derive(Clone, Copy, Debug)]
pub(super) struct Want {
    pub(super) from: PointId,
    pub(super) to: PointId,
    pub(super) at: V3,
}

impl Work {
    /// The edge of a face that a step belongs to, and the place on its way where the step ends
    fn step(
        &self,
        body: &TrimmedBody,
        face: FaceNumber,
        want: Want,
    ) -> Option<(EdgeNumber, usize)> {
        let ends = [[want.from, want.to], [want.to, want.from]];
        body.faces[face].outlines.iter().flatten().find_map(|u| {
            let steps = self.ways[u.edge].windows(2);
            let at = steps
                .into_iter()
                .position(|s| ends.iter().any(|e| e == s))?;
            Some((u.edge, at + 1))
        })
    }

    /// Puts a point between two neighbors on an edge of the face. Returns whether they are there
    pub(super) fn put(&mut self, body: &TrimmedBody, face: FaceNumber, want: Want) -> bool {
        let Some((edge, i)) = self.step(body, face, want) else {
            return false;
        };
        let id = self.points.push(want.at);
        self.ways[edge].insert(i, id);
        true
    }

    /// The same with the point moved onto the curve of the edge, unless that has no room for it
    pub(super) fn put_on_curve(&mut self, body: &TrimmedBody, face: FaceNumber, want: Want) {
        let Some((edge, i)) = self.step(body, face, want) else {
            return;
        };
        let at = body.edges[edge].beside(want.at);
        let (p, q) = (self.points[want.from], self.points[want.to]);
        // a corner can lie off its curve, and halves towards it would only crowd at the end of the
        // curve
        if at.distance_to(p).min(at.distance_to(q)) >= p.distance_to(q) / 4.0 {
            let id = self.points.push(at);
            self.ways[edge].insert(i, id);
        }
    }
}
