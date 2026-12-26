//! The search for the first contact and the smallest gap of two parts over a stretch of the range
//!
//! Nothing slips between two positions. The search bounds how far anything can come towards the
//! other part during a stretch, and cuts the stretch in half until that is less than the gap

use super::leg::{Frame, Leg, MovingBox, Reach};
use super::ring::Turning;
use crate::bounds::Bounds;
use crate::budget::check_budget;
use crate::error::ShapeError;
use crate::slide::touch::{Touch, square_to};
use crate::solid::Solid;
use crate::tree::{BoxTree, TreeKind};
use crate::vector::V3;

/// Parts this close touch, in mm, and touching counts as meeting. It is far above rounding, so it
/// does not matter how the last digits of a place were summed
pub(super) const TOUCH: f64 = 1e-4;

/// Two parts are only left out as clear of each other when they are proven farther apart than this.
/// Without that, a gap of rounding would hide a contact. It is a little less than [`TOUCH`], so
/// that the search ends for parts that stay just as far apart as that
pub(super) const NO_TOUCH: f64 = 0.9 * TOUCH;

/// How much room a search leaves below the least gap that it is asked for, in mm. Without that, it
/// would not end for parts that stay just as far apart as that, as rounding tells either
const ROOM: f64 = 1e-9;

/// The first contact is found to within this share of the range
const INSTANT: f64 = 1e-7;

/// How far parts may move against each other, compared with their size, before a look at smaller
/// parts pays
const LONG_MOVE: f64 = 0.5;

/// Most pairs of boxes and triangles that one search looks at
pub(super) const EFFORT: u64 = 100_000_000;

/// A search asks for the budget once for so many pairs
const PAIRS_PER_LOOK: u64 = 4096;

/// The gap is taken from this many single moments first, when there is none to beat
const FIRST_LOOKS: u32 = 8;

/// The triangles of a part and a tree around them
pub(super) struct Facets {
    pub(super) triangles: Vec<[V3; 3]>,
    pub(super) tree: BoxTree,
}

impl Facets {
    pub(super) fn of(solid: &Solid) -> Self {
        Self {
            triangles: solid.places().collect(),
            tree: solid.tree(0.0),
        }
    }
}

/// Why a search ended without an answer
pub(super) enum Stop {
    /// Nothing is known from this share on
    At(f64),
    Shape(ShapeError),
}

impl From<ShapeError> for Stop {
    fn from(e: ShapeError) -> Self {
        Self::Shape(e)
    }
}

/// Where the first part comes nearest to the second, as a share of the range. The place is seen
/// from the second
#[derive(Clone, Copy)]
pub(super) struct Near {
    pub(super) gap: f64,
    pub(super) share: f64,
    pub(super) place: V3,
}

/// Something of each part that may come near something of the other
#[derive(Clone, Copy)]
pub(super) enum Pair {
    /// Nodes of the trees
    Nodes {
        a: u32,
        b: u32,
    },
    Facets {
        a: u32,
        b: u32,
    },
}

/// A stretch of the range, and all pairs that are not proven apart in it
pub(super) struct Stretch {
    pub(super) middle: f64,
    pub(super) half: f64,
    pub(super) pairs: Vec<Pair>,
}

/// What a search is after, and the best it has found
#[derive(Clone, Copy)]
pub(super) enum Goal {
    /// The first moment before `until` at which they are as close as `meet`, which is more than
    /// `clear`. The rest of the way is proven to be farther apart than that
    FirstContact { until: f64, clear: f64, meet: f64 },
    /// The smallest gap below `below`, to within `accuracy`. The accuracy does not count for that
    /// limit: when nothing is found, all gaps are proven to be more than `kept`, which is a little
    /// less. Neither the limit nor `best` may be less than [`TOUCH`], as contacts alone are for the
    /// other goal
    SmallestGap {
        best: f64,
        below: f64,
        kept: f64,
        accuracy: f64,
    },
}

/// A triangle of the first part during the time of a frame
pub(super) struct MovingFacet {
    pub(super) number: u32,
    pub(super) corners: [V3; 3],
    pub(super) around: MovingBox,
    pub(super) bend: f64,
    /// Across its own plane, if it has one
    pub(super) reach: Option<Reach>,
}

/// Two parts, with the first one moving as seen from the second
pub(super) struct Search<'a> {
    pub(super) first: &'a Facets,
    pub(super) second: &'a Facets,
    pub(super) leg: &'a Leg,
    /// Most pairs to look at
    pub(super) effort: u64,
}

/// Counts pairs, and stops at too many or when the budget is used up
pub(super) struct Work {
    done: u64,
    most: u64,
}

impl Work {
    pub(super) fn new(most: u64) -> Self {
        Self { done: 0, most }
    }

    /// `from` is the share that everything is known up to
    #[inline]
    pub(super) fn step(&mut self, from: f64) -> Result<(), Stop> {
        self.done += 1;
        if self.done.is_multiple_of(PAIRS_PER_LOOK) {
            check_budget()?;
        }
        if self.done > self.most {
            Err(Stop::At(from))
        } else {
            Ok(())
        }
    }
}

impl Near {
    /// Whether the parts touch there, which is the one rule for all checks of a motion
    pub(super) fn touches(&self) -> bool {
        self.gap <= TOUCH
    }
}

impl Goal {
    /// Parts farther apart than this need no closer look
    fn enough(self) -> f64 {
        match self {
            Self::FirstContact { clear, .. } => clear,
            Self::SmallestGap {
                best,
                kept,
                accuracy,
                ..
            } => (best - accuracy).min(kept).max(NO_TOUCH),
        }
    }

    /// Nothing changes for a pair that never gets closer than this
    fn of_use(self) -> f64 {
        match self {
            Self::FirstContact { meet, .. } => meet,
            Self::SmallestGap { best, below, .. } => best.min(below),
        }
    }

    /// The first moment before `until` at which two parts touch
    pub(super) fn touch(until: f64) -> Self {
        Self::FirstContact {
            until,
            clear: NO_TOUCH,
            meet: TOUCH,
        }
    }

    /// The smallest gap below a limit and below the best one so far
    pub(super) fn smallest_gap(best: f64, below: f64, accuracy: f64) -> Self {
        Self::SmallestGap {
            best,
            below,
            kept: below - ROOM,
            accuracy,
        }
    }
}

impl Stretch {
    /// Everything from a share on
    fn after(from: f64, pairs: Vec<Pair>) -> Self {
        Self {
            middle: (from + 1.0) / 2.0,
            half: (1.0 - from) / 2.0,
            pairs,
        }
    }

    fn moment(at: f64, pairs: Vec<Pair>) -> Self {
        Self {
            middle: at,
            half: 0.0,
            pairs,
        }
    }

    /// Where it begins, or the start of the range for a single moment
    pub(super) fn low(&self) -> f64 {
        if self.half > 0.0 {
            self.middle - self.half
        } else {
            0.0
        }
    }

    /// Both halves, the first one last
    pub(super) fn halves(middle: f64, half: f64, pairs: Vec<Pair>) -> [Self; 2] {
        let half = half / 2.0;
        [
            Self {
                middle: middle + half,
                half,
                pairs: pairs.clone(),
            },
            Self {
                middle: middle - half,
                half,
                pairs,
            },
        ]
    }
}

impl Search<'_> {
    /// Looks at stretches of the range from the share `from` on, and cuts them in half until all
    /// pairs are decided
    pub(super) fn hunt(&self, from: f64, goal: Goal) -> Result<Option<Near>, Stop> {
        let all = vec![Pair::Nodes { a: 0, b: 0 }];
        let mut open = vec![Stretch::after(from, all.clone())];
        // without a gap to beat, a few single moments find one, which spares most of the work
        if goal.of_use() == f64::INFINITY {
            let moment = |k| Stretch::moment(f64::from(k) / f64::from(FIRST_LOOKS), all.clone());
            open.extend((0..=FIRST_LOOKS).map(moment));
        }
        self.decide(open, goal)
    }

    /// Two facets that are closer than `near` at one moment
    pub(super) fn meets_at(&self, share: f64, near: f64) -> Result<Option<Near>, Stop> {
        let goal = Goal::FirstContact {
            until: f64::INFINITY,
            clear: near,
            meet: near,
        };
        let all = vec![Pair::Nodes { a: 0, b: 0 }];
        self.decide(vec![Stretch::moment(share, all)], goal)
    }

    /// Works off the last stretch first
    fn decide(&self, mut open: Vec<Stretch>, first: Goal) -> Result<Option<Near>, Stop> {
        let mut goal = first;
        let mut found = None;
        let mut work = Work::new(self.effort);
        let turning = self.leg.axle().map(|axle| {
            Turning::new(
                [self.first, self.second],
                self.leg.frame(0.0, 0.0).map,
                axle,
            )
        });
        let whole = self.first.tree.nodes[0].bounds;
        while let Some(mut now) = open.pop() {
            if let Goal::FirstContact { until, .. } = goal
                && now.middle - now.half >= until
            {
                continue;
            }
            let f = self.leg.frame(now.middle, now.half);
            let most_bend = f.bend(whole.center(), whole.size().len() / 2.0);
            let mut left = Vec::new();
            // pairs with the same triangle of the first part mostly follow each other
            let mut last: Option<MovingFacet> = None;
            while let Some(pair) = now.pairs.pop() {
                work.step(now.low())?;
                let mut enough = goal.enough();
                let of_use = goal.of_use();
                let keeps_off = turning.as_ref().is_some_and(|t| match pair {
                    Pair::Nodes { a, b } => t.nodes_keep(a, b, of_use),
                    Pair::Facets { a, b } => t.facets_keep(a, b, of_use),
                });
                if keeps_off {
                    continue;
                }
                let (a, b) = match pair {
                    Pair::Nodes { a, b } => {
                        self.look_into(&f, [a, b], most_bend, enough, &mut now.pairs, &mut left);
                        continue;
                    }
                    Pair::Facets { a, b } => (a, b),
                };
                let here = match last {
                    Some(l) if l.number == a => l,
                    _ => self.facet(&f, a),
                };
                if let Some(t) = self.unclear(&f, &here, b, enough) {
                    let q = self.second.triangles[b as usize];
                    let near = |gap| Near {
                        gap,
                        share: f.share,
                        place: (t.on_a + t.on_b) * 0.5,
                    };
                    let mut is_open = f.half > 0.0;
                    match goal {
                        Goal::FirstContact { until, clear, meet } => {
                            if t.gap <= meet {
                                if f.share < until {
                                    goal = Goal::FirstContact {
                                        until: f.share,
                                        clear,
                                        meet,
                                    };
                                    found = Some(near(0.0));
                                }
                                if f.half > INSTANT {
                                    left.push(pair);
                                }
                                is_open = false;
                            }
                        }
                        Goal::SmallestGap {
                            below,
                            kept,
                            accuracy,
                            ..
                        } => {
                            if t.gap < of_use {
                                goal = Goal::SmallestGap {
                                    best: t.gap,
                                    below,
                                    kept,
                                    accuracy,
                                };
                                found = Some(near(t.gap));
                                // nothing is nearer than parts that meet
                                if near(t.gap).touches() {
                                    return Ok(found);
                                }
                                enough = goal.enough();
                            }
                        }
                    }
                    if is_open
                        && f.apart(here.corners, q, [t.on_a, t.on_b], t.gap, here.bend) <= enough
                    {
                        left.push(pair);
                    }
                }
                last = Some(here);
            }
            if !left.is_empty() {
                open.extend(Stretch::halves(now.middle, now.half, left));
            }
        }
        Ok(found)
    }

    /// Looks at two nodes: drops them when they stay farther apart than `enough`, opens them up, or
    /// leaves them for a shorter time
    pub(super) fn look_into(
        &self,
        f: &Frame<'_>,
        [a, b]: [u32; 2],
        most_bend: f64,
        enough: f64,
        pairs: &mut Vec<Pair>,
        left: &mut Vec<Pair>,
    ) {
        let m = self.first.tree.nodes[a as usize];
        let n = self.second.tree.nodes[b as usize];
        let there = f.pace(f.moved(m.bounds));
        // most pairs are far apart, and then the bend of the whole part is good enough
        if f.keeps_off(&there, n.bounds, most_bend, enough) {
            return;
        }
        let (big, small) = (m.bounds.size().len() / 2.0, n.bounds.size().len() / 2.0);
        let bend = f.bend(m.bounds.center(), big);
        if f.keeps_off(&there, n.bounds, bend, enough) {
            return;
        }
        // parts that move past each other by more than their size come close to too many others. A
        // shorter time leaves fewer pairs to look at
        let center = f.map.point(m.bounds.center());
        let travel = (f.speed(center) + f.spin.len() * big) * f.half + bend;
        if travel > (big + small) * LONG_MOVE {
            left.push(Pair::Nodes { a, b });
        } else {
            self.open_up(f, [a, b], &there, bend, enough, pairs);
        }
    }

    /// The nearest points of two triangles, unless a plane shows that they stay farther apart than
    /// `enough`
    pub(super) fn unclear(
        &self,
        f: &Frame<'_>,
        here: &MovingFacet,
        b: u32,
        enough: f64,
    ) -> Option<Touch> {
        // most triangles of nearby nodes are far apart, which their boxes show at once
        if f.keeps_off(
            &here.around,
            self.second.tree.boxes[b as usize],
            here.bend,
            enough,
        ) {
            return None;
        }
        let q = self.second.triangles[b as usize];
        // the plane of one often keeps the other away, such as around a pin in its hole
        let is_clear = |r: Option<Reach>| r.is_some_and(|r| r.apart(q) > enough);
        if is_clear(here.reach) || is_clear(f.reach(here.corners, here.bend, square_to(q))) {
            return None;
        }
        Some(Touch::of(here.corners, q))
    }

    /// All about a triangle of the first part that does not depend on the other triangle
    pub(super) fn facet(&self, f: &Frame<'_>, number: u32) -> MovingFacet {
        let p = self.first.triangles[number as usize];
        let corners = p.map(|x| f.map.point(x));
        let middle = (p[0] + p[1] + p[2]) * (1.0 / 3.0);
        let [a, b, c] = p.map(|x| (x - middle).len());
        let bend = f.bend(middle, a.max(b).max(c));
        MovingFacet {
            number,
            corners,
            around: f.pace(Bounds::of(&corners)),
            bend,
            reach: f.reach(corners, bend, square_to(corners)),
        }
    }

    /// Replaces two nodes by the smaller ones, the nearest ones last, or by the triangles in them
    ///
    /// Leaves out triangles that stay farther than `enough` from all of the other node. `here` is
    /// the box of the first one
    fn open_up(
        &self,
        f: &Frame<'_>,
        [a, b]: [u32; 2],
        here: &MovingBox,
        bend: f64,
        enough: f64,
        out: &mut Vec<Pair>,
    ) {
        let (tree, other) = (&self.first.tree, &self.second.tree);
        let (m, n) = (tree.nodes[a as usize], other.nodes[b as usize]);
        let first_is_larger = m.bounds.size().len() >= n.bounds.size().len();
        let ends = |right: u32, of: u32| [of + 1, right];
        let halves: [[u32; 2]; 2] = match (m.kind, n.kind) {
            (
                TreeKind::Leaf { first, count },
                TreeKind::Leaf {
                    first: second,
                    count: more,
                },
            ) => {
                let near_first = tree.order[TreeKind::leaf(first, count)]
                    .iter()
                    .filter(|&&t| {
                        let own = f.pace(f.moved(tree.boxes[t as usize]));
                        !f.keeps_off(&own, n.bounds, bend, enough)
                    });
                let near_second: Vec<u32> = other.order[TreeKind::leaf(second, more)]
                    .iter()
                    .copied()
                    .filter(|&t| !f.keeps_off(here, other.boxes[t as usize], bend, enough))
                    .collect();
                for &a in near_first {
                    out.extend(near_second.iter().map(|&b| Pair::Facets { a, b }));
                }
                return;
            }
            (TreeKind::Branch { right }, TreeKind::Leaf { .. }) => ends(right, a).map(|a| [a, b]),
            (TreeKind::Leaf { .. }, TreeKind::Branch { right }) => ends(right, b).map(|b| [a, b]),
            (TreeKind::Branch { right }, TreeKind::Branch { .. }) if first_is_larger => {
                ends(right, a).map(|a| [a, b])
            }
            (TreeKind::Branch { .. }, TreeKind::Branch { right }) => ends(right, b).map(|b| [a, b]),
        };
        let gap = |[a, b]: [u32; 2]| {
            let center = |tree: &BoxTree, i: u32| tree.nodes[i as usize].bounds.center();
            (f.map.point(center(tree, a)) - center(other, b)).len()
        };
        let [one, two] = halves;
        let order = if gap(one) <= gap(two) {
            [two, one]
        } else {
            [one, two]
        };
        out.extend(order.map(|[a, b]| Pair::Nodes { a, b }));
    }
}
