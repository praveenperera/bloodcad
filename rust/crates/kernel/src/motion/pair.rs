//! Two parts over the whole range, in legs without a corner of a path

use super::leg::{Leg, Link};
use super::search::{Facets, Goal, Near, Search, Stop, TOUCH};
use super::{Motion, MotionError, PartTrack};
use crate::bounds::Bounds;
use crate::gap::Meeting;
use crate::placement::Placement;
use crate::solid::Solid;

/// The longest step between two positions, as a share of the range
const LONGEST_STEP: f64 = 1.0 / 72.0;

/// Most positions that a search for them gives
const MOST_POSITIONS: usize = 20_000;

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
            if let PartTrack::Path(path) = &self.part(part).track {
                ends.extend(path.keys.iter().map(|k| k.share));
            }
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
        let [first, second] = self.facets;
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
    pub(super) fn overlap(&self) -> Result<Option<Near>, MotionError> {
        let [first, second] = self.solids();
        let start = first.moved(self.legs[0].frame(0.0, 0.0).map)?;
        if let Meeting::Overlaps { .. } = start.meeting(second) {
            let place = start.intersect(second)?.centroid();
            return Ok(Some(Near {
                gap: 0.0,
                share: 0.0,
                place,
            }));
        }
        Ok(None)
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
            let goal = Goal::FirstContact {
                until: (until - low) / (high - low),
            };
            let found = search.hunt(goal).map_err(|stop| self.told(ends, stop))?;
            if let Some(n) = found {
                return Ok(Some(Near {
                    share: low + (high - low) * n.share,
                    ..n
                }));
            }
        }
        Ok(None)
    }

    /// The smallest gap, if it is below `limit`, or any moment at which the parts meet. They must
    /// not share a volume at the start, since one may be all inside of the other then
    pub(super) fn nearest(&self, accuracy: f64, limit: f64) -> Result<Option<Near>, MotionError> {
        if !self.moves() {
            return Ok(None);
        }
        let mut best: Option<Near> = None;
        for (ends @ [low, high], search) in self.legs_until(f64::INFINITY) {
            let goal = Goal::SmallestGap {
                best: best.map_or(limit, |b| b.gap),
                accuracy,
            };
            let found = search.hunt(goal).map_err(|stop| self.told(ends, stop))?;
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
