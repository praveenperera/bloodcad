//! A cross-section of the tool that takes an edge away or fills it

use crate::edge::walk::midway;
use crate::tolerance::Tolerance;
use crate::topology::angle_between;
use crate::trig::sin;
use crate::vector::{ORIGIN, V3};

/// Where a section lies and which way it faces
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Lean {
    /// Its offsets are slid along the edge into its plane, as at a miter
    Slid,
    /// Its offsets count as they are
    Loose,
}

/// A cross-section of the tool that takes an edge away or fills it
///
/// All vectors are offsets from `at`, a point of the edge
#[derive(Clone, Copy, Debug)]
pub(super) struct EdgeCut {
    pub(super) at: V3,
    pub(super) along: V3,
    pub(super) plane: V3,
    /// Where the tool touches the face to the left of the edge
    pub(super) left: V3,
    /// Where it touches the face to the right
    pub(super) right: V3,
    /// The middle of the ball
    pub(super) center: V3,
    /// The radius of the ball, or 0 for a flat
    pub(super) radius: f64,
    /// The corner of the tool over the left contact, outside of the solid
    pub(super) left_out: V3,
    /// The one over the right contact
    pub(super) right_out: V3,
    /// The outer corner of the tool, behind the edge
    pub(super) ridge: V3,
    pub(super) lean: Lean,
    /// Where the outer corner hangs on the edge, seen from `at`. Not 0 where the sections swing
    /// faster than the edge
    pub(super) beside: V3,
}

/// The points of a ring besides those of the round: the corners of the tool over the right contact,
/// behind the edge, and over the left contact
pub(super) const AROUND: usize = 3;

impl EdgeCut {
    /// The same section at another place of its straight edge, square to it
    pub(super) fn square_at(&self, at: V3) -> Self {
        let square = |v: V3| v - self.along * v.dot(self.along);
        Self {
            at,
            left: square(self.left),
            right: square(self.right),
            center: square(self.center),
            left_out: square(self.left_out),
            right_out: square(self.right_out),
            ridge: square(self.ridge),
            ..*self
        }
    }

    /// Whether the section belongs to a corner patch or a ball, and is not slid into its plane
    pub(super) fn is_loose(&self) -> bool {
        self.lean == Lean::Loose
    }

    /// Whether the section is square to its own direction, and not slid into a miter
    pub(super) fn is_square(&self) -> bool {
        self.along.dot(self.plane) > 1.0 - 1e-12
    }

    /// The place of an offset in space
    pub(super) fn place(&self, offset: V3) -> V3 {
        match self.lean {
            Lean::Loose => self.at + offset,
            Lean::Slid => {
                self.at + offset
                    - self.along * (offset.dot(self.plane) / self.along.dot(self.plane))
            }
        }
    }

    pub(super) fn middle(&self) -> V3 {
        self.place(self.center)
    }

    /// Both contacts in space
    pub(super) fn contacts(&self) -> [V3; 2] {
        [self.place(self.left), self.place(self.right)]
    }

    pub(super) fn outer_corner(&self) -> V3 {
        self.place(self.ridge) + self.beside
    }

    /// The point of the round or flat after `i` of `facets` steps from the left contact
    pub(super) fn on_round(&self, i: usize, facets: usize) -> V3 {
        let (from, to) = (self.left - self.center, self.right - self.center);
        self.place(self.center + swing(from, to, i, facets, self.radius))
    }

    /// The points from the left contact over the round or flat to the right one, and back around the
    /// edge
    pub(super) fn ring(&self, facets: usize) -> Vec<V3> {
        (0..=facets)
            .map(|i| self.on_round(i, facets))
            .chain([
                self.place(self.right_out),
                self.outer_corner(),
                self.place(self.left_out),
            ])
            .collect()
    }

    /// Whether all of this section lies before all of the next one, apart from points closer than
    /// `weld` that become one
    pub(super) fn is_before(&self, next: &Self, weld: f64) -> bool {
        self.is_before_but(next, weld, weld)
    }

    /// The same with points outside of the solid that may be `wide` apart
    fn is_before_but(&self, next: &Self, weld: f64, wide: f64) -> bool {
        // an outer corner that hangs on the edge follows the edge
        let hangs = self.beside.len() > 0.0 || next.beside.len() > 0.0;
        [
            (self.left, next.left, weld),
            (self.right, next.right, weld),
            (self.left_out, next.left_out, wide),
            (self.right_out, next.right_out, wide),
            (self.ridge, next.ridge, weld),
        ]
        .into_iter()
        .take(if hangs { 4 } else { 5 })
        .all(|(p, q, weld)| {
            let (from, to) = (self.place(p), next.place(q));
            (from - to).len() < weld
                || (to - self.at).dot(self.plane) > 0.0 && (from - next.at).dot(next.plane) < 0.0
        })
    }

    /// Whether another section is at the same place, up to `weld`
    pub(super) fn is_at(&self, other: &Self, weld: f64) -> bool {
        [
            (self.left, other.left),
            (self.right, other.right),
            (self.beside, other.beside),
        ]
        .iter()
        .all(|&(p, q)| (self.place(p) - other.place(q)).len() < weld)
    }

    /// Whether this section of a true ball lies before the next one
    ///
    /// Around the ridge of a facet the contact stands still, and with `swings` the points outside of
    /// the solid may go back a little
    pub(super) fn rolls_before(&self, next: &Self, weld: f64, swings: bool) -> bool {
        let wide = if swings {
            out_weld(weld, self.margin())
        } else {
            weld
        };
        self.is_before_but(next, weld, wide)
    }

    /// How far the tool reaches past the surface at the left contact
    pub(super) fn margin(&self) -> f64 {
        (self.left_out - self.left).len()
    }

    /// The directions from both contacts out over their faces
    pub(super) fn outs(&self) -> [V3; 2] {
        [
            (self.left_out - self.left).unit(),
            (self.right_out - self.right).unit(),
        ]
    }

    /// The section with its outside moved out by some distance
    pub(super) fn raised(&self, by: f64) -> Self {
        let (a, b) = (self.left_out - self.left, self.right_out - self.right);
        let part = by / a.len();
        Self {
            left_out: self.left_out + a * part,
            right_out: self.right_out + b * part,
            ridge: self.ridge * (1.0 + part),
            ..*self
        }
    }

    /// The section with the outer corner of the tool closer to the edge
    pub(super) fn slimmed(&self, share: f64) -> Self {
        Self {
            ridge: self.ridge * share,
            ..*self
        }
    }

    /// The section moved farther out over the face on one side, along the other face
    pub(super) fn widened(&self, is_left: bool, by: f64) -> Self {
        let [a, b] = self.outs();
        let (own, other) = if is_left { (a, b) } else { (b, a) };
        let slant = own.dot(other);
        let way = (own - other * slant) * (by / (1.0 - slant * slant).max(0.05));
        let ridge = self.ridge + way;
        if is_left {
            Self {
                left_out: self.left_out + way,
                ridge,
                ..*self
            }
        } else {
            Self {
                right_out: self.right_out + way,
                ridge,
                ..*self
            }
        }
    }

    /// How far the faces at this section stand out over straight lines from the section before to
    /// the one after
    pub(super) fn rise_over(&self, from: &Self, to: &Self) -> f64 {
        let edge = midway(from.at, to.at);
        let left = midway(from.place(from.left), to.place(to.left)) - edge;
        let right = midway(from.place(from.right), to.place(to.right)) - edge;
        let [up, over] = self.outs();
        // the round is not wide or narrow in the middle, so compare the height only
        let a = (self.at + self.left - (edge + left)).dot(up);
        let b = (self.at + self.right - (edge + right)).dot(over);
        a.max(b).max(0.0)
    }

    /// The angle that the round covers, in radians
    pub(super) fn angle(&self) -> f64 {
        if self.radius == 0.0 {
            0.0
        } else {
            angle_between(self.left - self.center, self.right - self.center)
        }
    }

    /// How wide the section is, on the wider of its two faces
    pub(super) fn width(&self) -> f64 {
        self.left.len().max(self.right.len())
    }

    /// The same section seen against its direction
    pub(super) fn reversed(&self) -> Self {
        Self {
            along: self.along * -1.0,
            plane: self.plane * -1.0,
            left: self.right,
            right: self.left,
            left_out: self.right_out,
            right_out: self.left_out,
            ..*self
        }
    }

    /// The facets that the round of this section needs
    pub(super) fn facets(&self, tolerance: Tolerance) -> usize {
        tolerance.facets(self.radius, self.angle())
    }
}

/// The outer corner of a tool that lies `margin` off both faces, given the ways out of them
pub(super) fn ridge_over(na: V3, nb: V3, margin: f64) -> V3 {
    (na + nb) * (margin / (1.0 + na.dot(nb)).max(0.05))
}

/// How close two points of the tool outside of the solid may be to become one, if they are `margin`
/// off the surface
pub(super) fn out_weld(weld: f64, margin: f64) -> f64 {
    weld.max(0.1 * margin)
}

/// How far the tool goes on past the surface
pub(super) fn tool_margin(size: f64) -> f64 {
    (0.02 * size + 1e-3).min(0.1)
}

/// The `i`-th of `n` even steps from one vector to another: around a circle, or straight for radius
/// 0
pub(crate) fn swing(from: V3, to: V3, i: usize, n: usize, radius: f64) -> V3 {
    if i == 0 {
        from
    } else if i == n {
        to
    } else {
        arc_share(from, to, i as f64 / n as f64, radius)
    }
}

/// The vector at a share of the way from one to another: around a circle, or straight for radius 0
pub(super) fn arc_share(from: V3, to: V3, t: f64, radius: f64) -> V3 {
    let angle = angle_between(from, to);
    if radius == 0.0 || angle < 1e-9 {
        return from + (to - from) * t;
    }
    let s = sin(angle);
    from * (sin((1.0 - t) * angle) / s) + to * (sin(t * angle) / s)
}

/// The same sections, with the outer corner of the tool closer to the edge where it would run
/// backward
///
/// In a narrow crotch the ball is far ahead of the edge, so the sections swing fast. Their outer
/// corners lie on the other side of the edge and swing the other way
pub(super) fn with_ridges_in_order(mut cuts: Vec<EdgeCut>, is_closed: bool) -> Vec<EdgeCut> {
    let n = cuts.len();
    for _ in 0..8 {
        let mut back = vec![false; n];
        for k in 0..(if is_closed { n } else { n - 1 }) {
            let next = (k + 1) % n;
            let (a, b) = (&cuts[k], &cuts[next]);
            let step = b.outer_corner() - a.outer_corner();
            let along = b.at + b.beside - (a.at + a.beside);
            let hangs = a.beside.len() > 0.0 || b.beside.len() > 0.0;
            let is_ahead = step.dot(along) >= 0.0
                && (hangs || step.dot(a.plane).min(step.dot(b.plane)) >= 0.0);
            if !is_ahead {
                back[k] = true;
                back[next] = true;
            }
        }
        if !back.contains(&true) {
            break;
        }
        for (cut, _) in cuts.iter_mut().zip(back).filter(|(_, back)| *back) {
            *cut = cut.slimmed(0.6);
        }
    }
    cuts
}

/// The section of a ball that touches both faces, on its way in the direction `way`. The outer
/// corner of the tool hangs on the edge at `foot`
pub(super) struct BallSection {
    pub(super) center: V3,
    pub(super) way: V3,
    pub(super) foot: V3,
    pub(super) radius: f64,
}

impl BallSection {
    /// The section with these contacts, seen from the center, and points of the tool outside of the
    /// solid
    pub(super) fn cut(self, [left, right]: [V3; 2], [a, b]: [V3; 2], ridge: V3) -> EdgeCut {
        EdgeCut {
            at: self.center,
            along: self.way,
            plane: self.way,
            left,
            right,
            center: ORIGIN,
            radius: self.radius,
            left_out: left + a,
            right_out: right + b,
            ridge,
            lean: Lean::Loose,
            beside: self.foot - self.center,
        }
    }
}
