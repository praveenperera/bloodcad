//! Whether a round is what a ball leaves that rolls along its edge

use crate::bounds::Bounds;
pub(super) use crate::edge::ball::BallRoom;
use crate::edge::ball::{BallWalk, RolledBall};
use crate::edge::cut::EdgeCut;
use crate::edge::pieces::{EdgePiece, pieces};
use crate::edge::walk::midway;
use crate::edge::work::{EdgeChain, Turn};
use crate::ids::Triangle;
use crate::solid::Solid;
use crate::surface::Surface;
use crate::surface::beside::squared;
use crate::tolerance::{SPECK, Tolerance};
use crate::topology::angle_between;
use crate::tree::BoxTree;
use crate::trig::{cos, tan};
use crate::vector::V3;

/// How far a round may be off the balls that leave it
#[derive(Clone, Copy, Debug)]
pub(super) enum BallSlack {
    /// Half of the tolerance, and as much again between two sections
    Tight,
    /// As far as facets move a ball, and by this share of its radius
    Facets(f64),
}

/// The most that a facet on each side of a chain stands off its curve
#[derive(Clone, Copy, Debug)]
pub(super) struct Sags {
    left: f64,
    right: f64,
}

impl Sags {
    /// Taken from the width of each facet and the turn to the next one
    pub(super) fn beside(s: &Solid, c: &EdgeChain) -> Self {
        let most = |sides: &mut dyn Iterator<Item = Triangle>| {
            sides.map(|t| s.facet_sag(t)).fold(0.0, f64::max)
        };
        Self {
            left: most(&mut c.sides.iter().map(|h| h.triangle())),
            right: most(&mut c.sides.iter().map(|&h| s.pair()[h].triangle())),
        }
    }

    /// The larger of both
    pub(super) fn most(self) -> f64 {
        self.left.max(self.right)
    }

    fn sum(self) -> f64 {
        self.left + self.right
    }
}

impl Solid {
    /// How far a triangle and those next to it on the same face stand off their curve
    fn facet_sag(&self, t: Triangle) -> f64 {
        let of = &self.faces().of;
        let mut most: f64 = 0.0;
        for h in t.sides() {
            let other = self.pair()[h];
            // the edge itself may be almost flat in places, and is no side of a facet there
            if !self.is_smooth(h) || of[t] != of[other.triangle()] {
                continue;
            }
            let turn = angle_between(self.unit_normal(h), self.unit_normal(other));
            let across = self.corner(h.before()) - self.corner(h);
            let width = squared(across, self.along(h)).len();
            most = most.max(width / 2.0 * tan(turn / 4.0));
        }
        most
    }
}

/// How far a ball may reach into a round at each of its sections, or lie off it
#[derive(Clone, Copy, Debug)]
struct Slack {
    chord: f64,
    /// How far facets stand off their curve
    sag: f64,
    /// The most that facets count for
    most: f64,
    more: f64,
}

impl Slack {
    fn even(by: f64) -> Self {
        Self {
            chord: by,
            sag: 0.0,
            most: 0.0,
            more: 0.0,
        }
    }

    /// As far as facets move a ball that rolls over them
    ///
    /// That is as much as they sag, but a shallow crease between wide faces is not a facet. Finer
    /// facets on the round itself change nothing
    fn on_facets(tolerance: Tolerance, row: &[EdgeCut], sag: f64) -> Self {
        Self {
            chord: tolerance.chord,
            sag,
            most: 0.05 * widest_of(row),
            more: 0.0,
        }
    }

    fn and(self, more: f64) -> Self {
        Self { more, ..self }
    }

    /// The slack at a section
    ///
    /// Out of a narrow crotch, facets push a ball by more than they are off themselves. Where they
    /// are finer than the tolerance, there is room for that already
    fn at(self, cut: &EdgeCut) -> f64 {
        let moved = if self.sag > self.chord {
            self.sag / cos(cut.angle() / 2.0)
        } else {
            self.sag
        };
        self.chord.max(moved.min(self.most)) + self.more
    }
}

fn widest_of(row: &[EdgeCut]) -> f64 {
    row.iter().map(|cut| cut.radius).fold(0.0, f64::max)
}

/// So many facets show how a round lies between its contacts
const FEW: usize = 4;

/// A part of a round between two corners of its edge, to compare it with balls
struct Rolled<'a> {
    room: &'a BallRoom<'a>,
    piece: &'a EdgePiece,
    row: &'a [EdgeCut],
}

impl BallRoom<'_> {
    /// Whether the round along the chain is what a ball leaves that rolls along it
    ///
    /// In a sharp crotch the way of the ball turns tighter than the ball itself. It then comes back
    /// into the round that it left before, while sections one after the other show nothing wrong. A
    /// corner without a patch divides the edge, as the rounds on both sides of it go on until they
    /// cross
    pub(super) fn rolls_along(&self, c: &EdgeChain, row: &[EdgeCut], within: BallSlack) -> bool {
        let sags = Sags::beside(self.solid, c);
        let is_outside = Turn::of(self.solid.edge_bulge(c.first())) == Turn::Inner;
        // a ring with one corner or more begins somewhere between two, and to look at its first and
        // last piece apart misses only what comes back over its start
        pieces(self.solid, c, row).iter().all(|piece| {
            Rolled {
                room: self,
                piece,
                row,
            }
            .is_left_by_a_ball(is_outside, sags, within)
        })
    }
}

impl Rolled<'_> {
    fn part(&self) -> &[EdgeCut] {
        &self.row[self.piece.sections()]
    }

    /// Whether no ball reaches into the round that these sections make
    fn is_left_by_a_ball(&self, is_outside: bool, sags: Sags, within: BallSlack) -> bool {
        let tolerance = self.room.tolerance;
        let part = self.part();
        let on_facets = Slack::on_facets(tolerance, part, sags.most());
        let is_even = part.iter().all(|x| x.radius == part[0].radius);
        // a ball on facets lies as far off the round as they stand off their curves, and says
        // nothing against one that is exact
        if is_even && self.is_exact(is_outside, sags.most()) {
            return !self.is_cut_into(on_facets.and(sags.sum()));
        }
        let half = 0.5 * tolerance.chord;
        let (slack, more) = match within {
            // where the facets of both sides together stand off their curves by more than the
            // tolerance, a ball on them tells no more about the round
            BallSlack::Tight if sags.sum() > tolerance.chord => (on_facets, half),
            BallSlack::Tight => (Slack::even(half), half),
            BallSlack::Facets(share) => (on_facets.and(share * widest_of(part)), tolerance.chord),
        };
        // a ball that grows on its way leaves another shape, for which only the first of the two is
        // known
        !self.is_cut_into(slack) && (!is_even || self.stays_on_balls(slack, more))
    }

    /// Whether a ball that touches both faces reaches deeper than `slack` into the round
    fn is_cut_into(&self, slack: Slack) -> bool {
        let mut balls: Vec<(V3, f64)> = Vec::new();
        for k in self.piece.sections() {
            let ground = self.room.at(self.piece, k);
            let cut = &self.row[k];
            let Some(ball) = ground.ball_near(cut.middle(), cut.contacts(), cut.radius, 0.0) else {
                continue;
            };
            // a ball that reaches through the wall past a corner belongs to the part of the round
            // that is cut off there
            if !ground.reaches_beyond(ball.center, cut.radius) {
                balls.push((ball.center, cut.radius));
            }
        }
        let boxes = balls.iter().map(|&(c, r)| Bounds::point(c).grown(r));
        let around = BoxTree::new(boxes.collect());
        let (mut stack, mut found) = (Vec::new(), Vec::new());
        for cut in self.row {
            let (facets, slack) = (cut.facets(self.room.tolerance), slack.at(cut));
            // how far the center moves off the edge for each mm of radius
            let steep = if cut.radius > 0.0 {
                cut.center.len() / cut.radius
            } else {
                1.0
            };
            for i in 0..=facets {
                let p = cut.on_round(i, facets);
                found.clear();
                around.collect(Bounds::point(p), &mut stack, &mut found);
                let is_inside = found.iter().any(|&k| {
                    let (center, radius) = balls[k as usize];
                    // where the radius changes, a smaller ball closer to the edge belongs in front
                    // of a wider round
                    let nearer = (cut.radius - radius).max(0.0) * (steep - 1.0);
                    radius - (center - p).len() - nearer > slack
                });
                if is_inside {
                    return true;
                }
            }
        }
        false
    }

    /// Whether the round is the one of a ball between the known surfaces of both sides
    ///
    /// At the sections and halfway between two of them it has to be as close as facets are
    fn is_exact(&self, is_outside: bool, sag: f64) -> bool {
        let tolerance = self.room.tolerance;
        let slack = Slack::on_facets(tolerance, self.part(), sag);
        let reach = 2.0 * (tolerance.chord + sag);
        let mut last: Option<(Vec<V3>, Vec<RollingBall>)> = None;
        for k in self.piece.sections() {
            let ground = self.room.at(self.piece, k);
            let (cut, r) = (&self.row[k], self.row[k].radius);
            let slack = slack.at(cut);
            let [ones, twos] = cut.contacts().map(|p| ground.surfaces_near(p, reach));
            // where one surface goes on smoothly into the next, the ball may touch either
            let balls: Vec<RollingBall> = ones
                .iter()
                .flat_map(|&one| {
                    twos.iter().map(move |&two| RollingBall {
                        one,
                        two,
                        is_outside,
                    })
                })
                .collect();
            let center = cut.middle();
            let ring: Vec<V3> = (0..=FEW).map(|i| cut.on_round(i, FEW)).collect();
            if !ring.iter().all(|&p| gap_to(&balls, center, p, r) <= slack) {
                return false;
            }
            if let Some((points, before)) = &last {
                let is_off = points.iter().zip(&ring).any(|(&a, &b)| {
                    let p = midway(a, b);
                    gap_to(&balls, center, p, r).min(gap_to(before, center, p, r)) > slack
                });
                if is_off {
                    return false;
                }
            }
            last = Some((ring, balls));
        }
        true
    }

    /// Whether every place of the round has a ball that leaves it, up to `slack`
    ///
    /// `is_cut_into` finds what lies inside of a ball. This finds what no ball comes to, at the
    /// sections and halfway between two of them, where facets may lie off by `more`
    fn stays_on_balls(&self, slack: Slack, more: f64) -> bool {
        let row = self.row;
        let mut balls: Vec<Option<RolledBall>> = vec![None; row.len()];
        let mut facets = FEW;
        for k in self.piece.sections() {
            balls[k] = self
                .room
                .at(self.piece, k)
                .ball_of(&row[k], slack.at(&row[k]));
            facets = facets.max(row[k].facets(self.room.tolerance));
        }
        let mut last: Option<(Vec<V3>, RolledBall)> = None;
        for k in self.piece.sections() {
            let (r, slack) = (row[k].radius, slack.at(&row[k]));
            // a section without a ball of its own is measured from the one before it, or behind it
            let beside = [k, k.saturating_sub(1), k + 1];
            let Some(ball) = beside.iter().find_map(|&j| balls.get(j).copied().flatten()) else {
                return false;
            };
            let ground = self.room.at(self.piece, k);
            let ring: Vec<V3> = (0..=facets).map(|i| row[k].on_round(i, facets)).collect();
            if !ring.iter().all(|&p| ground.has_ball_at(&ball, r, p, slack)) {
                return false;
            }
            if let Some((points, before)) = &last {
                // on a long straight way a walk from one end would miss a small ball
                let contacts = [
                    midway(before.left, ball.left),
                    midway(before.right, ball.right),
                ];
                let from = ground
                    .ball_near(midway(before.center, ball.center), contacts, r, slack)
                    .unwrap_or(*before);
                let is_off = points.iter().zip(&ring).any(|(&a, &b)| {
                    let p = midway(a, b);
                    // a wide step leaves a flat that cuts into the balls on both sides of it
                    let near = (p - before.center).len().min((p - ball.center).len());
                    near < r - slack - more || !ground.has_ball_at(&from, r, p, slack + more)
                });
                if is_off {
                    return false;
                }
            }
            last = Some((ring, ball));
        }
        true
    }
}

/// A ball between two surfaces that rolls along both, and so makes a round between them
#[derive(Clone, Copy, Debug)]
pub(crate) struct RollingBall {
    pub(crate) one: Surface,
    pub(crate) two: Surface,
    /// Whether it rolls on the outside of the material, as for the round in a corner. That of an
    /// outer edge rolls inside
    pub(crate) is_outside: bool,
}

/// Where a ball lies between two surfaces, and the ways to its contacts
#[derive(Clone, Copy, Debug)]
struct BallAt {
    center: V3,
    one: V3,
    two: V3,
}

/// How far a point of a round lies from the nearest of these balls, or from the wall beside one.
/// The search begins at a center near by
///
/// A facet leans a little against its curve, so the contact on it may lie past the one on the
/// curve. The wall is the surface there
fn gap_to(balls: &[RollingBall], center: V3, p: V3, r: f64) -> f64 {
    let mut least = f64::INFINITY;
    for b in balls {
        let Some(at) = b.beside(center, p, r) else {
            continue;
        };
        let way = p - at.center;
        let width = angle_between(at.one, at.two);
        let is_between = angle_between(way, at.one).max(angle_between(way, at.two)) <= width;
        let over = if is_between {
            way.len() - r
        } else {
            let off = |s: Surface| s.height_over(p).unwrap_or(f64::INFINITY).abs();
            off(b.one).min(off(b.two))
        };
        least = least.min(over.abs());
    }
    least
}

impl RollingBall {
    /// 1 for a ball outside of the material and -1 for one inside
    pub(crate) fn sign(self) -> f64 {
        if self.is_outside { 1.0 } else { -1.0 }
    }

    /// The ball that has a point beside it, square to its way. The search begins at a center near by
    fn beside(self, start: V3, p: V3, r: f64) -> Option<BallAt> {
        let side = self.sign();
        let mut c = start;
        let mut walk = BallWalk::default();
        for _ in 0..60 {
            let (high, far) = (self.one.height_over(c)?, self.two.height_over(c)?);
            let up = self.one.outward_beside(c)?.vector().unit();
            let out = self.two.outward_beside(c)?.vector().unit();
            let along = up.cross(out);
            let square = along.dot(along);
            if square < 1e-6 {
                return None;
            }
            // onto both surfaces first
            let step = out.cross(along) * ((side * r - high) / square)
                + along.cross(up) * ((side * r - far) / square);
            if step.len() > SPECK {
                c = c + step;
                continue;
            }
            let left = (p - c).dot(along.unit());
            if left.abs() < SPECK {
                return Some(BallAt {
                    center: c,
                    one: up * -side,
                    two: out * -side,
                });
            }
            c = c + along.unit() * walk.step_for(left);
        }
        None
    }
}
