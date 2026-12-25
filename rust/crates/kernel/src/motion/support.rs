//! The proof that something holds each loose part up over the whole range
//!
//! A look at single positions misses a hole that a part falls into between two of them. So a stretch
//! of the range is only done when a place of the one part stays right above the material of the
//! other one during all of it, and is cut in half until that is so

use super::drop::{AT_ONCE, Touchdown};
use super::leg::Leg;
use super::pair::PartNumber;
use super::rest::{Resting, SAME_DEPTH};
use super::{Motion, MotionError};
use crate::affine::Affine;
use crate::budget::check_budget;
use crate::placement::Placement;
use crate::vector::{V2, V3, v2, v3};

/// The range is parted into this many stretches first
const STRETCHES: f64 = 72.0;

/// Nothing holds a part up at a moment when half a stretch around it is this short, as a share of
/// the range
const SHORTEST: f64 = 1e-7;

/// Most stretches that one proof looks at
const MOST_STRETCHES: usize = 40_000;

/// How many places of two parts are tried for a stretch, the widest ones first
const PLACES: usize = 24;

/// The least room around a place, in mm. Parts that move alike need none but for rounding
const ROUNDING: f64 = 1e-6;

/// A place where a face that looks down is above one that looks up
#[derive(Clone, Copy, Debug)]
pub(super) struct Spot {
    pub(super) at: V2,
    /// How much of the two faces is above each other, in mm²
    pub(super) area: f64,
    /// How high the upper and the lower face are there
    pub(super) heights: [f64; 2],
}

/// Which way the material of a part is looked for
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Side {
    Below,
    Above,
}

impl Side {
    /// Measures heights so that the material that is looked for is always below
    pub(super) fn height(self, z: f64) -> f64 {
        match self {
            Self::Below => z,
            Self::Above => -z,
        }
    }
}

/// The room in which there has to be nothing but material
#[derive(Clone, Copy, Debug)]
pub(super) struct Block {
    pub(super) at: V2,
    /// Half of its width
    pub(super) wide: f64,
    /// Half of its height
    pub(super) deep: f64,
    /// It is looked for from here down to the lowest place of its middle
    pub(super) top: f64,
    pub(super) lowest: f64,
}

/// How a part moves as seen from another one that it may lie on, or that may lie on it
pub(super) struct View {
    ends: Vec<f64>,
    legs: Vec<Leg>,
    /// How fast the way up changes as the other part sees it, in radians for each leg
    tilts: Vec<f64>,
}

/// Where nothing was found that holds a part
pub(super) struct Drop {
    pub(super) part: usize,
    pub(super) share: f64,
}

impl View {
    fn new(m: &Motion, part: usize, from: usize, up: V3) -> Self {
        let (ends, legs) = m.legs(PartNumber(part), PartNumber(from));
        let tilts = m.own_legs(PartNumber(from), &ends);
        Self {
            tilts: tilts.iter().map(|leg| leg.tilt(up)).collect(),
            ends,
            legs,
        }
    }

    /// How far a place of the part may get to the side and up or down during a stretch, and how far
    /// the way up may turn. `there` takes the other part to where up is z
    fn reach(&self, place: V3, [middle, half]: [f64; 2], there: Affine) -> [f64; 3] {
        let at = self.ends.partition_point(|&end| end <= middle);
        let i = at.clamp(1, self.legs.len()) - 1;
        let [low, high] = [self.ends[i], self.ends[i + 1]];
        let half = half / (high - low);
        let f = self.legs[i].frame((middle - low) / (high - low), half);
        let speed = there.vector(f.velocity(f.map.point(place)));
        let bend = f.bend(place, 0.0);
        [
            v2(speed.x, speed.y).len() * half + bend,
            speed.z.abs() * half + bend,
            self.tilts[i] * half,
        ]
    }
}

impl Resting<'_> {
    /// The first moment at which it is not proven that every part is held up at a depth of at most
    /// `goals`, however short the stretch around it is
    pub(super) fn first_drop(&mut self, goals: &[f64]) -> Result<Option<Drop>, MotionError> {
        let ends = self.motion.all_ends();
        let mut open = Vec::new();
        for &[low, high] in ends.array_windows::<2>() {
            let count = ((high - low) * STRETCHES).ceil();
            let half = (high - low) / count / 2.0;
            let mut k = 0.0;
            while k < count {
                open.push([low + half * (2.0 * k + 1.0), half]);
                k += 1.0;
            }
        }
        // the first one last
        open.reverse();
        let mut done = 0;
        while let Some(now @ [middle, half]) = open.pop() {
            let Some(part) = self.unheld(now, goals)? else {
                continue;
            };
            done += 1;
            if half < SHORTEST || done > MOST_STRETCHES {
                return Ok(Some(Drop {
                    part,
                    share: middle,
                }));
            }
            let half = half / 2.0;
            open.extend([[middle + half, half], [middle - half, half]]);
        }
        Ok(None)
    }

    /// A part that may go deeper than its goal during a stretch
    fn unheld(&mut self, now: [f64; 2], goals: &[f64]) -> Result<Option<usize>, MotionError> {
        check_budget()?;
        self.put_moving(now[0]);
        let n = self.count();
        let mut falls = vec![None; n * n];
        let mut left = None;
        // what is held mostly is enough, and the loose parts only matter where it is not
        for is_held in [true, false] {
            for (k, fall) in falls.iter_mut().enumerate() {
                let (i, j) = (k / n, k % n);
                if !self.held[i] && self.held[j] == is_held && self.bodies[i] != self.bodies[j] {
                    *fall = self.fall_during([i, j], now, goals[i]);
                }
            }
            let (deep, _) = self.settle(&falls, 0.0);
            left = (0..n).find(|&i| deep[i].sinks > goals[i] + SAME_DEPTH);
            if left.is_none() {
                break;
            }
        }
        Ok(left)
    }

    /// No fall of the first part onto the second one is longer than this during a stretch, if that
    /// is known and less than `limit`
    fn fall_during(
        &mut self,
        parts @ [i, j]: [usize; 2],
        now: [f64; 2],
        limit: f64,
    ) -> Option<Touchdown> {
        if self.still[i] && self.still[j] {
            let n = self.count();
            return self.known.as_ref().and_then(|k| k.falls[i * n + j]);
        }
        let motion = self.motion;
        let up = Placement::of_rigid(self.up)
            .inverse()
            .map()
            .vector(v3(0.0, 0.0, 1.0));
        for [part, from] in [[i, j], [j, i]] {
            let view = || View::new(motion, part, from, up);
            self.views.entry([part, from]).or_insert_with(view);
        }
        let sunk = self.motion.depth(parts);
        let (upper, lower) = (&self.hanging[i], &self.hanging[j]);
        let mut spots = upper.spots(lower, limit, sunk);
        if spots.len() > PLACES {
            spots.select_nth_unstable_by(PLACES, |a, b| b.area.total_cmp(&a.area));
            spots.truncate(PLACES);
        }
        let mut best: Option<Touchdown> = None;
        for s in spots {
            // either a place of the upper part stays above the lower one, or a place of the lower
            // part stays below the upper one. When the upper face is sunk below the lower one,
            // only Side::Below checks that the lower solid still reaches down to the upper face
            let sides: &[Side] = if s.heights[0] < s.heights[1] - AT_ONCE {
                &[Side::Below]
            } else {
                &[Side::Below, Side::Above]
            };
            for &side in sides {
                let ([own, other], base, [near, far]) = match side {
                    Side::Below => ([upper, lower], [i, j], s.heights),
                    Side::Above => ([lower, upper], [j, i], [s.heights[1], s.heights[0]]),
                };
                let limit = best.map_or(limit, |b| b.fall);
                let place = own.modeled(s.at.at_height(near));
                let [aside, along, turn] = self.views[&base].reach(place, now, other.place());
                let deep = (along + limit * turn * turn / 2.0).max(ROUNDING);
                let block = Block {
                    at: s.at,
                    wide: (aside + limit * turn).max(ROUNDING),
                    deep,
                    // material must support the part at or below `near`, never strictly above it
                    top: (side.height(near) + deep).min(side.height(far)),
                    lowest: side.height(near) - limit,
                };
                if let Some(middle) = other.material(side, block) {
                    debug_assert!(middle <= side.height(near) + 1e-9);
                    best = Some(Touchdown {
                        fall: (side.height(near) - middle).max(0.0),
                        place: s.at.at_height(s.heights[1]),
                    });
                }
            }
        }
        best
    }
}

impl Motion {
    /// All shares of the range where the path of some part has a corner, with both ends
    fn all_ends(&self) -> Vec<f64> {
        let mut ends = vec![0.0, 1.0];
        for part in &self.parts {
            ends.extend(part.track.corners());
        }
        ends.sort_by(f64::total_cmp);
        ends.dedup();
        ends
    }
}
