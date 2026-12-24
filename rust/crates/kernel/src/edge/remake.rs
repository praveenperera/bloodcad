//! Sections made from the balls that touch both faces beside them

use crate::edge::ball::{BallRoom, Ground, RolledBall};
use crate::edge::cut::{BallSection, EdgeCut, with_ridges_in_order};
use crate::edge::pieces::{EdgePiece, pieces};
use crate::edge::walk::midway;
use crate::edge::work::{EdgeChain, weld};
use crate::nearest::closest_on_segment;
use crate::solid::Solid;
use crate::vector::V3;

/// How sections are remade from true balls
#[derive(Clone, Copy, Debug)]
pub(super) struct Remake {
    pub(super) hung: Hung,
    /// Whether those that are right already stay as they are
    pub(super) keeps: bool,
    /// For [`EdgeCut::rolls_before`]
    pub(super) swings: bool,
}

/// Where the outer corner of the tool hangs on the edge
///
/// The tool goes from the contacts of a ball to the edge in the plane of the ball, or it would cut a
/// corner. In a narrow crotch these planes cross each other before they come to the edge, and there
/// the tool keeps to its old places
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hung {
    Square,
    Kept,
}

/// Two sections get no more than 2^6 - 1 others between them
const MOST_HALVINGS: usize = 6;

/// Sections one after the other, to which more are added
struct Remade<'a> {
    room: &'a BallRoom<'a>,
    chain: &'a EdgeChain,
    how: Remake,
    out: Vec<EdgeCut>,
}

impl BallRoom<'_> {
    /// The same sections, each made from the ball that touches both faces there
    ///
    /// A ball leaves the round where it is square to its way, and that is the plane through its
    /// center and both contacts. So such a section is right wherever it lies, while one from the
    /// direction of the edge or of a path is only as right as that direction. More of them go in
    /// until the round between two of them stays within the tolerance
    pub(super) fn on_true_balls(
        &self,
        c: &EdgeChain,
        row: &[EdgeCut],
        how: Remake,
    ) -> Vec<EdgeCut> {
        let n = row.len();
        let pieces = pieces(self.solid, c, row);
        let mut piece_of: Vec<Option<&EdgePiece>> = vec![None; n];
        for piece in &pieces {
            piece_of[piece.sections()].fill(Some(piece));
        }
        let is_end = |k: usize| !c.is_closed && (k == 0 || k + 1 == n);
        // the sections at corners stay, and so do those at the ends of a chain
        let cuts: Vec<EdgeCut> = (0..n)
            .map(|k| {
                let cut = row[k];
                let Some(piece) = piece_of[k].filter(|_| !is_end(k)) else {
                    return cut;
                };
                let ground = self.at(piece, k);
                // around a corner as tight as the ball, contacts jump from facet to facet, and a
                // good section shows better ones
                if how.keeps && self.is_on_ball(ground, &cut) {
                    cut
                } else {
                    ground.on_true_ball(c, &cut, how.hung).unwrap_or(cut)
                }
            })
            .collect();
        let mut made = Remade {
            room: self,
            chain: c,
            how,
            out: vec![cuts[0]],
        };
        for k in 1..(if c.is_closed { n + 1 } else { n }) {
            let i = k % n;
            let next = &cuts[i];
            let stays = k < n && (piece_of[k].is_none() || is_end(k));
            if stays {
                while made.out.len() > 1 && !made.is_before(made.last(), next) {
                    made.out.pop();
                }
            } else if made.is_doubled(next)
                || !made.is_before(made.last(), next)
                || c.is_closed && k + 1 == n && !made.is_before(next, &cuts[0])
                || c.is_closed && k + 1 == n && next.is_at(&cuts[0], weld(self.tolerance))
            {
                continue;
            }
            // between two corners without a section between them the edge is straight
            let beside = piece_of[i].map(|piece| (piece, i));
            if let Some((piece, at)) = beside.or_else(|| piece_of[k - 1].map(|p| (p, k - 1))) {
                made.fill(self.at(piece, at), next, 0);
            }
            if k < n {
                made.out.push(*next);
            }
        }
        with_ridges_in_order(made.out, c.is_closed)
    }

    /// Whether a section lies within half of the tolerance of the balls beside it, at five places
    fn is_on_ball(&self, ground: Ground<'_>, cut: &EdgeCut) -> bool {
        let slack = 0.5 * self.tolerance.chord;
        ground.ball_of(cut, slack).is_some_and(|ball| {
            (0..=4).all(|i| ground.has_ball_at(&ball, cut.radius, cut.on_round(i, 4), slack))
        })
    }
}

impl Remade<'_> {
    fn last(&self) -> &EdgeCut {
        &self.out[self.out.len() - 1]
    }

    fn is_before(&self, a: &EdgeCut, b: &EdgeCut) -> bool {
        a.rolls_before(b, weld(self.room.tolerance), self.how.swings)
    }

    /// Whether a section lies where the last one is. One is enough, and with both of them the outer
    /// corner has no direction to run in
    fn is_doubled(&self, next: &EdgeCut) -> bool {
        self.last().is_at(next, weld(self.room.tolerance))
    }

    /// Adds sections between the last one and `next` until the round between them is as close to
    /// the balls as it has to be
    fn fill(&mut self, ground: Ground<'_>, next: &EdgeCut, depth: usize) {
        if depth >= MOST_HALVINGS {
            return;
        }
        let a = *self.last();
        let r = next.radius;
        let ([al, ar], [bl, br]) = (a.contacts(), next.contacts());
        let (left, right) = (midway(al, bl), midway(ar, br));
        let center = midway(a.middle(), next.middle());
        let Some(ball) = ground.ball_near(center, [left, right], r, 0.0) else {
            return;
        };
        let arc = |cut: &EdgeCut| {
            let half = EdgeCut { radius: r, ..*cut };
            half.on_round(1, 2)
        };
        let off = [left, right, midway(arc(&a), arc(next))]
            .iter()
            .map(|&p| ((p - ball.center).len() - r).abs())
            .fold(0.0, f64::max);
        if off <= 0.5 * self.room.tolerance.chord {
            return;
        }
        let near = midway(a.at + a.beside, next.at + next.beside);
        let foot = ground
            .solid()
            .foot_of(self.chain, &ball, self.how.hung, near);
        let cut = ball.section(LikeSection {
            way: a.plane + next.plane,
            foot,
            ridge: midway(a.ridge, next.ridge),
            margin: a.margin().max(next.margin()),
            radius: r,
        });
        if !self.is_before(&a, &cut) || !self.is_before(&cut, next) {
            return;
        }
        self.fill(ground, &cut, depth + 1);
        self.out.push(cut);
        self.fill(ground, next, depth + 1);
    }
}

impl Ground<'_> {
    /// The section made from the ball beside it, if there is one
    fn on_true_ball(&self, c: &EdgeChain, cut: &EdgeCut, hung: Hung) -> Option<EdgeCut> {
        let ball = self.ball_of(cut, 0.0)?;
        let foot = self.solid().foot_of(c, &ball, hung, cut.at + cut.beside);
        Some(ball.section(LikeSection {
            way: cut.plane,
            foot,
            ridge: cut.ridge,
            margin: cut.margin(),
            radius: cut.radius,
        }))
    }
}

impl Solid {
    /// Where the plane through a ball and its contacts crosses the edge, as close to `near` as it
    /// does
    ///
    /// The tool goes from the contacts to the edge in this plane, and to another place of the edge
    /// it would cut a corner
    fn foot_of(&self, c: &EdgeChain, b: &RolledBall, hung: Hung, near: V3) -> V3 {
        if hung == Hung::Kept {
            return self.nearest_on_chain(c, near);
        }
        let way = b.way();
        let mut best: Option<V3> = None;
        for &h in &c.sides {
            let (p, q) = (self.corner(h), self.corner(h.after()));
            let (from, to) = ((p - b.center).dot(way), (q - b.center).dot(way));
            if from * to > 0.0 || from == to {
                continue;
            }
            let own = p + (q - p) * (from / (from - to));
            if best.is_none_or(|x| (own - near).len() < (x - near).len()) {
                best = Some(own);
            }
        }
        best.unwrap_or_else(|| self.nearest_on_chain(c, near))
    }

    /// The point of a chain that is closest to another point
    fn nearest_on_chain(&self, c: &EdgeChain, p: V3) -> V3 {
        c.sides
            .iter()
            .map(|&h| closest_on_segment(p, self.corner(h), self.corner(h.after())))
            .fold(self.corner(c.first()), |best, own| {
                if (own - p).len() < (best - p).len() {
                    own
                } else {
                    best
                }
            })
    }
}

/// What a section through a ball takes from the sections beside it
struct LikeSection {
    /// About which way the ball rolls
    way: V3,
    /// Where the outer corner hangs on the edge
    foot: V3,
    /// How far behind the edge that lies
    ridge: V3,
    margin: f64,
    radius: f64,
}

impl RolledBall {
    /// The section through the ball and both of its contacts
    fn section(&self, like: LikeSection) -> EdgeCut {
        let way = self.way();
        let way = if way.dot(like.way) < 0.0 {
            way * -1.0
        } else {
            way
        };
        let ends = self.contacts().map(|p| p - self.center);
        BallSection {
            center: self.center,
            way,
            foot: like.foot,
            radius: like.radius,
        }
        .cut(ends, ends.map(|v| v.unit() * like.margin), like.ridge)
    }
}
