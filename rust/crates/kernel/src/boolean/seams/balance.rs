//! What `rust/proofs/geometry/solids` proves about the stops on a line, asked of finished edges

use super::{Edges, Source};
use crate::ids::PointId;

impl Edges {
    /// Whether each point starts as many sides of a face as it ends, for every face, and never more
    /// than one
    pub(in super::super) fn has_each_point_once(&self) -> bool {
        let mut sides: Vec<(Source, PointId, bool)> = (self.all.iter())
            .flat_map(|e| {
                [
                    (e.left, e.from, true),
                    (e.left, e.to, false),
                    (e.right, e.to, true),
                    (e.right, e.from, false),
                ]
            })
            .collect();
        sides.sort_unstable();
        let points = sides.chunk_by(|a, b| (a.0, a.1) == (b.0, b.1));
        points
            .into_iter()
            .all(|p| p.len() == 2 && !p[0].2 && p[1].2)
    }

    /// Whether no stop between two faces was left over
    pub(in super::super) fn has_even_lines(&self) -> bool {
        let mut starts: Vec<_> = (self.traces.iter())
            .map(|t| (t.first, t.second, t.starts))
            .collect();
        starts.sort_unstable();
        starts
            .chunk_by(|a, b| (a.0, a.1) == (b.0, b.1))
            .all(|line| 2 * line.iter().filter(|t| t.2).count() == line.len())
    }
}
