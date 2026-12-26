//! The closed rows of pieces that an outline and the borders inside of it fall into

use std::collections::HashSet;

use super::outline::{Piece, Strand};
use crate::budget::{Limit, step};
use crate::order::by_key;
use crate::region::{line_box, passes_right};
use crate::tolerance::{REACH, SPECK};
use crate::tree::BoxTree;
use crate::vector::{V2, v2};

/// Pieces, to look for those that pass to the right of a point
pub(super) struct Passing<'a> {
    pieces: &'a [Piece],
    boxes: BoxTree,
    stack: Vec<u32>,
    near: Vec<u32>,
}

impl<'a> Passing<'a> {
    pub(super) fn new(pieces: &'a [Piece]) -> Self {
        let boxes = pieces
            .iter()
            .map(|p| line_box(p.at, pieces[p.next].at))
            .collect();
        Self {
            pieces,
            boxes: BoxTree::new(boxes),
            stack: Vec::new(),
            near: Vec::new(),
        }
    }

    /// The pieces that pass to the right of `p`, and whether each goes up there
    fn right_of(&mut self, p: V2) -> Result<impl Iterator<Item = (usize, bool)>, Limit> {
        let probe = line_box(p, v2(2.0 * REACH, p.y)).grown(SPECK);
        self.boxes.neighbors(probe, &mut self.stack, &mut self.near);
        step(1 + self.near.len())?;
        let pieces = self.pieces;
        Ok(self.near.iter().filter_map(move |&i| {
            let a = pieces[i as usize];
            let b = pieces[a.next].at;
            passes_right(a.at, b, p).then_some((i as usize, b.y > a.at.y))
        }))
    }

    /// How often all pieces together go around `p`, to the left
    pub(super) fn times_around(&mut self, p: V2) -> Result<i32, Limit> {
        let passing = self.right_of(p)?;
        Ok(passing.map(|(_, is_up)| if is_up { 1 } else { -1 }).sum())
    }
}

/// A closed row of pieces
#[derive(Clone, Copy)]
struct Ring {
    /// Twice the area, negative when it runs clockwise
    area: f64,
    /// A point in the middle of the longest side
    middle: V2,
    /// The piece across the longest side, if it is a border
    opposite: Option<usize>,
    /// Whether it bounds a part that looks up
    ///
    /// A clockwise ring is either a hole in such a part, or the outside of a part that looks down
    is_up: bool,
}

impl Ring {
    /// Whether it is a hole in the part that it bounds
    fn is_hole(&self) -> bool {
        self.is_up != (self.area >= 0.0)
    }
}

/// Pieces that go to the clipper together, in their order
pub(super) struct Part {
    pub(super) is_up: bool,
    pub(super) pieces: Vec<usize>,
}

impl Part {
    /// Whether it is at most this wide on average
    pub(super) fn is_narrow(&self, all: &[Piece], width: f64) -> bool {
        let Some(&first) = self.pieces.first() else {
            return true;
        };
        let from = all[first].at;
        let (mut doubled, mut around) = (0.0, 0.0);
        for &i in &self.pieces {
            let (a, b) = (all[i].at, all[all[i].next].at);
            doubled += (a - from).cross(b - from);
            around += (b - a).len();
        }
        // a strip has twice the area of half its outline times its width
        doubled.abs() <= width * around
    }
}

/// Simple rings of pieces
pub(super) struct Rings<'a> {
    of: Vec<usize>,
    all: Vec<Ring>,
    passing: Passing<'a>,
}

impl<'a> Rings<'a> {
    pub(super) fn new(pieces: &'a [Piece]) -> Result<Self, Limit> {
        let mut of: Vec<Option<usize>> = vec![None; pieces.len()];
        let mut all: Vec<Ring> = Vec::new();
        for i in 0..pieces.len() {
            if of[i].is_some() {
                continue;
            }
            let first = pieces[i].at;
            let mut ring = Ring {
                area: 0.0,
                middle: first,
                opposite: None,
                is_up: true,
            };
            let mut longest = 0.0;
            let mut j = i;
            loop {
                of[j] = Some(all.len());
                let piece = pieces[j];
                let a = piece.at;
                j = piece.next;
                let b = pieces[j].at;
                ring.area += (a - first).cross(b - first);
                let length = (b - a).len();
                if length > longest {
                    longest = length;
                    ring.opposite = match piece.strand {
                        Strand::Border { opposite, .. } => Some(opposite),
                        Strand::Rim => None,
                    };
                    ring.middle = (a + b) * 0.5;
                }
                if j == i {
                    break;
                }
            }
            all.push(ring);
        }
        let mut rings = Self {
            of: of.into_iter().flatten().collect(),
            all,
            passing: Passing::new(pieces),
        };
        for l in 0..rings.all.len() {
            let ring = rings.all[l];
            let depth: i32 = rings
                .around(ring.middle, l)?
                .iter()
                .map(|&k| if rings.all[k].area > 0.0 { 1 } else { -1 })
                .sum();
            rings.all[l].is_up = if ring.area >= 0.0 {
                depth >= 0
            } else {
                depth > 0
            };
        }
        Ok(rings)
    }

    /// The rings around `p` without `own`, which are those with an odd number of sides right of it
    fn around(&mut self, p: V2, own: usize) -> Result<HashSet<usize>, Limit> {
        let mut around = HashSet::new();
        for (i, _) in self.passing.right_of(p)? {
            let k = self.of[i];
            if k != own && !around.insert(k) {
                around.remove(&k);
            }
        }
        Ok(around)
    }

    /// All rings that look up as one part, and all that look down as another
    pub(super) fn by_way(&self) -> Vec<Part> {
        let part_of = self.all.iter().map(|r| usize::from(!r.is_up)).collect();
        self.gathered(part_of, vec![true, false])
    }

    /// Each outline with its holes as a part of its own
    ///
    /// At the middle of a hole's side, only the ring across that border can also touch the
    /// point. Leave it out so even a narrow margin still contains the point
    pub(super) fn by_part(&mut self) -> Result<Vec<Part>, Limit> {
        let mut part_of: Vec<usize> = (0..self.all.len()).collect();
        for l in 0..self.all.len() {
            let hole = self.all[l];
            if hole.area == 0.0 || !hole.is_hole() {
                continue;
            }
            let opposite = hole.opposite.map(|i| self.of[i]);
            let around = self.around(hole.middle, l)?;
            let home = around
                .into_iter()
                .filter(|&k| Some(k) != opposite)
                .filter(|&k| self.all[k].is_up == hole.is_up && !self.all[k].is_hole())
                .min_by(|&j, &k| {
                    let size = |k: usize| (self.all[k].area.abs(), k);
                    by_key(&size(j), &size(k))
                });
            // a sliver that rounding turned around looks like a hole too, and stays alone
            part_of[l] = home.unwrap_or(l);
        }
        Ok(self.gathered(part_of, self.all.iter().map(|r| r.is_up).collect()))
    }

    /// Puts the pieces of each ring into its part
    fn gathered(&self, part_of: Vec<usize>, ways: Vec<bool>) -> Vec<Part> {
        let mut parts: Vec<Part> = ways
            .into_iter()
            .map(|is_up| Part {
                is_up,
                pieces: Vec::new(),
            })
            .collect();
        for (i, &ring) in self.of.iter().enumerate() {
            parts[part_of[ring]].pieces.push(i);
        }
        parts.retain(|p| !p.pieces.is_empty());
        parts
    }
}
