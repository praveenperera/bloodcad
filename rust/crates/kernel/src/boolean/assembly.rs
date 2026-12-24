//! Puts new triangles and copies of old ones together

use super::cutout::{Cutout, NearTriangle};
use super::seams::{Rim, Source, Sources};
use super::which::{Both, Which};
use crate::clip::{Seam, Weave, settle_joins};
use crate::faces::FaceNumber;
use crate::ids::{Id, PointId, Side, Table, Triangle};
use crate::solid::{Draft, Solid, Weaving};
use crate::vector::V3;

/// What a Boolean puts together, before it is cleaned
pub(super) struct Raw {
    pub(super) draft: Draft,
    /// The triangles that the inputs did not have, or that nobody has cleaned so far
    pub(super) fresh: Table<Triangle, bool>,
}

/// The new place of a copied triangle
#[derive(Clone, Copy, Debug)]
struct Copied {
    to: Triangle,
    /// The turn that brings its leading side to the place where the clipper would put it
    turn: Turn,
}

/// By how many places the sides of a triangle move on
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Turn {
    None,
    One,
    Two,
}

impl Copied {
    /// The new number of a side of the triangle
    fn side(self, h: Side) -> Side {
        let h = self.to.side(h.place());
        match self.turn {
            Turn::None => h,
            Turn::One => h.after(),
            Turn::Two => h.before(),
        }
    }
}

/// The new surface as it grows: new triangles in the places of those that they come from, and
/// copies of all others between them. So the result is the same as if every triangle had gone
/// through the clipper
pub(super) struct Assembly {
    points: Table<PointId, V3>,
    corners: Table<Side, PointId>,
    of: Table<Triangle, FaceNumber>,
    fresh: Table<Triangle, bool>,
    /// The place in the result of each triangle from the clipper
    placed: Table<Triangle, Triangle>,
    /// Where the triangles of the two solids went that are copies of the old ones
    copies: Both<Table<Triangle, Option<Copied>>>,
    /// The triangles that are no copies
    new: Table<Triangle, bool>,
}

/// What is left of one solid
pub(super) struct Remains<'a> {
    pub(super) which: Which,
    pub(super) whole: &'a Solid,
    pub(super) near: &'a Cutout,
    /// Whether triangles that the other solid does not surround stay
    pub(super) keeps: bool,
    /// The triangles of the cutout that come out as they went in
    pub(super) old: Table<NearTriangle, bool>,
    /// How many faces come before those of this solid
    pub(super) names: usize,
}

/// The triangles from the clipper, and what each of them comes from, in order
pub(super) struct Woven {
    pub(super) weave: Weave,
    pub(super) from: Vec<Source>,
}

impl Solid {
    /// The side that stands for the edge at side `h`
    #[inline]
    fn leader(&self, h: Side) -> Side {
        if self.leads(h) { h } else { self.pair()[h] }
    }

    /// The turn that brings the leading side of a copied triangle to its second place, where the
    /// clipper would put it
    ///
    /// The clipper starts with the side whose edge came first, unless the triangle is a line
    fn turn_of_copy(&self, t: Triangle) -> Turn {
        let [a, b, c] = t.sides().map(|h| self.leader(h));
        if a < b {
            if a < c { Turn::One } else { Turn::Two }
        } else if b < c {
            Turn::None
        } else {
            Turn::Two
        }
    }
}

impl Assembly {
    pub(super) fn new(points: Table<PointId, V3>) -> Self {
        Self {
            new: Table::new(),
            points,
            corners: Table::new(),
            of: Table::new(),
            fresh: Table::new(),
            placed: Table::new(),
            copies: Both::from(|_| Table::new()),
        }
    }

    /// Adds what is left of one solid, the first one first
    pub(super) fn add(&mut self, one: Remains<'_>, woven: &Woven, sources: Sources) {
        let Remains {
            which, whole, near, ..
        } = one;
        let count = whole.triangle_count();
        let is_known = whole.is_at_rest();
        let has_copies = one.keeps && near.triangles.len() < count;
        let first_point = self.points.len();
        if has_copies {
            self.points.extend(whole.points().iter().copied());
            self.corners.reserve(3 * count);
            self.of.reserve(count);
            self.fresh.reserve(count);
            self.new.reserve(count);
        }
        let mut near_ones = near.triangles.numbered().peekable();
        let mut copies = Table::with_capacity(count);
        for t in whole.triangles() {
            let name = whole.face_numbers()[t].later(one.names);
            if let Some((near, _)) = near_ones.next_if(|&(_, &there)| there == t) {
                copies.push(None);
                let source = sources.of(which, near);
                let next = self.placed.len();
                for (corners, _) in woven.weave.corners[next..]
                    .iter()
                    .zip(&woven.from[next..])
                    .take_while(|&(_, &from)| from == source)
                {
                    self.corners.extend(*corners);
                    self.placed.push(self.of.push(name));
                    self.fresh.push(!is_known || !one.old[near]);
                    self.new.push(true);
                }
                continue;
            }
            if !has_copies {
                copies.push(None);
                continue;
            }
            let turn = whole.turn_of_copy(t);
            let [a, b, c] = t
                .sides()
                .map(|h| PointId::new(first_point + whole.corners()[h].row()));
            self.corners.extend(match turn {
                Turn::None => [a, b, c],
                Turn::One => [c, a, b],
                Turn::Two => [b, c, a],
            });
            self.fresh.push(!is_known);
            self.new.push(false);
            let to = self.of.push(name);
            copies.push(Some(Copied { to, turn }));
        }
        self.copies[which] = copies;
    }

    /// Resolves which sides lie opposite each other, or gives nothing back when nothing is left.
    /// `turns` tells that the faces of the second solid look the other way now
    pub(super) fn finish(
        self,
        whole: Both<&Solid>,
        woven: &Woven,
        rims: &[Rim],
        turns: bool,
    ) -> Option<Raw> {
        if self.corners.is_empty() {
            return None;
        }
        let mut pair: Table<Side, Side> = Table::filled(self.corners.len(), Side::new(0));
        for which in Which::BOTH {
            self.link_copies(which, whole[which], &mut pair);
        }
        let placed = |s: Seam| match s {
            Seam::Side(h) => Seam::Side(self.placed[h.triangle()].side(h.place())),
            Seam::Edge(_) => s,
        };
        let new = woven
            .weave
            .joins
            .iter()
            .map(|&(a, b)| (placed(a), placed(b)));
        let rims = rims.iter().map(|r| {
            let copy = self.copies[r.of][r.side.triangle()].expect("a rim runs along a copy");
            (Seam::Side(copy.side(r.side)), Seam::Edge(r.edge.across()))
        });
        let joins: Vec<_> = new.chain(rims).collect();
        for (one, other) in settle_joins(&joins) {
            pair[one] = other;
            pair[other] = one;
        }
        let (first, second) = (whole.first.faces(), whole.second.faces());
        let mut faces = first.followed_by(second, self.of);
        if turns {
            for surface in faces.surfaces.iter_mut().skip(first.surfaces.len()) {
                *surface = surface.flipped();
            }
        }
        let weaving = Weaving {
            corners: self.corners,
            pair,
        };
        let mut draft = Draft {
            points: self.points,
            weaving,
            faces,
        };
        draft.part_fans(&self.new);
        Some(Raw {
            draft,
            fresh: self.fresh,
        })
    }

    /// Pairs the sides between copies of one solid
    fn link_copies(&self, which: Which, whole: &Solid, pair: &mut Table<Side, Side>) {
        let copies = &self.copies[which];
        for (t, one) in copies.numbered() {
            let Some(one) = one else { continue };
            for h in t.sides() {
                let other = whole.pair()[h];
                if let Some(beyond) = copies[other.triangle()] {
                    pair[one.side(h)] = beyond.side(other);
                }
            }
        }
    }
}
