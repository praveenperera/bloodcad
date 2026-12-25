//! The place where edges have the least room for a round or chamfer, seen on the faces beside them

use crate::bounds::Bounds;
use crate::edge::error::{EdgeTrouble, Flaw};
use crate::edge::order::both_sides;
use crate::edge::walk::{CutPlane, SAME_FACE};
use crate::edge::wish::{EdgeWish, thousandths};
use crate::edge::work::{EdgeForm, EdgeShape, EdgeWork, FilletStop, radius_at};
use crate::gap::segment_gap2;
use crate::ids::{Side, Table, id};
use crate::solid::Solid;
use crate::tolerance::{SPECK, Tolerance};
use crate::tree::BoxTree;
use crate::trig::{asin, sin};
use crate::vector::V3;

id! {
    /// One of the groups of sides that go on without a corner
    GroupId
}

/// Why edges have no room, at a place on one of them
#[derive(Clone, Copy, Debug)]
pub(super) struct TightSpot {
    pub(super) at: V3,
    pub(super) why: EdgeTrouble,
    /// The part of the size that would fit there
    pub(super) share: f64,
    pub(super) group: GroupId,
}

impl EdgeTrouble {
    /// Puts a bend before a width that is as tight. A round rim is twice as wide as its bend, and
    /// the bend says more
    fn weight(self) -> f64 {
        if matches!(self, Self::Bend(_)) {
            0.99
        } else {
            1.0
        }
    }
}

/// The shares of an edge at the start and the end of a side
#[derive(Clone, Copy)]
struct Span {
    from: f64,
    to: f64,
}

/// A radius that changes along each edge
struct Changing<'a> {
    stops: &'a [FilletStop],
    spans: Table<Side, Span>,
}

/// How far a size goes from each chosen side, on the face to its left
struct EdgeReach<'a> {
    solid: &'a Solid,
    /// For stops the reach of a radius of 1 mm
    of: Table<Side, f64>,
    /// Both sides of every edge
    edges: Table<Side, bool>,
    /// One side of each edge, and a tree with the box of each
    sides: Vec<Side>,
    tree: BoxTree,
    stops: Option<Changing<'a>>,
}

/// The least part of a size that fits somewhere, with the place and what ends it
struct Room {
    share: f64,
    at: V3,
    why: EdgeTrouble,
}

/// A trail shorter than this, in mm, only crosses a corner of the face
const SHORTEST_WIDTH: f64 = 0.001;

impl<'a> EdgeReach<'a> {
    fn of(
        solid: &'a Solid,
        groups: &Table<GroupId, Vec<Side>>,
        wish: &'a EdgeWish,
    ) -> Result<Self, Flaw> {
        let sides: Vec<Side> = groups.iter().flatten().copied().collect();
        let stops = match wish {
            EdgeWish::Stops(stops) => Some(Changing {
                stops,
                spans: solid.shares_along(&sides)?,
            }),
            _ => None,
        };
        let mut of = Table::filled(solid.corners().len(), 0.0);
        for group in groups {
            for &h in group {
                let back = solid.pair()[h];
                of[h] = wish.reach(solid, h, group, true);
                of[back] = wish.reach(solid, back, group, false);
            }
        }
        let box_of = |&h: &Side| Bounds::of(&solid.ends_of(h)).grown(SPECK);
        Ok(Self {
            solid,
            of,
            edges: both_sides(solid, &sides),
            tree: BoxTree::new(sides.iter().map(box_of).collect()),
            sides,
            stops,
        })
    }

    /// The reach at a place on side `h`
    fn at(&self, h: Side, p: V3) -> f64 {
        let Some(Changing { stops, spans }) = &self.stops else {
            return self.of[h];
        };
        let Span { from, to } = spans[h];
        let part = (p - self.solid.corner(h)).len() / self.solid.side_length(h);
        self.of[h] * radius_at(stops, from + (to - from) * part)
    }

    /// The parts of side `h` at which to look at the faces, the middle first
    fn places(&self, h: Side) -> Vec<f64> {
        let mut out = vec![0.5, 0.25, 0.75, 0.02, 0.98];
        if let Some(Changing { stops, spans }) = &self.stops {
            out.extend((1..16).map(|i| f64::from(i) / 16.0));
            // it is largest at an end, or at a stop
            out.extend([0.002, 0.998]);
            let Span { from, to } = spans[h];
            let part_of = |x: &FilletStop| (x.share - from) / (to - from);
            out.extend(stops.iter().map(part_of).filter(|&p| p > 0.02 && p < 0.98));
        }
        out
    }

    /// The least part of the size that fits on the face to the left of side `h`
    ///
    /// Places where the face ends at one of the `ends` do not count
    fn room_beside(&self, h: Side, ends: &[Side]) -> Room {
        let s = self.solid;
        let mut least = Room {
            share: 1.0,
            at: s.corner(h),
            why: EdgeTrouble::NotSeen,
        };
        if self.of[h] <= 0.0 {
            return least;
        }
        let bend = self.at(h, s.corner(h.after()));
        let back = s.pair()[h];
        for next in s.fan(back).skip(1) {
            if !self.edges[next] || s.along(next).dot(s.along(h)) < SAME_FACE {
                continue;
            }
            if let Some(radius) = s.bend_towards(h, next)
                && radius < bend * least.share
            {
                least = Room {
                    share: radius / bend,
                    at: s.corner(next),
                    why: EdgeTrouble::Bend(thousandths(radius)),
                };
            }
        }
        let [from, to] = s.ends_of(h);
        let (mut stack, mut near) = (Vec::new(), Vec::new());
        for part in self.places(h) {
            let at = from + (to - from) * part;
            let need = self.at(h, at);
            let plane = CutPlane::new(at, s.along(h));
            let trail = s.trail(Some(s.leave_side(h, plane)), plane, 2.0 * need, &self.edges);
            let wide = trail
                .windows(2)
                .fold(0.0, |sum, w| sum + (w[1] - w[0]).len());
            if wide >= 2.0 * need || wide < SHORTEST_WIDTH {
                continue;
            }
            let last = trail[trail.len() - 1];
            if ends.iter().any(|&k| s.is_on_side(last, k)) {
                continue;
            }
            self.tree
                .neighbors(Bounds::point(last), &mut stack, &mut near);
            // how far the work on another edge comes from the other side
            let other = near
                .iter()
                .map(|&i| self.sides[i as usize])
                .filter(|&k| k != h && k != back && s.is_on_side(last, k))
                .flat_map(|k| [self.at(k, last), self.at(s.pair()[k], last)])
                .fold(0.0, f64::max);
            let share = wide / (need + other);
            if share < least.share * least.why.weight() - SPECK {
                least = Room {
                    share,
                    // a place at the very end would not pick this edge
                    at: from + (to - from) * part.clamp(0.02, 0.98),
                    why: if other > 0.0 {
                        EdgeTrouble::Together
                    } else {
                        EdgeTrouble::Narrow(thousandths(wide))
                    },
                };
            }
        }
        least
    }
}

/// The place where the edges have the least room for a size, or `None` if it fits everywhere
///
/// Looks along both faces of each edge: where the edge bends so tightly towards a face that the line
/// of contact on it would vanish, and where the face ends, or another round or chamfer on it begins,
/// too early. Leaves out the groups in `skipped`
pub(super) fn narrowest(
    s: &Solid,
    groups: &Table<GroupId, Vec<Side>>,
    wish: &EdgeWish,
    skipped: &[GroupId],
) -> Option<TightSpot> {
    // nothing is known about the radius along edges that the work itself refuses
    let reach = EdgeReach::of(s, groups, wish).ok()?;
    let mut best = None;
    let mut least = 1.0 - 1e-9;
    for (group, chain) in groups.numbered() {
        if skipped.contains(&group) {
            continue;
        }
        let ends = s.chain_ends(chain);
        for h in chain.iter().flat_map(|&h| [h, s.pair()[h]]) {
            let Room { share, at, why } = reach.room_beside(h, &ends);
            if share < 1.0 && share * why.weight() < least {
                least = share * why.weight();
                best = Some(TightSpot {
                    at,
                    why,
                    share,
                    group,
                });
            }
        }
    }
    best
}

impl Solid {
    fn ends_of(&self, h: Side) -> [V3; 2] {
        [self.corner(h), self.corner(h.after())]
    }

    pub(crate) fn side_length(&self, h: Side) -> f64 {
        (self.corner(h.after()) - self.corner(h)).len()
    }

    fn is_on_side(&self, p: V3, h: Side) -> bool {
        segment_gap2([p, p], self.ends_of(h)) < SPECK * SPECK
    }

    /// The shares of each edge at the start and the end of its sides, the way that stops count them
    fn shares_along(&self, sides: &[Side]) -> Result<Table<Side, Span>, Flaw> {
        let chosen = both_sides(self, sides);
        let mut out = Table::filled(self.corners().len(), Span { from: 0.0, to: 1.0 });
        let work = EdgeWork {
            solid: self,
            chosen: &chosen,
            leads: &chosen,
            // the radius does not matter for the chains
            form: &EdgeForm::All(EdgeShape::even(1.0)),
            tolerance: Tolerance::default(),
            mixed: &Table::default(),
            least: 1,
        };
        for c in work.chains()? {
            for (w, &h) in c.share.windows(2).zip(&c.sides) {
                let (from, to) = (w[0], w[1]);
                out[h] = Span { from, to };
                out[self.pair()[h]] = Span { from: to, to: from };
            }
        }
        Ok(out)
    }

    /// The sides that leave the corners where a chain ends
    ///
    /// Square to an edge, a face that ends at a slant is narrow there, but the work goes on beyond
    /// it. So that is no lack of room
    fn chain_ends(&self, chain: &[Side]) -> Vec<Side> {
        let own = both_sides(self, chain);
        let around: Vec<Side> = chain
            .iter()
            .flat_map(|&h| [h, self.pair()[h]])
            .filter(|&h| !self.fan(h).skip(1).any(|k| own[k]))
            .flat_map(|h| self.fan(h).skip(1).filter(|&k| !self.runs_on(k)))
            .collect();
        if around.is_empty() {
            around
        } else {
            self.whole_edges(&around)
        }
    }

    /// The radius with which the edge bends from side `h` to the next one, if it bends towards the
    /// face to the left of `h`
    fn bend_towards(&self, h: Side, next: Side) -> Option<f64> {
        let turn = self
            .along(h)
            .cross(self.along(next))
            .dot(self.unit_normal(h));
        if turn < 1e-4 {
            return None;
        }
        let half = 0.5 * asin(turn.min(1.0));
        // both pieces count, since a tiny one can stand beside a long one on the same bend
        Some(0.25 * (self.side_length(h) + self.side_length(next)) / sin(half))
    }
}
