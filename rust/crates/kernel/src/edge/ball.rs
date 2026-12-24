//! A ball that touches both faces beside an edge

use crate::bounds::Bounds;
use crate::edge::cut::{BallSection, EdgeCut, ridge_over, tool_margin};
use crate::edge::pieces::EdgePiece;
use crate::edge::work::EdgeChain;
use crate::faces::FaceNumber;
use crate::gap::point_triangle_gap2;
use crate::ids::{Id, Side, Table, Triangle};
use crate::nearest::closest_on_segment;
use crate::solid::Solid;
use crate::surface::Surface;
use crate::surface::beside::squared;
use crate::tolerance::{SPECK, Tolerance};
use crate::tree::BoxTree;
use crate::vector::V3;

/// What a ball may touch while it rolls along an edge
pub(super) struct BallRoom<'a> {
    pub(super) solid: &'a Solid,
    pub(super) tolerance: Tolerance,
    tree: &'a BoxTree,
    /// The triangles of the faces that go on smoothly from the edge
    walls: Table<Triangle, bool>,
}

/// A room as seen from one section
///
/// A round goes on past a sharp corner of its edge until it crosses the next one. So the faces that
/// are only `beyond` such a corner are none of its walls there
#[derive(Clone, Copy)]
pub(super) struct Ground<'a> {
    room: &'a BallRoom<'a>,
    beyond: &'a [FaceNumber],
}

/// A ball that touches both faces beside an edge
#[derive(Clone, Copy, Debug)]
pub(super) struct RolledBall {
    pub(super) center: V3,
    pub(super) left: V3,
    pub(super) right: V3,
}

impl RolledBall {
    /// The way that the ball rolls, which is square to both of its contacts. 0 where these lie
    /// opposite to each other
    pub(super) fn way(&self) -> V3 {
        (self.left - self.center)
            .cross(self.right - self.center)
            .unit()
    }

    pub(super) fn contacts(&self) -> [V3; 2] {
        [self.left, self.right]
    }

    /// The section of the ball square to `way`. Its outer corner hangs on the edge at `foot`
    pub(super) fn square_to(&self, way: V3, foot: V3, radius: f64) -> EdgeCut {
        let [na, nb] = self
            .contacts()
            .map(|p| squared(p - self.center, way).unit());
        let (left, right) = (na * radius, nb * radius);
        let margin = tool_margin((left - right).len());
        BallSection {
            center: self.center,
            way,
            foot,
            radius,
        }
        .cut(
            [left, right],
            [na * margin, nb * margin],
            ridge_over(na, nb, margin),
        )
    }
}

/// A walk along the way of a ball to the place where a point is beside it
///
/// On the inside of a bend the ball comes to the point sooner than the way straight ahead says,
/// because it turns as well. In a bend less than twice as wide as the ball, such steps would go to
/// and fro and never end. So each step learns from the last one
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct BallWalk {
    last: Option<Stepped>,
}

/// A step, and how far away the point was before it
#[derive(Clone, Copy, Debug)]
struct Stepped {
    step: f64,
    before: f64,
}

impl BallWalk {
    /// The next step, if the point is still `left` ahead
    pub(super) fn step_for(&mut self, left: f64) -> f64 {
        // how much closer each mm of the last step came
        let gain = self.last.map_or(1.0, |Stepped { step, before }| {
            ((before - left) / step).clamp(0.2, 50.0)
        });
        let step = left / gain;
        self.last = Some(Stepped { step, before: left });
        step
    }

    /// Remembers that the last step was another one
    fn took(&mut self, step: f64, before: f64) {
        self.last = Some(Stepped { step, before });
    }
}

impl<'a> BallRoom<'a> {
    /// The room beside a chain. `tree` holds the triangles of the solid
    pub(super) fn beside(
        solid: &'a Solid,
        tolerance: Tolerance,
        tree: &'a BoxTree,
        c: &EdgeChain,
    ) -> Self {
        Self {
            solid,
            tolerance,
            tree,
            walls: walls_of(solid, c),
        }
    }

    /// The room without anything past a corner
    pub(super) fn ground(&'a self) -> Ground<'a> {
        Ground {
            room: self,
            beyond: &[],
        }
    }

    /// The room as seen from the `k`-th section, which belongs to this piece
    pub(super) fn at(&'a self, piece: &'a EdgePiece, k: usize) -> Ground<'a> {
        Ground {
            room: self,
            beyond: if k < piece.half {
                &piece.before
            } else {
                &piece.past
            },
        }
    }
}

/// Marks all triangles that are reached from the sides of a chain without crossing it or another
/// sharp edge
fn walls_of(s: &Solid, c: &EdgeChain) -> Table<Triangle, bool> {
    let mut walls = Table::filled(s.triangle_count(), false);
    let mut own = Table::filled(s.corners().len(), false);
    let mut next = Vec::new();
    for &h in &c.sides {
        for k in [h, s.pair()[h]] {
            own[k] = true;
            next.push(k.triangle());
        }
    }
    while let Some(t) = next.pop() {
        if walls[t] {
            continue;
        }
        walls[t] = true;
        next.extend(
            t.sides()
                .into_iter()
                .filter(|&h| s.is_smooth(h) && !own[h])
                .map(|h| s.pair()[h].triangle()),
        );
    }
    walls
}

/// Where a search for a ball begins
#[derive(Clone, Copy)]
struct BallGuess {
    center: V3,
    /// About where the ball touches the faces
    contacts: [V3; 2],
    radius: f64,
    /// How far off a ball may be that touches a face nowhere
    slack: f64,
}

impl Ground<'_> {
    pub(super) fn solid(&self) -> &Solid {
        self.room.solid
    }

    /// The triangles whose boxes come as close to a point as `reach`
    fn near(&self, p: V3, reach: f64) -> impl Iterator<Item = Triangle> {
        let (mut stack, mut found) = (Vec::new(), Vec::new());
        self.room
            .tree
            .collect(Bounds::point(p).grown(reach), &mut stack, &mut found);
        found.into_iter().map(|t| Triangle::new(t as usize))
    }

    fn is_beyond(&self, t: Triangle) -> bool {
        self.beyond.contains(&self.solid().faces().of[t])
    }

    fn is_wall(&self, t: Triangle) -> bool {
        self.room.walls[t] && !self.is_beyond(t)
    }

    /// The surfaces of the walls that come as near to a point as `reach`
    pub(super) fn surfaces_near(&self, p: V3, reach: f64) -> Vec<Surface> {
        let s = self.solid();
        let mut faces = Vec::new();
        for t in self.near(p, reach) {
            let f = s.faces().of[t];
            if self.is_wall(t)
                && !faces.contains(&f)
                && point_triangle_gap2(p, s.triangle(t)) <= reach * reach
            {
                faces.push(f);
            }
        }
        faces.iter().map(|&f| s.faces().surfaces[f]).collect()
    }

    /// Whether a ball reaches into a face that lies past the corner
    pub(super) fn reaches_beyond(&self, center: V3, r: f64) -> bool {
        let least = (r - SPECK) * (r - SPECK);
        !self.beyond.is_empty()
            && self.near(center, r).any(|t| {
                self.is_beyond(t) && point_triangle_gap2(center, self.solid().triangle(t)) < least
            })
    }

    /// The ball beside a section, moved until it touches both faces, up to `slack`. A flat has none
    ///
    /// A section shows the ball in one plane only, so its center is a little off where the faces
    /// bend
    pub(super) fn ball_of(&self, cut: &EdgeCut, slack: f64) -> Option<RolledBall> {
        if cut.radius > 0.0 {
            self.ball_near(cut.middle(), cut.contacts(), cut.radius, slack)
        } else {
            None
        }
    }

    /// The center of the ball that touches both faces beside a section, or else the one of the
    /// section
    pub(super) fn center_beside(&self, cut: &EdgeCut) -> V3 {
        self.ball_of(cut, 0.0)
            .map_or_else(|| cut.middle(), |ball| ball.center)
    }

    /// The ball that touches both faces close to `center`, given about where it touches them
    ///
    /// Where the ball is as round as a face made of facets, none touches it everywhere. One that
    /// touches up to `slack` will do
    pub(super) fn ball_near(
        &self,
        center: V3,
        contacts: [V3; 2],
        radius: f64,
        slack: f64,
    ) -> Option<RolledBall> {
        let guess = BallGuess {
            center,
            contacts,
            radius,
            slack,
        };
        // most searches begin close to the ball, and then few facets are near enough to matter
        [0.02 * radius, 0.5 * radius]
            .into_iter()
            .find_map(|reach| self.ball_within(guess, reach))
    }

    /// The ball after a small step, once it touches both faces again
    fn ball_after(&self, b: &RolledBall, step: V3, radius: f64, slack: f64) -> Option<RolledBall> {
        self.ball_near(
            b.center + step,
            b.contacts().map(|p| p + step),
            radius,
            slack,
        )
    }

    /// The ball that `ball_near` looks for, if its center is no farther than `reach` from the start
    fn ball_within(&self, guess: BallGuess, reach: f64) -> Option<RolledBall> {
        let s = self.solid();
        let (start, r) = (guess.center, guess.radius);
        let [to_left, to_right] = guess.contacts.map(|p| (p - start).unit());
        // each face with the contact that it lies closer to, as seen from the ball
        let (mut own, mut other) = (Vec::new(), Vec::new());
        let most = (r + reach) * (r + reach);
        for t in self.near(start, r + reach) {
            if !self.is_wall(t) || point_triangle_gap2(start, s.triangle(t)) > most {
                continue;
            }
            // the next wall past a corner faces neither of them
            let n = s.normal(t).unit();
            if n.dot(to_left).abs().max(n.dot(to_right).abs()) < 0.3 {
                continue;
            }
            let way = (s.nearest_of(&[t], start).0 - start).unit();
            if way.dot(to_left) > way.dot(to_right) {
                own.push(t);
            } else {
                other.push(t);
            }
        }
        if own.is_empty() || other.is_empty() {
            return None;
        }
        let touch = |c: V3| {
            [
                s.touch_of(&own, c, to_left),
                s.touch_of(&other, c, to_right),
            ]
        };
        let mut c = start;
        let mut best = c;
        let mut least = f64::INFINITY;
        for _ in 0..8 {
            let [a, b] = touch(c).map(|p| c - p);
            let (short, far) = (r - a.len(), r - b.len());
            let gap = short.abs().max(far.abs());
            if gap < least {
                least = gap;
                best = c;
            }
            if gap < SPECK {
                break;
            }
            // the least step that brings both distances to the radius
            let (x, y) = (a.unit(), b.unit());
            let along = x.dot(y);
            let square = 1.0 - along * along;
            if square < 1e-6 {
                break;
            }
            c = c + x * ((short - along * far) / square) + y * ((far - along * short) / square);
            if (c - start).len() > reach {
                break;
            }
        }
        (least <= guess.slack.max(SPECK)).then(|| {
            let [left, right] = touch(best);
            RolledBall {
                center: best,
                left,
                right,
            }
        })
    }

    /// Whether some ball comes as close to a point as `slack`. The search begins at the ball `from`
    ///
    /// The ball that comes closest has the point beside it, square to its way
    pub(super) fn has_ball_at(&self, from: &RolledBall, radius: f64, p: V3, slack: f64) -> bool {
        let mut ball = *from;
        // where the way bends a lot, only a short step leads to the next ball
        let mut longest = f64::INFINITY;
        let mut walk = BallWalk::default();
        for _ in 0..24 {
            if (p - ball.center).len() <= radius + slack {
                return true;
            }
            let way = ball.way();
            let far = (p - ball.center).dot(way);
            if far.abs() < SPECK {
                return false;
            }
            let step = walk.step_for(far).clamp(-longest, longest);
            if let Some(next) = self.ball_after(&ball, way * step, radius, slack) {
                ball = next;
                walk.took(step, far);
            } else {
                longest = 0.5 * step.abs();
                walk = BallWalk::default();
            }
            // so near to a place without a ball no other one is found
            if longest < SPECK {
                return false;
            }
        }
        false
    }
}

impl Solid {
    /// Where a ball around `center` touches some triangles, or would touch them if it were as large
    /// as that
    ///
    /// In a corner it touches a third face as well, and the contact is the one that lies farthest
    /// in the direction `like`. A face counts as going on past a sharp edge, as the ball of the
    /// last section may stand half beside the end of it
    fn touch_of(&self, triangles: &[Triangle], center: V3, like: V3) -> V3 {
        let gaps: Vec<f64> = triangles
            .iter()
            .map(|&t| point_triangle_gap2(center, self.triangle(t)))
            .collect();
        let least = gaps.iter().copied().fold(f64::INFINITY, f64::min);
        let reach = least.sqrt() + 2.0 * SPECK;
        let mut best: Option<V3> = None;
        for (&t, &gap) in triangles.iter().zip(&gaps) {
            if gap > reach * reach {
                continue;
            }
            let mut p = self.nearest_of(&[t], center).0;
            let n = self.normal(t).unit();
            let foot = center - n * (center - self.corner(t.side(0))).dot(n);
            let is_at_edge = |h: Side| {
                !self.is_smooth(h)
                    && (closest_on_segment(p, self.corner(h), self.corner(h.after())) - p).len()
                        < SPECK
            };
            if (foot - p).len() > SPECK && t.sides().into_iter().any(is_at_edge) {
                p = foot;
            }
            if best.is_none_or(|q| (p - q).dot(like) > SPECK) {
                best = Some(p);
            }
        }
        best.unwrap_or(center)
    }
}
