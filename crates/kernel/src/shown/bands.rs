//! Strips of a curved shape that only look like a cylinder or a cone

use std::collections::HashSet;
use std::f64::consts::PI;

use super::grow::Growth;
use super::net::{BAND_SPREAD, Bend, FACET_CORNERS, Net, PatchId};
use super::proof::Claim;
use crate::budget::{Limit, step};
use crate::faces::root_of;
use crate::ids::{Id, Table, id};
use crate::surface::Surface;
use crate::topology::angle_between;

id! {
    /// The place of a claim in a list
    ClaimId
}

/// Cones side by side that differ by less than this angle in radians are steps of a curve, about
/// 6 degrees. Nobody draws two like that
const BAND_TURN: f64 = 0.1;

/// A cone is such a step up to this angle too, about 20 degrees, when its neighbors on both sides
/// turn as much and are as broad
const EVEN_TURN: f64 = 0.35;

/// Two turns or breadths are even up to this factor
const EVEN_SPREAD: f64 = 1.3;

/// A curve that is at most this many times the rounding away from a cylinder after one more facet
/// only touches it
const CREEP: f64 = 12.0;

/// How a claim meets what lies around it
#[derive(Clone, Default)]
struct Border {
    /// The length of all of it
    whole: f64,
    /// Where it goes on smoothly into facets of similar breadth: how long, and into which claim if
    /// any
    shared: Vec<(Option<ClaimId>, f64)>,
    /// Where it creeps into a patch that nobody took
    creeping: f64,
    even: EvenSides,
    /// Whether it is one of the steps of a curve
    is_step: bool,
}

/// How far a cone turns to its even neighbors before and behind it along its axis, 0 without one, and
/// which claims those are
#[derive(Clone, Default)]
struct EvenSides {
    before: f64,
    behind: f64,
    beside: Vec<ClaimId>,
}

impl EvenSides {
    fn add(&mut self, net: &Net, g: &Growth, bend: &Bend, own: PatchId, other: Option<ClaimId>) {
        let Surface::Cone { axis, .. } = g.surface.surface() else {
            return;
        };
        let along = |p| axis.view(p).along;
        let side = if along(bend.from) < along(net.patches[own].middle) {
            &mut self.before
        } else {
            &mut self.behind
        };
        *side = side.max(bend.turn);
        if let Some(c) = other
            && !self.beside.contains(&c)
        {
            self.beside.push(c);
        }
    }

    fn are_steps(&self) -> bool {
        let (most, least) = (self.before.max(self.behind), self.before.min(self.behind));
        most <= EVEN_SPREAD * least && self.before > 0.0
    }
}

/// Claims that hang together, and how many they are
struct Groups {
    parent: Table<ClaimId, ClaimId>,
    size: Table<ClaimId, usize>,
}

impl Groups {
    fn join(&mut self, a: ClaimId, b: ClaimId) {
        let (a, b) = (root_of(&self.parent, a), root_of(&self.parent, b));
        if a != b {
            let (low, high) = (a.min(b), a.max(b));
            self.parent[high] = low;
            self.size[low] += self.size[high];
        }
    }

    fn size_of(&self, c: ClaimId) -> usize {
        self.size[root_of(&self.parent, c)]
    }
}

/// So many bands side by side can still be drawn that way
const DRAWN_MOST: usize = 3;

/// A size of a claim that no group with it can be drawn with
const NEVER_DRAWN: usize = 9;

impl Net<'_> {
    /// Drops surfaces that are only a band of a shape that nobody knows
    ///
    /// Each step of a pipe along a free path is a cylinder, and each step of a vase is a cone. Such a
    /// band goes on smoothly into facets of similar breadth, which do not lie on it. A true cylinder
    /// ends at an edge, or runs into something with a surface of its own
    pub(super) fn without_bands(&self, claims: Vec<Claim>) -> Result<Vec<Claim>, Limit> {
        let claims: Table<ClaimId, Claim> = claims.into();
        let mut borders = self.borders(&claims)?;
        for c in claims.ids() {
            if borders[c].even.are_steps() {
                borders[c].is_step = true;
                for o in borders[c].even.beside.clone() {
                    borders[o].is_step |= claims[o].growth.surface.is_cone();
                }
            }
        }
        // the start of a prism or a turned part is square to it, and that of a free path is not
        let mut holds: Table<ClaimId, bool> = claims.map(|c| self.ends_square(&c.growth));
        let mut groups = Groups {
            parent: claims.ids().collect(),
            size: Table::filled(claims.len(), 1),
        };
        let is_band = |c: ClaimId| claims[c].growth.surface.is_strip();
        for (c, claim) in claims.numbered() {
            let border = &borders[c];
            let (mut all, mut open) = (0.0, 0.0);
            for &(other, long) in &border.shared {
                all += long;
                if other.is_none_or(|o| !is_band(o)) {
                    open += long;
                }
            }
            if claim.proof.solid || all <= 0.25 * border.whole {
                holds[c] = true;
            }
            let is_part = claim.proof.around < 180.0;
            // the start of a prism is square to its side, whatever curve that follows
            if is_part && border.creeping > 0.1 * border.whole {
                holds[c] = false;
                groups.size[c] = NEVER_DRAWN;
            }
            if !is_band(c) || is_part || open > 0.25 * border.whole || border.is_step {
                groups.size[c] = NEVER_DRAWN;
            }
        }
        // two or three cones side by side that go more than halfway around were drawn that way, and
        // more of them are the steps of a curve
        for c in claims.ids().filter(|&c| !holds[c]) {
            for &(other, _) in &borders[c].shared {
                if let Some(other) = other
                    && !holds[other]
                {
                    groups.join(c, other);
                }
            }
        }
        let is_kept = |c: ClaimId| holds[c] || groups.size_of(c) <= DRAWN_MOST;
        let all = claims.into_vec().into_iter().enumerate();
        Ok(all
            .filter(|&(c, _)| is_kept(ClaimId::new(c)))
            .map(|(_, claim)| claim)
            .collect())
    }

    /// How much of its border each claim shares with unknown patches, and with every other claim
    fn borders(&self, claims: &Table<ClaimId, Claim>) -> Result<Table<ClaimId, Border>, Limit> {
        let mut owner: Table<PatchId, Option<ClaimId>> = Table::filled(self.patches.len(), None);
        for (c, claim) in claims.numbered() {
            for &i in &claim.growth.members {
                owner[i] = Some(c);
            }
        }
        let mut borders: Table<ClaimId, Border> = Table::filled(claims.len(), Border::default());
        for b in &self.bends {
            step(8)?;
            // both sides of the bend: the patch and its claim, and then those across it
            let sides = [
                (b.a, owner[b.a], b.b, owner[b.b]),
                (b.b, owner[b.b], b.a, owner[b.a]),
            ];
            let (x, y) = (owner[b.a], owner[b.b]);
            if x == y {
                continue;
            }
            let mut is_left_over = false;
            for (_, own, across, theirs) in sides {
                if let (Some(c), None) = (own, theirs) {
                    if self.creeps_into(&claims[c].growth, b, across) {
                        borders[c].creeping += b.len();
                    }
                    is_left_over |= self.is_left_over(&claims[c].growth, across);
                }
            }
            if is_left_over {
                continue;
            }
            for c in [x, y].into_iter().flatten() {
                borders[c].whole += b.len();
            }
            if b.turn > self.turn {
                continue;
            }
            // a pipe that ends in a bend has one slope with it where they meet
            if let (Some(x), Some(y)) = (x, y) {
                let middle = (b.from + b.to) * 0.5;
                let slope = |c: ClaimId| claims[c].growth.surface.gap(middle).way;
                let off = angle_between(slope(x), slope(y));
                if off.min(PI - off) < 0.3 * b.turn {
                    continue;
                }
            }
            let breadths = [self.breadth(b.a, b), self.breadth(b.b, b)];
            let (wide, narrow) = (breadths[0].max(breadths[1]), breadths[0].min(breadths[1]));
            if wide > BAND_SPREAD * narrow {
                continue;
            }
            if let (Some(x), Some(y)) = (x, y)
                && b.turn < BAND_TURN
                && [x, y].iter().all(|&c| claims[c].growth.surface.is_cone())
            {
                borders[x].is_step = true;
                borders[y].is_step = true;
            }
            let is_even = b.turn < EVEN_TURN && wide <= EVEN_SPREAD * narrow;
            for (patch, own, across, theirs) in sides {
                let Some(c) = own else { continue };
                // the flat end of a turned part can be as broad as a facet of its last cone
                if theirs.is_none() && self.patches[across].points.len() > FACET_CORNERS {
                    continue;
                }
                let border = &mut borders[c];
                if is_even {
                    border.even.add(self, &claims[c].growth, b, patch, theirs);
                }
                border.shared.push((theirs, b.len()));
            }
        }
        Ok(borders)
    }

    /// Whether an arc goes on into the patch `i` that nobody took, which leaves it so slowly that the
    /// arc is a piece of another curve, such as the end of an ellipse
    ///
    /// Its curvature changes by less than a quarter there, which puts it off by less than a facet is
    /// deep
    fn creeps_into(&self, g: &Growth, b: &Bend, i: PatchId) -> bool {
        let Surface::Cylinder { axis, .. } = g.surface.surface() else {
            return false;
        };
        // along its axis a wall can end in anything
        if b.turn > self.turn
            || b.way().dot(axis.direction.vector()).abs() < 0.99
            || !self.is_even(b, [b.a, b.b])
        {
            return false;
        }
        // the first corners that rounding alone cannot have moved off
        let gaps = self.corners(i).map(|p| g.surface.off(p));
        let off = gaps
            .filter(|&gap| gap > 3.0 * self.noise)
            .fold(f64::INFINITY, f64::min);
        off <= g.sag.max(CREEP * self.noise)
    }

    /// Whether a patch that nobody took lies on a surface after all, as a sliver does or one that
    /// rounding has tilted
    fn is_left_over(&self, g: &Growth, i: PatchId) -> bool {
        let deep = if self.is_rough() { g.sag } else { 0.0 };
        self.corners(i).all(|p| {
            let gap = g.surface.gap(p).off;
            gap <= 3.0 * self.noise && gap >= -deep - 3.0 * self.noise
        })
    }

    /// Whether a cylinder has a flat end at a right angle to its axis, over a quarter of its border at
    /// least
    fn ends_square(&self, g: &Growth) -> bool {
        let Surface::Cylinder { axis, .. } = g.surface.surface() else {
            return false;
        };
        let inside: HashSet<PatchId> = g.members.iter().copied().collect();
        let (mut whole, mut square) = (0.0, 0.0);
        for &i in &g.members {
            for (_, bend, other) in self.beyond(i) {
                if inside.contains(&other) {
                    continue;
                }
                whole += bend.len();
                let slack = 1e-6 + 4.0 * self.noise / bend.len().max(1e-9);
                let lean = self.patches[other].normal.cross(axis.direction.vector());
                if lean.len() <= slack {
                    square += bend.len();
                }
            }
        }
        square > 0.24 * whole
    }
}
