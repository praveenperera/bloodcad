//! Two parts over the whole range, in legs without a corner of a path

use super::leg::{Leg, Link};
use super::play::SKIN;
use super::search::{Facets, Goal, Near, Search, Stop, TOUCH};
use super::skin::{self, Skin};
use super::{Motion, MotionError, PartTrack};
use crate::affine::Affine;
use crate::bounds::Bounds;
use crate::error::ShapeErrorKind::{Nothing, OverBudget};
use crate::gap::Meeting;
use crate::placement::Placement;
use crate::solid::Solid;
use crate::vector::{ORIGIN, V3};

/// The longest step between two positions, as a share of the range
const LONGEST_STEP: f64 = 1.0 / 72.0;

/// Most positions that a search for them gives
const MOST_POSITIONS: usize = 20_000;

/// How often skins are cut where they meet without being deep, until a search gives up
const MOST_CUTS: usize = 400;

/// What two skins that are close to each other say at a place between them
enum Met {
    /// It is deep in both parts
    Deep,
    /// It is not, and the pieces of the skins that reached there are gone
    Cut,
    /// It is not, and nothing was left to cut
    Stuck,
}

impl Met {
    /// `map` moves the first part to where it is, and `place` is seen from the second one
    fn of(skins: [&mut Skin<'_>; 2], map: Affine, place: V3) -> Self {
        let seen = [Placement::of_rigid(map).inverse().point(place), place];
        // a piece of a skin may reach into places that are not deep
        let is_deep = [0, 1].map(|i| skins[i].holds(seen[i], skin::BETWEEN));
        if is_deep == [true; 2] {
            return Self::Deep;
        }
        let mut is_cut = false;
        for i in 0..2 {
            is_cut |= !is_deep[i] && skins[i].cut_at(seen[i]);
        }
        if is_cut { Self::Cut } else { Self::Stuck }
    }
}

/// The number of a part of a motion
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PartNumber(pub(super) usize);

/// Two parts of a motion and how they move against each other
pub(super) struct Together<'a> {
    motion: &'a Motion,
    first: PartNumber,
    second: PartNumber,
    facets: [&'a Facets; 2],
    /// The shares where legs begin and end
    ends: Vec<f64>,
    legs: Vec<Leg>,
}

impl PartTrack {
    /// The shares of the range where its path has a corner
    pub(super) fn corners(&self) -> impl Iterator<Item = f64> {
        let keys = match self {
            Self::Moves(_) => &[],
            Self::Path(path) => &path.keys[..],
        };
        keys.iter().map(|k| k.share)
    }

    /// The steps of a part between two shares of the range that have no corner of its path between
    /// them
    fn links(&self, m: &Motion, [low, high]: [f64; 2]) -> Vec<Link> {
        let span = m.value(high) - m.value(low);
        match self {
            Self::Moves(moves) => moves
                .iter()
                // a ratio of 0 is no move
                .filter(|v| v.ratio() != 0.0)
                .map(|&v| Link::of_move(v, span, 0.0))
                .collect(),
            Self::Path(path) => {
                let piece = path.piece((low + high) / 2.0);
                let since = m.value(piece.low);
                let moves = piece.moves.iter();
                std::iter::once(Link::of_place(piece.start))
                    .chain(moves.map(|&v| Link::of_move(v, span, since)))
                    .collect()
            }
        }
    }
}

impl Motion {
    /// The shares where a path of the two parts has a corner, with both ends of the range, and the
    /// legs between them
    pub(super) fn legs(&self, first: PartNumber, second: PartNumber) -> (Vec<f64>, Vec<Leg>) {
        let mut ends = vec![0.0, 1.0];
        for part in [first, second] {
            ends.extend(self.part(part).track.corners());
        }
        ends.sort_by(f64::total_cmp);
        ends.dedup();
        let apart = self.part(first).sunk - self.part(second).sunk;
        let legs = ends
            .array_windows::<2>()
            .map(|&between| {
                let one = self.part(first).track.links(self, between);
                let two = self.part(second).track.links(self, between);
                Leg::new(between.map(|share| self.value(share)), one, two, apart)
            })
            .collect();
        (ends, legs)
    }

    /// How a part moves by itself between shares of the range that have no corner of its path
    /// between them
    pub(super) fn own_legs(&self, i: PartNumber, ends: &[f64]) -> Vec<Leg> {
        let leg = |&between: &[f64; 2]| {
            let links = self.part(i).track.links(self, between);
            Leg::new(between.map(|s| self.value(s)), links, Vec::new(), ORIGIN)
        };
        ends.array_windows::<2>().map(leg).collect()
    }

    pub(super) fn together<'a>(
        &'a self,
        [first, second]: [PartNumber; 2],
        facets: [&'a Facets; 2],
    ) -> Together<'a> {
        let (ends, legs) = self.legs(first, second);
        Together {
            motion: self,
            first,
            second,
            facets,
            ends,
            legs,
        }
    }
}

impl Together<'_> {
    pub(super) fn moves(&self) -> bool {
        self.legs.iter().any(Leg::moves)
    }

    fn solids(&self) -> [&Solid; 2] {
        [self.first, self.second].map(|i| &*self.motion.part(i).solid)
    }

    /// The legs that begin before a share of the range
    fn legs_until(&self, until: f64) -> impl Iterator<Item = ([f64; 2], Search<'_>)> {
        self.searches(self.facets, until)
    }

    fn searches<'b>(
        &'b self,
        [first, second]: [&'b Facets; 2],
        until: f64,
    ) -> impl Iterator<Item = ([f64; 2], Search<'b>)> {
        self.ends
            .array_windows::<2>()
            .zip(&self.legs)
            .take_while(move |([low, _], _)| *low < until)
            .map(move |(&ends, leg)| {
                let effort = self.motion.effort;
                (
                    ends,
                    Search {
                        first,
                        second,
                        leg,
                        effort,
                    },
                )
            })
    }

    /// The error for a search that stopped in one of the legs
    fn told(&self, [low, high]: [f64; 2], stop: Stop) -> MotionError {
        match stop {
            Stop::At(share) => self.unproven(low + (high - low) * share),
            Stop::Shape(e) => e.into(),
        }
    }

    /// Nothing is known from this share of the range on
    pub(super) fn unproven(&self, share: f64) -> MotionError {
        let name = |i| self.motion.part(i).name.clone();
        MotionError::Unproven {
            first: name(self.first),
            second: name(self.second),
            value: self.motion.value(share),
        }
    }

    /// Whether the parts share a volume at the start, and where
    ///
    /// Where the shared volume cannot be built, which is so for parts that only touch, the skins
    /// tell whether a ball of 0.02 mm fits into both
    pub(super) fn overlap(&self) -> Result<Option<Near>, MotionError> {
        let [first, second] = self.solids();
        let start = first.moved(self.legs[0].frame(0.0, 0.0).map)?;
        match start.meeting(second)? {
            Meeting::Apart { .. } => Ok(None),
            Meeting::Overlaps { .. } => Ok(Some(Near {
                gap: 0.0,
                share: 0.0,
                place: start.intersect(second)?.centroid(),
            })),
            Meeting::Unclear => {
                let [mut one, mut two] = [first, second].map(|s| Skin::of(s, SKIN));
                self.deep_at([&mut one, &mut two], 0.0)
            }
        }
    }

    /// The first moment before `until` at which the parts meet, as a share of the whole range
    pub(super) fn first_contact(&self, until: f64) -> Result<Option<Near>, MotionError> {
        if let Some(meets) = self.overlap()? {
            return Ok(Some(meets));
        }
        if !self.moves() {
            return Ok(None);
        }
        for (ends @ [low, high], search) in self.legs_until(until) {
            let goal = Goal::touch((until - low) / (high - low));
            let found = search
                .hunt(0.0, goal)
                .map_err(|stop| self.told(ends, stop))?;
            if let Some(n) = found {
                return Ok(Some(Near {
                    share: low + (high - low) * n.share,
                    ..n
                }));
            }
        }
        Ok(None)
    }

    /// The first moment between two shares of the range at which the parts are in each other by
    /// twice the depth of their skins, and proves that they are not before
    ///
    /// Something as deep as that is as wide too, so it is found however thin the parts are
    pub(super) fn first_sink(
        &self,
        mut skins: [&mut Skin<'_>; 2],
        [from, until]: [f64; 2],
    ) -> Result<Option<Near>, MotionError> {
        let [one, two] = &mut skins;
        if let Some(sink) = self.deep_at([one, two], from)? {
            return Ok(Some(sink));
        }
        if !self.moves() {
            return Ok(None);
        }
        let depth = skins[0].depth();
        // where the parts are known to be apart up to
        let mut known = from;
        'cut: for _ in 0..MOST_CUTS {
            let facets = [skins[0].facets(), skins[1].facets()];
            if facets.iter().any(|f| f.triangles.is_empty()) {
                return Ok(None);
            }
            for (ends @ [low, high], search) in self.searches([&facets[0], &facets[1]], until) {
                if high <= known {
                    continue;
                }
                let within = |share: f64| (share - low) / (high - low);
                let goal = Goal::FirstContact {
                    until: within(until),
                    clear: skin::CLEAR * depth,
                    meet: skin::MEET * depth,
                };
                let start = within(known).max(0.0);
                let hit = search
                    .hunt(start, goal)
                    .map_err(|stop| self.told(ends, stop))?;
                let Some(n) = hit else { continue };
                let share = low + (high - low) * n.share;
                let [one, two] = &mut skins;
                match Met::of([one, two], search.leg.frame(n.share, 0.0).map, n.place) {
                    Met::Deep => return Ok(Some(Near { share, ..n })),
                    Met::Cut => {}
                    Met::Stuck => return Err(self.unproven(share)),
                }
                known = share;
                continue 'cut;
            }
            return Ok(None);
        }
        Err(self.unproven(known))
    }

    /// Whether the parts are that deep in each other at a share of the range
    ///
    /// The skins meet then, unless something deep in one part is all inside of the other one. They
    /// may meet anywhere, such as in the middle of two crossed bars, so all of them is compared
    pub(super) fn deep_at(
        &self,
        mut skins: [&mut Skin<'_>; 2],
        share: f64,
    ) -> Result<Option<Near>, MotionError> {
        let at = self.ends.partition_point(|&end| end <= share);
        let leg = at.clamp(1, self.legs.len()) - 1;
        let ends @ [low, high] = [self.ends[leg], self.ends[leg + 1]];
        let within = (share - low) / (high - low);
        let map = self.legs[leg].frame(within, 0.0).map;
        let [first, second] = self.solids();
        let there = first.moved(map)?;
        if matches!(there.meeting(second)?, Meeting::Apart { .. }) {
            return Ok(None);
        }
        let near = skin::MEET * skins[0].depth();
        let mut cuts = 0;
        loop {
            let facets = [skins[0].facets(), skins[1].facets()];
            if facets.iter().any(|f| f.triangles.is_empty()) {
                return Ok(None);
            }
            let search = Search {
                first: &facets[0],
                second: &facets[1],
                leg: &self.legs[leg],
                effort: self.motion.effort,
            };
            let met = search
                .meets_at(within, near)
                .map_err(|stop| self.told(ends, stop))?;
            let Some(n) = met else { break };
            let [one, two] = skins;
            match Met::of([&mut *one, &mut *two], map, n.place) {
                Met::Deep => return Ok(Some(Near { share, ..n })),
                Met::Cut if cuts < MOST_CUTS => cuts += 1,
                Met::Cut | Met::Stuck => return Err(self.unproven(share)),
            }
            skins = [one, two];
        }
        let room = match there.intersect(second) {
            Ok(shared) => shared.bounds(),
            Err(e) => match e.kind {
                Nothing => return Ok(None),
                OverBudget(_) => return Err(e.into()),
                // nobody knows what they share, but it is in both boxes
                _ => {
                    let (a, b) = (there.bounds(), second.bounds());
                    Bounds {
                        low: a.low.high(b.low),
                        high: a.high.low(b.high),
                    }
                }
            },
        };
        let back = Placement::of_rigid(map).inverse();
        let [one, two] = [&*skins[0], &*skins[1]];
        let own = one.places().map(|p| (p, map.point(p)));
        let others = two.places().map(|p| (back.point(p), p));
        let in_room = |p: &(V3, V3)| room.touches(Bounds::point(p.1));
        let is_inside =
            |&(p, q): &(V3, V3)| one.holds(p, skin::INSIDE) && two.holds(q, skin::INSIDE);
        let place = own.chain(others).filter(in_room).find(is_inside);
        let place = place.map(|(_, q)| q);
        Ok(place.map(|place| Near {
            gap: 0.0,
            share,
            place,
        }))
    }

    /// The smallest gap, if it is below `limit`, or any moment at which the parts meet. A gap that
    /// is smaller than `known` by less than the accuracy may be left out. The parts must not share
    /// a volume at the start, since one may be all inside of the other then
    pub(super) fn nearest(
        &self,
        accuracy: f64,
        known: f64,
        limit: f64,
    ) -> Result<Option<Near>, MotionError> {
        if !self.moves() {
            return Ok(None);
        }
        let mut best: Option<Near> = None;
        for (ends @ [low, high], search) in self.legs_until(f64::INFINITY) {
            let goal = Goal::SmallestGap {
                best: best.map_or(known, |b| b.gap),
                below: limit,
                accuracy,
            };
            let found = search
                .hunt(0.0, goal)
                .map_err(|stop| self.told(ends, stop))?;
            if let Some(n) = found {
                best = Some(Near {
                    share: low + (high - low) * n.share,
                    ..n
                });
                if n.gap <= TOUCH {
                    break;
                }
            }
        }
        Ok(best)
    }

    /// Shares of the range, close enough that the parts move by at most `stride` mm against each
    /// other from one to the next
    ///
    /// Only the places where both can meet count, so a small part on a large one takes no more of
    /// them than on a small one. Fails with the share that it got to when that takes far too many
    pub(super) fn steps(&self, stride: f64) -> Result<Vec<f64>, f64> {
        let [one, two] = self.solids().map(Solid::bounds);
        let mut out = Vec::new();
        for (ends, leg) in self.ends.array_windows::<2>().zip(&self.legs) {
            let [low, high] = *ends;
            let long = high - low;
            let mut within = 0.0;
            let mut step = LONGEST_STEP / long;
            while within < 1.0 {
                let share = low + long * within;
                if out.len() >= MOST_POSITIONS {
                    return Err(share);
                }
                out.push(share);
                if !leg.moves() {
                    break;
                }
                step = step.min(LONGEST_STEP / long).min(1.0 - within);
                while leg.travel(one, two, [within + step / 2.0, step / 2.0], stride) > stride {
                    step /= 1.5;
                }
                within += step;
                step *= 1.5;
            }
        }
        out.push(1.0);
        Ok(out)
    }
}

impl Leg {
    /// How far anything moves at most from the start of a stretch to its end, where both parts can
    /// meet. Parts that are apart first have to come together, so their distance does not count
    fn travel(&self, one: Bounds, two: Bounds, [middle, half]: [f64; 2], stride: f64) -> f64 {
        let f = self.frame(middle, half);
        // a little room, for what comes in during that time
        let (a, b) = (f.moved(one).grown(2.0 * stride), two.grown(2.0 * stride));
        let apart = a.gap2(b).sqrt();
        // of parts that cannot meet there, the smaller one counts as a whole
        let place = if apart == 0.0 {
            Bounds {
                low: a.low.high(b.low),
                high: a.high.low(b.high),
            }
        } else if one.size().len() < two.size().len() {
            a
        } else {
            b
        };
        let speed = place
            .corners()
            .into_iter()
            .fold(0.0f64, |fast, c| fast.max(f.speed(c)));
        let back = Placement::of_rigid(f.map).inverse();
        let around = place.size().len() / 2.0;
        // the speed is that of the middle, and `bend` bounds how it changes to both sides
        2.0 * half * speed + 2.0 * f.bend(back.point(place.center()), around) - apart
    }
}
