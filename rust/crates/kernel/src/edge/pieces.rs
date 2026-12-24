//! The parts of a round between the sharp corners of its edge

use crate::edge::cut::EdgeCut;
use crate::edge::walk::SAME_FACE;
use crate::edge::work::{EdgeChain, Passing};
use crate::faces::FaceNumber;
use crate::ids::Side;
use crate::solid::Solid;
use crate::tolerance::SPECK;

/// The sections `first..end` between two sharp corners or ends of an edge
///
/// The faces that are only `before` the piece count for the sections up to `half`, and those `past`
/// it for the others. In a drop with a single corner each side of the tip is past the other one,
/// and both belong to the same piece
#[derive(Clone, Debug)]
pub(super) struct EdgePiece {
    pub(super) first: usize,
    pub(super) half: usize,
    pub(super) end: usize,
    pub(super) before: Vec<FaceNumber>,
    pub(super) past: Vec<FaceNumber>,
}

impl EdgePiece {
    /// The numbers of its sections
    pub(super) fn sections(&self) -> std::ops::Range<usize> {
        self.first..self.end
    }
}

/// The pieces of a row between its sharp corners. The sections at the corners belong to none
pub(super) fn pieces(s: &Solid, c: &EdgeChain, row: &[EdgeCut]) -> Vec<EdgePiece> {
    let n = c.sides.len();
    let corners: Vec<usize> = (usize::from(!c.is_closed)..n)
        .filter(|&i| {
            let Passing { into, out } = c.beside(i);
            s.turns_sharply(into, out)
        })
        .collect();
    let around = match (corners.first(), corners.last()) {
        (Some(&first), Some(&last)) if c.is_closed => Some((first, last)),
        _ => None,
    };
    if c.is_closed && around.is_none() {
        return vec![EdgePiece {
            first: 0,
            half: 0,
            end: row.len(),
            before: Vec::new(),
            past: Vec::new(),
        }];
    }
    let mut out = Vec::new();
    let mut first = 0;
    // the side where the piece begins, and where the last one ends
    let (mut from, finish) = around.map_or((0, n), |(first, last)| (last, first));
    for k in 0..=row.len() {
        let at = row.get(k).and_then(|cut| {
            corners
                .iter()
                .copied()
                .find(|&i| (s.corner(c.sides[i]) - cut.at).len() < SPECK)
        });
        if at.is_none() && k < row.len() {
            continue;
        }
        let to = at.unwrap_or(finish);
        if k > first {
            // the first and the last piece of a ring are two parts of one, and have a corner at one
            // end only
            let half = if c.is_closed && first == 0 {
                0
            } else if c.is_closed && k == row.len() {
                k
            } else {
                first + middle_section(&row[first..k])
            };
            let last = c.beside(to).into;
            out.push(EdgePiece {
                first,
                half,
                end: k,
                before: s.faces_beyond(c.sides[from], c.sides[from]),
                past: s.faces_beyond(s.pair()[last], last),
            });
        }
        first = k + 1;
        from = to;
    }
    out
}

/// The section where half of the way along the edge is behind
fn middle_section(row: &[EdgeCut]) -> usize {
    let mut way = vec![0.0];
    for w in row.windows(2) {
        way.push(way[way.len() - 1] + (w[1].at - w[0].at).len());
    }
    let whole = way[way.len() - 1];
    way.iter().position(|&w| 2.0 * w >= whole).unwrap_or(0)
}

impl Solid {
    /// The faces around the start of `corner` that go off at an angle from the two faces beside an
    /// edge
    fn faces_beyond(&self, corner: Side, edge: Side) -> Vec<FaceNumber> {
        let of = &self.faces().of;
        let own = [edge, self.pair()[edge]];
        let mut out = Vec::new();
        for h in self.fan(corner) {
            let f = of[h.triangle()];
            let is_own = own.iter().any(|&t| {
                of[t.triangle()] == f || self.unit_normal(t).dot(self.unit_normal(h)) >= SAME_FACE
            });
            if !is_own && !out.contains(&f) {
                out.push(f);
            }
        }
        out
    }
}
