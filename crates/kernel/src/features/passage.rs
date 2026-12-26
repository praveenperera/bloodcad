//! Whether a drill or a mill can leave a hole on the other side, or something stands in its way

use std::cell::OnceCell;

use crate::bounds::Bounds;
use crate::facet::part_above;
use crate::gap::triangle_gap2;
use crate::ids::{Id, Triangle};
use crate::plane::Direction;
use crate::solid::{Shells, Solid};
use crate::topology::FaceId;
use crate::tree::BoxTree;
use crate::vector::V3;

use super::{NEAR, Search};

/// How much of the half width of a hole has to be free. Something that only narrows it from the side,
/// such as a key in a hub, stops nothing that goes through the middle
const FREE: f64 = 0.5;

/// What the search for something in a hole needs of the whole solid. Many parts have no hole that
/// goes through
#[derive(Default)]
pub(super) struct Inside(OnceCell<(BoxTree, Shells)>);

impl Inside {
    fn of(&self, s: &Solid) -> &(BoxTree, Shells) {
        self.0.get_or_init(|| (s.tree(0.0), s.shells()))
    }
}

/// A hole, slot or window that is open at both ends
#[derive(Clone, Copy)]
pub(super) struct Passage {
    /// The middle of the mouth
    pub(super) at: V3,
    /// The way that a tool goes
    pub(super) axis: Direction,
    pub(super) depth: f64,
}

/// What of a [`Passage`] a tool has to get through, as seen along it
#[derive(Clone, Copy)]
pub(super) struct Opening<'a> {
    /// Its walls, which also tell the body that it is in
    pub(super) walls: &'a [FaceId],
    /// From the middle to where the round ends of a slot have their axes. Zero for a hole
    pub(super) half: V3,
    /// Half of its width
    pub(super) room: f64,
    /// Whether the walls leave its middle free. No one knows that of an odd outline
    pub(super) is_plain: bool,
}

/// What a tool meets on its way through a [`Passage`]
#[derive(Clone, Copy)]
pub(super) enum Clearance {
    Free,
    /// It gets as far as this. When something fills the mouth, it comes from the other end
    UpTo(Passage),
    /// Something fills both ends, so that no tool gets in
    Shut,
}

impl Search<'_, '_> {
    /// What stands across a passage, if anything does
    ///
    /// Only the own body counts. A pin that turns in a hole is another one
    pub(super) fn way_through(&self, p: Passage, opening: Opening<'_>) -> Clearance {
        let s = self.t().solid();
        let (tree, shells) = self.inside.of(s);
        let far = p.at + p.axis.vector() * p.depth;
        let corners = [p.at, far].into_iter();
        let corners = corners.flat_map(|at| [at - opening.half, at + opening.half]);
        let probe = corners.fold(Bounds::point(p.at), Bounds::with);
        let (mut stack, mut found) = (Vec::new(), Vec::new());
        tree.collect(probe.grown(FREE * opening.room), &mut stack, &mut found);
        let own = shells.of[self.t().faces()[opening.walls[0]].triangles()[0]];
        let found = found.into_iter().map(|t| Triangle::new(t as usize));
        // what only touches an end does not lie in the way
        let inner = [NEAR, p.depth - NEAR];
        let across: Vec<Triangle> = found
            .filter(|&t| shells.of[t] == own)
            .filter(|&t| p.is_crossed_by(s.triangle(t), opening, inner))
            .collect();
        // an odd outline can have a corner in its middle, and then no one knows what is in the way
        let is_wall = |&t: &Triangle| opening.walls.contains(&self.t().face_of()[t]);
        if across.is_empty() || !opening.is_plain && across.iter().any(is_wall) {
            return Clearance::Free;
        }
        let across: Vec<[V3; 3]> = across.into_iter().map(|t| s.triangle(t)).collect();
        // how far a tool gets, half of the rest each time down to where only rounding is left
        let clear = |p: Passage| {
            let (mut clear, mut stopped) = (0.0, p.depth);
            for _ in 0..60 {
                let middle = 0.5 * (clear + stopped);
                let is_in_the_way = |&t| p.is_crossed_by(t, opening, [0.0, middle]);
                if across.iter().any(is_in_the_way) {
                    stopped = middle;
                } else {
                    clear = middle;
                }
            }
            Passage {
                depth: stopped,
                ..p
            }
        };
        let back = Passage {
            at: far,
            axis: p.axis.reversed(),
            ..p
        };
        // nothing crosses the first part of a way either where all of it lies in the material
        let is_free = |way: &Passage| {
            let middle = way.at + way.axis.vector() * (0.5 * way.depth);
            way.depth > NEAR && !s.contains(middle)
        };
        match [p, back].into_iter().map(clear).find(is_free) {
            Some(way) => Clearance::UpTo(way),
            None if opening.is_plain => Clearance::Shut,
            None => Clearance::Free,
        }
    }
}

impl Passage {
    /// Whether a triangle reaches into the middle between two depths
    fn is_crossed_by(self, t: [V3; 3], o: Opening<'_>, [low, high]: [f64; 2]) -> bool {
        let way = self.axis.vector();
        let deep = |p: V3| (p - self.at).dot(way);
        let part = part_above(&t, |p| deep(p) - low);
        let part = part_above(&part, |p| high - deep(p));
        // flat along the passage, so that only the way to the side counts
        let flat: Vec<V3> = part.iter().map(|&p| p - way * deep(p)).collect();
        let middle = [self.at - o.half, self.at + o.half, self.at + o.half];
        let room = FREE * o.room;
        let is_near =
            |i: usize| triangle_gap2(middle, [flat[0], flat[i], flat[i + 1]]) < room * room;
        (1..flat.len().saturating_sub(1)).any(is_near)
    }
}
