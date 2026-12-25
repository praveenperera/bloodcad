//! The outlines of faces as rows of points, without the seams that cut a face open

use std::collections::HashMap;
use std::f64::consts::PI;

use super::surface::TrimmedSurface;
use super::work::Work;
use super::{EdgeNumber, EdgeUse, TrimmedBody};
use crate::faces::FaceNumber;
use crate::ids::{Id, PointId, Table, id};
use crate::tolerance::Tolerance;
use crate::trig::atan2;
use crate::vector::V3;

id! {
    /// A visit of an outline to a point, which can have several
    Node
}

/// The rounds that lead back to their start when every node goes on to its next one
pub(super) fn rounds(next: &Table<Node, Node>) -> Vec<Vec<Node>> {
    let mut seen = Table::filled(next.len(), false);
    let mut out = Vec::new();
    for i in next.ids() {
        let mut round = Vec::new();
        let mut at = i;
        while !seen[at] {
            seen[at] = true;
            round.push(at);
            at = next[at];
        }
        if !round.is_empty() {
            out.push(round);
        }
    }
    out
}

/// The numbers of so many nodes after the ones that are there, and the next of each on a ring
pub(super) fn ring_of(first: usize, count: usize) -> impl Iterator<Item = (Node, Node)> {
    (0..count).map(move |i| (Node::new(first + i), Node::new(first + (i + 1) % count)))
}

/// The outlines without the edges that they run along both ways
///
/// Such an edge cuts a tube open, so that it has one outline. Without it there are two, one at each
/// end
pub(super) fn without_edge_seams(outlines: &[Vec<EdgeUse>]) -> Vec<Vec<EdgeUse>> {
    let mut loops: Vec<Vec<EdgeUse>> = outlines.iter().filter(|o| !o.is_empty()).cloned().collect();
    while let Some([(l, i), (m, j)]) = seam_of(&loops) {
        let around = |k: usize, at: usize| [&loops[k][at + 1..], &loops[k][..at]].concat();
        let fresh = if l == m {
            let outer = [&loops[l][j + 1..], &loops[l][..i]].concat();
            vec![loops[l][i + 1..j].to_vec(), outer]
        } else {
            vec![[around(l, i), around(m, j)].concat()]
        };
        let mut k = 0;
        loops.retain(|_| {
            k += 1;
            k - 1 != l && k - 1 != m
        });
        loops.extend(fresh.into_iter().filter(|o| !o.is_empty()));
    }
    loops
}

/// The first edge that comes up twice, as the numbers of two outlines and the places on them
fn seam_of(loops: &[Vec<EdgeUse>]) -> Option<[(usize, usize); 2]> {
    let mut seen: HashMap<EdgeNumber, (usize, usize)> = HashMap::new();
    for (l, o) in loops.iter().enumerate() {
        for (i, u) in o.iter().enumerate() {
            if let Some(first) = seen.insert(u.edge, (l, i)) {
                return Some([first, (l, i)]);
            }
        }
    }
    None
}

impl TrimmedBody {
    /// The outlines of a face as rows of points. Seams, which only the face itself touches, are gone
    pub(super) fn rings(&self, face: FaceNumber, w: &Work) -> Vec<Vec<PointId>> {
        let f = &self.faces[face];
        let mut rings = Vec::new();
        for o in without_edge_seams(&f.outlines) {
            let mut ring = Vec::new();
            for u in o {
                let way = w.ways[u.edge].as_slice();
                if matches!(way, [a, b] if a == b) {
                    continue;
                }
                if u.forward {
                    ring.extend_from_slice(&way[..way.len() - 1]);
                } else {
                    ring.extend(way[1..].iter().rev());
                }
            }
            if !ring.is_empty() {
                rings.push(ring);
            }
        }
        f.surface.parted_rings(rings, &w.points)
    }
}

impl TrimmedSurface {
    /// The same rows, with other ways through a point where several of them meet, so that each piece
    /// of the face has its own
    ///
    /// Two holes that share a corner become one, as the face ends between them there. So no triangle
    /// has to fit into a gap without width
    fn parted_rings(
        &self,
        rings: Vec<Vec<PointId>>,
        points: &Table<PointId, V3>,
    ) -> Vec<Vec<PointId>> {
        let mut ids: Table<Node, PointId> = Table::new();
        let mut next: Table<Node, Node> = Table::new();
        let mut visits: HashMap<PointId, Vec<Node>> = HashMap::new();
        let mut shared = Vec::new();
        for ring in &rings {
            for ((node, after), &id) in ring_of(ids.len(), ring.len()).zip(ring) {
                let row = visits.entry(id).or_default();
                row.push(node);
                if row.len() == 2 {
                    shared.push(id);
                }
                ids.push(id);
                next.push(after);
            }
        }
        if shared.is_empty() {
            return rings;
        }
        let mut last = next.clone();
        for (i, &after) in next.numbered() {
            last[after] = i;
        }
        let sheet = self.sheet(Tolerance::STANDARD);
        let mut onward = next.clone();
        for id in shared {
            let p = points[id];
            let up = match &sheet {
                Some(own) => own.normal(own.nearest(p, None)),
                None => self.record().outward_beside(p).map(|d| d.vector()),
            };
            // the tip of a cone has no such order
            let Some(up) = up else { continue };
            for &i in &visits[&id] {
                let x = points[ids[last[i]]] - p;
                let y = up.cross(x);
                // the face lies between the way in and the nearest way out to the right of it
                let mut least = f64::INFINITY;
                for &j in &visits[&id] {
                    let way = points[ids[next[j]]] - p;
                    let mut angle = atan2(-way.dot(y), way.dot(x));
                    if angle <= 1e-9 {
                        angle += 2.0 * PI;
                    }
                    if angle < least {
                        least = angle;
                        onward[i] = next[j];
                    }
                }
            }
        }
        rounds(&onward)
            .into_iter()
            .map(|r| r.into_iter().map(|i| ids[i]).collect())
            .collect()
    }
}
