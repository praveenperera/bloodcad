//! The borders between the faces of a flat patch, drawn into the outline that is filled again

use std::collections::{BTreeMap, HashMap, HashSet};

use super::Workshop;
use super::flatten::Patch;
use super::outline::{Corner, Outline, Piece, Spot, Strand};
use super::rings::{Part, Passing};
use crate::budget::{Limit, step};
use crate::clip::Seam;
use crate::faces::FaceNumber;
use crate::ids::{PointId, Side, Table};
use crate::region::{passes_right, segment_gap, segments_meet};
use crate::tolerance::JOIN;

/// A straight piece of a border
struct Span {
    ends: [Corner; 2],
    /// Whether the part around it looks up
    is_up: bool,
    /// Whether one of its ends went to the other end of a short side
    has_moved: bool,
}

impl Span {
    fn len(&self) -> f64 {
        (self.ends[1].at - self.ends[0].at).len()
    }

    /// A short side can lead to a notch that went away with another border. The new end must
    /// still be on the rim, and the rim must still go around the span once in the same direction
    fn fits_rim(&self, [to, far]: [Corner; 2], pieces: &[Piece]) -> bool {
        let middle = (to.at + far.at) * 0.5;
        let mut on_rim = false;
        let mut winding = 0;
        for p in pieces.iter().take_while(|p| p.strand == Strand::Rim) {
            let next = pieces[p.next];
            if conflicts([to, far], [p.corner(), next.corner()]) {
                return false;
            }
            on_rim |= p.spot == to.spot;
            if passes_right(p.at, next.at, middle) {
                winding += if next.at.y > p.at.y { 1 } else { -1 };
            }
        }
        on_rim && winding == if self.is_up { 1 } else { -1 }
    }
}

/// Only a common endpoint is allowed. At that point the two edges may continue in opposite
/// directions, but cannot run back over each other
fn conflicts([a, b]: [Corner; 2], [c, d]: [Corner; 2]) -> bool {
    for (end, far) in [(a, b), (b, a)] {
        let other = if end.spot == c.spot {
            d
        } else if end.spot == d.spot {
            c
        } else {
            continue;
        };
        if far.spot == other.spot {
            return true;
        }
        let (u, v) = (far.at - end.at, other.at - end.at);
        return u.dot(v) > 0.0
            && (segment_gap(far.at, end.at, other.at) <= JOIN
                || segment_gap(other.at, end.at, far.at) <= JOIN);
    }
    segments_meet(a.at, b.at, c.at, d.at)
}

/// The mean width in specks up to which a part has no face of its own, as a wall that thin is gone
const NARROW: f64 = 1.0;

/// Two places in the same order from either end
fn either_way(a: Spot, b: Spot) -> [Spot; 2] {
    if a < b { [a, b] } else { [b, a] }
}

impl Workshop<'_> {
    /// One side of each edge inside of a patch that parts two faces
    pub(super) fn borders_in(&self, patch: &Patch<'_>) -> Vec<Side> {
        let mut borders: Vec<Side> = patch
            .members
            .iter()
            .flat_map(|t| t.sides())
            .filter(|&h| {
                let g = self.pair[h];
                h < g
                    && patch.holds(g.triangle())
                    && self.face[h.triangle()] != self.face[g.triangle()]
            })
            .collect();
        borders.sort_unstable();
        borders
    }
}

/// The borders to draw into an outline
pub(super) struct Borders {
    spans: Vec<Span>,
    /// Which places are on the outline
    is_on_rim: Table<Spot, bool>,
    /// Which places the outline has also without any borders
    is_own: Table<Spot, bool>,
    /// The other end of each side of the outline that is shorter than a speck
    beside: HashMap<Spot, Corner>,
}

impl Borders {
    /// What lies inside of an outline of `pieces`. `lines` holds the corners along each border
    ///
    /// Faces can lie on each other where they are filled again, and cross. So only what lies in a
    /// part that the outline goes around once can part two faces, and only if it leads on at both ends
    pub(super) fn inside(
        pieces: &[Piece],
        lines: &[Vec<Corner>],
        outline: &Outline,
        speck: f64,
    ) -> Result<Self, Limit> {
        let mut is_on_rim: Table<Spot, bool> = Table::filled(outline.spots, false);
        let mut seen: HashSet<[Spot; 2]> = HashSet::new();
        let mut beside: HashMap<Spot, Corner> = HashMap::new();
        for p in pieces {
            let next = pieces[p.next];
            is_on_rim[p.spot] = true;
            seen.insert(either_way(p.spot, next.spot));
            if (next.at - p.at).len() <= speck {
                beside.entry(p.spot).or_insert(next.corner());
                beside.entry(next.spot).or_insert(p.corner());
            }
        }
        let mut spans: Vec<Span> = Vec::new();
        let mut rim = Passing::new(pieces);
        for ends in lines.iter().flat_map(|line| line.windows(2)) {
            let [a, b] = [ends[0], ends[1]];
            // the two borders of a wall that is gone lie on each other
            if a.spot == b.spot || !seen.insert(either_way(a.spot, b.spot)) {
                continue;
            }
            let is_up = match rim.times_around((a.at + b.at) * 0.5)? {
                1 => true,
                -1 => false,
                _ => continue,
            };
            spans.push(Span {
                ends: [a, b],
                is_up,
                has_moved: false,
            });
        }
        let mut borders = Self {
            spans,
            is_on_rim,
            is_own: outline.spots_of_rim(),
            beside,
        };
        borders.drop_loose();
        Ok(borders)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.spans.is_empty()
    }

    /// The corners along the sides of an outline without those that are only there for borders which
    /// are not drawn. A side runs straight past those
    pub(super) fn without_loose_ends(&self, sides: &[Vec<Corner>]) -> Vec<Vec<Corner>> {
        let mut is_kept = self.is_own.clone();
        for c in self.spans.iter().flat_map(|s| s.ends) {
            is_kept[c.spot] = true;
        }
        let kept = |line: &Vec<Corner>| line.iter().copied().filter(|c| is_kept[c.spot]).collect();
        sides.iter().map(kept).collect()
    }

    /// Adds both sides of each border behind the pieces of the outline
    pub(super) fn add_to(&self, pieces: &mut Vec<Piece>) {
        for span in &self.spans {
            let [front, back] = [pieces.len(), pieces.len() + 1];
            for (c, next, is_back) in [(span.ends[0], back, false), (span.ends[1], front, true)] {
                pieces.push(Piece {
                    at: c.at,
                    vertex: c.vertex,
                    spot: c.spot,
                    next,
                    across: Seam::edge(front, is_back),
                    strand: Strand::Border {
                        is_up: span.is_up,
                        opposite: next,
                    },
                });
            }
        }
    }

    /// Drops the borders with the same face on both sides, and one side of each part that is too
    /// narrow for a face of its own. Returns whether there was any
    ///
    /// `pieces` are those of the outline and of these borders, connected to `parts` with these
    /// `faces`. A narrow part is what is left of a wall between two faces. It goes to a neighbor with
    /// the same face, or else to the one with the longest border. Without its borders to both, nothing
    /// would part these two
    pub(super) fn drop_needless(
        &mut self,
        pieces: &[Piece],
        parts: &[Part],
        faces: &[Option<FaceNumber>],
        speck: f64,
    ) -> bool {
        let sides = self.parts_beside(pieces, parts);
        let mut stays: Vec<bool> = (sides.iter())
            .map(|&[one, other]| one != other && faces[one] != faces[other])
            .collect();
        // how much border each part has with each neighbor
        let mut shared: Vec<BTreeMap<usize, f64>> = vec![BTreeMap::new(); parts.len()];
        for (span, &[one, other]) in self.spans.iter().zip(&sides) {
            if one == other {
                continue;
            }
            for (part, neighbor) in [(one, other), (other, one)] {
                *shared[part].entry(neighbor).or_default() += span.len();
            }
        }
        for (i, part) in parts.iter().enumerate() {
            let has_twin = shared[i].keys().any(|&k| faces[k] == faces[i]);
            if has_twin || !part.is_narrow(pieces, NARROW * speck) {
                continue;
            }
            let most = shared[i]
                .iter()
                .reduce(|a, b| if b.1 > a.1 { b } else { a });
            if let Some((&neighbor, _)) = most {
                for (stays, &[one, other]) in stays.iter_mut().zip(&sides) {
                    *stays &= [one, other] != [i, neighbor] && [other, one] != [i, neighbor];
                }
            }
        }
        let count = self.spans.len();
        self.keep(stays);
        self.drop_loose();
        self.spans.len() < count
    }

    /// The parts on both sides of each border. `pieces` are those of the outline and of the borders
    fn parts_beside(&self, pieces: &[Piece], parts: &[Part]) -> Vec<[usize; 2]> {
        let mut part_of = vec![0; pieces.len()];
        for (i, part) in parts.iter().enumerate() {
            for &piece in &part.pieces {
                part_of[piece] = i;
            }
        }
        let borders = &part_of[pieces.len() - 2 * self.spans.len()..];
        borders.as_chunks::<2>().0.to_vec()
    }

    /// Lets a border that ends at one of these points end beside it. Returns whether there was any
    pub(super) fn move_from(
        &mut self,
        points: &HashSet<PointId>,
        pieces: &[Piece],
    ) -> Result<bool, Limit> {
        self.move_end(pieces, |_, c| points.contains(&c.vertex))
    }

    /// Lets a border with the same part on both sides end beside its end, as another border can go on
    /// from there. Returns whether there was any
    pub(super) fn move_open(&mut self, pieces: &[Piece], parts: &[Part]) -> Result<bool, Limit> {
        let sides = self.parts_beside(pieces, parts);
        self.move_end(pieces, |i, _| sides[i][0] == sides[i][1])
    }

    /// Moves one end of a border along a short side of the outline, once. Reconnection can
    /// only join pieces at known corners, so the new span must have no other meetings
    fn move_end(
        &mut self,
        pieces: &[Piece],
        wants: impl Fn(usize, Corner) -> bool,
    ) -> Result<bool, Limit> {
        for (i, span) in self.spans.iter().enumerate() {
            if span.has_moved {
                continue;
            }
            for end in 0..2 {
                let from = span.ends[end];
                if !wants(i, from) {
                    continue;
                }
                let Some(&to) = self.beside.get(&from.spot) else {
                    continue;
                };
                let far = span.ends[1 - end];
                if far.spot == to.spot || to.spot == from.spot {
                    continue;
                }
                step(pieces.len())?;
                let mut others = self
                    .spans
                    .iter()
                    .enumerate()
                    .filter(|&(j, _)| j != i)
                    .map(|(_, s)| s.ends);
                if others.any(|edge| conflicts([to, far], edge))
                    || !span.fits_rim([to, far], pieces)
                {
                    continue;
                }
                self.spans[i].ends[end] = to;
                self.spans[i].has_moved = true;
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Drops the borders that end at one of these points. Returns whether there was any
    pub(super) fn drop_at(&mut self, points: &HashSet<PointId>) -> bool {
        let count = self.spans.len();
        self.spans
            .retain(|s| !s.ends.iter().any(|c| points.contains(&c.vertex)));
        self.drop_loose();
        self.spans.len() < count
    }

    fn keep(&mut self, stays: Vec<bool>) {
        let mut stays = stays.into_iter();
        self.spans.retain(|_| stays.next() == Some(true));
    }

    /// Drops borders with a loose end inside, one after the other
    fn drop_loose(&mut self) {
        let mut at: Table<Spot, Vec<usize>> = Table::filled(self.is_on_rim.len(), Vec::new());
        for (i, span) in self.spans.iter().enumerate() {
            for c in span.ends {
                at[c.spot].push(i);
            }
        }
        let mut stays = vec![true; self.spans.len()];
        let mut work: Vec<Spot> = (self.spans.iter())
            .flat_map(|s| s.ends.map(|c| c.spot))
            .collect();
        while let Some(spot) = work.pop() {
            let mut here = at[spot].iter().copied().filter(|&i| stays[i]);
            if let (Some(i), None) = (here.next(), here.next())
                && !self.is_on_rim[spot]
            {
                stays[i] = false;
                work.extend(self.spans[i].ends.map(|c| c.spot));
            }
        }
        self.keep(stays);
    }
}

#[cfg(test)]
mod tests {
    use super::{Corner, PointId, Spot, conflicts};
    use crate::ids::Id;
    use crate::vector::v2;

    #[test]
    fn a_border_cannot_duplicate_a_rim_edge_of_zero_length() {
        let [a, b] = [0, 1].map(|i| Corner {
            at: v2(1.0, 2.0),
            vertex: PointId::new(i),
            spot: Spot::new(i),
        });
        assert!(conflicts([a, b], [b, a]));
    }
}
