//! How far a part goes before another one stops it

use super::moves::PartMove;
use super::{Motion, MotionError};
use crate::ball::{BALL_STEP, InnerBall};
use crate::error::ShapeErrorKind::{Nothing, OverBudget};
use crate::solid::Solid;
use crate::tolerance::REACH;
use crate::vector::{ORIGIN, V3};

/// How deep a part that slides along another one may go into it before that stops it, in mm. The
/// facets of round faces that touch reach into each other by about half as much
const DEEP: f64 = 0.02;

/// The radius of the ball that fits into what two parts share when they are that deep
const ENOUGH: f64 = DEEP / 2.0;

/// How far such a part moves between two looks, in mm, as long as that takes no more than so many
/// looks
const STRIDE: f64 = 0.2;
const LOOKS: usize = 720;

/// The stride at which the looks end, however many there are, in mm
const WIDEST: f64 = 100.0;

/// Parts that meet within this way were modeled in contact, in mm or degrees
const START: f64 = 1e-3;

/// A turn goes all around, in degrees
const AROUND: f64 = 360.0;

/// The names of the two parts in the motions of this file
const PART: &str = "part";
const OTHER: &str = "other";

/// What stops a part
#[derive(Clone, Debug, PartialEq)]
pub struct PlayStop {
    /// The name of the other part
    pub part: String,
    /// Where the two meet
    pub place: V3,
}

/// How far a part can go one way
#[derive(Clone, Debug, PartialEq)]
pub struct Play {
    /// In mm, or in degrees for a turn, until something stops it. Without a stop, a slide has left
    /// all others behind after this many mm, and a turn has gone all around, which is 360 degrees
    pub travel: f64,
    /// What stops it
    pub stop: Option<PlayStop>,
}

/// How far a part can slide or turn before another one stops it, or whether it comes free
///
/// `going` tells the direction by its ratio, whose size does not matter. All others stay where they
/// are, and each has a name
pub fn play_of(
    part: &Solid,
    others: &[(&str, &Solid)],
    going: PartMove,
) -> Result<Play, MotionError> {
    let ratio = going.ratio();
    let is_known = ratio.abs() > 0.0 && ratio.abs() <= REACH;
    if !is_known {
        return Err(MotionError::BadRatio);
    }
    // the drive is the travel then
    let going = going.with_ratio(if ratio < 0.0 { -1.0 } else { 1.0 });
    let pushes = others.iter().map(|&(name, other)| {
        let push = Push { part, other, going };
        (name, push.way_past(), push)
    });
    let pushes: Vec<_> = pushes.collect();
    let mut best = Play {
        travel: match going {
            PartMove::Turn { .. } => AROUND,
            PartMove::Slide { .. } => pushes.iter().fold(0.0, |far, p| f64::max(far, p.1)),
        },
        stop: None,
    };
    for (name, past, push) in pushes {
        // what is behind the part, or so far that another one stops it first, is in nobody's way
        let reach = best.travel.min(past);
        if reach.is_nan() || reach <= START {
            continue;
        }
        let named = |e| match e {
            MotionError::Unproven { value, .. } => MotionError::Unproven {
                first: PART.into(),
                second: name.into(),
                value,
            },
            e => e,
        };
        let hits = push.motion(reach)?.collisions().map_err(named)?;
        let Some(hit) = hits.first() else { continue };
        let first = if hit.value > START { hit.value } else { 0.0 };
        // a stop shows when the part is a little way into it, which can be further than the best
        // one so far
        let stop = match push.stop(first, hit.place, past) {
            Ok(stop) => stop,
            // the part never gets there
            Err(MotionError::Unproven { value, .. }) if value > best.travel => continue,
            Err(e) => return Err(named(e)),
        };
        if let Some((travel, place)) = stop
            && travel < best.travel
        {
            let part = name.into();
            best = Play {
                travel,
                stop: Some(PlayStop { part, place }),
            };
        }
    }
    Ok(best)
}

/// A part on its way, and one that may stop it
struct Push<'a> {
    part: &'a Solid,
    other: &'a Solid,
    /// By 1 mm or degree for each unit of the drive
    going: PartMove,
}

impl Push<'_> {
    /// How far a part has to slide until all of it is past the other one. A turn never is
    fn way_past(&self) -> f64 {
        let PartMove::Slide { along, ratio } = self.going else {
            return AROUND;
        };
        let way = along.vector() * ratio;
        let start = |low: f64, p: &V3| low.min(p.dot(way));
        let end = |high: f64, p: &V3| high.max(p.dot(way));
        let low = self.part.points().iter().fold(f64::INFINITY, start);
        self.other.points().iter().fold(f64::NEG_INFINITY, end) - low
    }

    fn motion(&self, to: f64) -> Result<Motion, MotionError> {
        Motion::new(0.0, to)?
            .with_part(PART, self.part.clone(), &[self.going])?
            .with_part(OTHER, self.other.clone(), &[])
    }

    /// When the part stops against the other one, which it has touched from `first` on, and where.
    /// Without a stop, it slides along
    fn stop(&self, first: f64, at: V3, past: f64) -> Result<Option<(f64, V3)>, MotionError> {
        if first == 0.0
            && let Some(b) = self.sunk_after(0.0, ENOUGH - BALL_STEP, ENOUGH)?
        {
            return Ok(Some((0.0, b.center)));
        }
        let mut looks = self.motion(past)?.looks()?;
        looks.retain(|&v| v > first);
        let Some(&next) = looks.first() else {
            return Ok(None);
        };
        // something thin may be passed before the first look
        let early = [first + (next - first) / 4.0, first + (next - first) / 2.0];
        let mut before = first;
        for value in early.into_iter().chain(looks) {
            if self
                .sunk_after(value, ENOUGH - BALL_STEP, ENOUGH)?
                .is_some()
            {
                return self.start_of(first, at, [before, value], next).map(Some);
            }
            before = value;
        }
        Ok(None)
    }

    /// When the stop began that shows between two values of the drive, and where. `next` is the
    /// first regular look after the first contact
    fn start_of(
        &self,
        first: f64,
        at: V3,
        [before, value]: [f64; 2],
        next: f64,
    ) -> Result<(f64, V3), MotionError> {
        let radius_after = |value: f64| -> Result<f64, MotionError> {
            let ball = self.sunk_after(value, 0.0, ENOUGH)?;
            Ok(ball.map_or(0.0, |b| b.radius))
        };
        let (deep, place) = self.sinks_from([before, value], ENOUGH)?;
        if deep <= next {
            // it goes on sinking in from the first contact on, and that is known exactly
            let start = radius_after(first)?;
            let halfway = radius_after((first + deep) / 2.0)?;
            if halfway - start >= 0.3 * (ENOUGH - start) {
                return Ok((first, if first > 0.0 { at } else { place }));
            }
        }
        // parts that slide along each other share a skin, which the stop adds to. How deep it is
        // grows evenly from the first contact on, for a slide and a turn alike, so a place on the
        // way there tells when that was
        let skin = radius_after(before)?;
        let middle = (skin + ENOUGH) / 2.0;
        let (half, _) = self.sinks_from([before, deep], middle)?;
        let begin = if ENOUGH - middle < 0.1 * ENOUGH {
            half
        } else {
            first.max(deep - ENOUGH * (deep - half) / (ENOUGH - middle))
        };
        Ok((begin, place))
    }

    /// When a ball of a radius fits into what the two share, between two values, and where. It does
    /// at the second one
    fn sinks_from(
        &self,
        [mut low, mut high]: [f64; 2],
        radius: f64,
    ) -> Result<(f64, V3), MotionError> {
        while high - low > START / 10.0 {
            let half = (low + high) / 2.0;
            if self.sunk_after(half, radius - BALL_STEP, radius)?.is_some() {
                high = half;
            } else {
                low = half;
            }
        }
        let ball = self.sunk_after(high, radius - BALL_STEP, radius)?;
        Ok((high, ball.map_or(ORIGIN, |b| b.center)))
    }

    /// The widest ball in what the two share after a move, if its radius is over `over`. Looks for
    /// none wider than `most`
    ///
    /// Its width is how deep they are in each other at the worst place, however much they touch
    /// elsewhere
    fn sunk_after(
        &self,
        value: f64,
        over: f64,
        most: f64,
    ) -> Result<Option<InnerBall>, MotionError> {
        let there = self.part.moved(self.going.at(value))?;
        if !there.bounds().touches(self.other.bounds()) {
            return Ok(None);
        }
        match there.intersect(self.other) {
            Ok(shared) => Ok(shared.widest_ball(over, most)),
            Err(e) => match e.kind {
                Nothing => Ok(None),
                OverBudget(_) => Err(e.into()),
                // nobody knows what they share, so this is no way that is free
                _ => Err(MotionError::Unproven {
                    first: PART.into(),
                    second: OTHER.into(),
                    value,
                }),
            },
        }
    }
}

impl Motion {
    /// The values of the drive where the two parts of a push are compared
    fn looks(&self) -> Result<Vec<f64>, MotionError> {
        let parts = [self.number(PART)?, self.number(OTHER)?];
        let facets = self.facets();
        let pair = self.together(parts, [&facets[0], &facets[1]]);
        let mut stride = STRIDE;
        loop {
            // it gives up when they are far too many
            match pair.steps(stride) {
                Ok(shares) if shares.len() <= LOOKS || stride > WIDEST => {
                    return Ok(shares.into_iter().map(|s| self.value(s)).collect());
                }
                Err(share) if stride > REACH => return Err(pair.unproven(share)),
                _ => stride *= 2.0,
            }
        }
    }
}
