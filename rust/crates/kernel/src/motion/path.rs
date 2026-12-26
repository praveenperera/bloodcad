//! The way of a part that moves unevenly

use std::f64::consts::PI;

use super::MotionError;
use super::moves::{PartMove, map_of};
use crate::affine::Affine;
use crate::bounds::Bounds;
use crate::placement::Placement;
use crate::plane::{Axis, Direction};
use crate::tolerance::REACH;
use crate::trig::atan2;
use crate::vector::{V3, v3};

/// How far a path may be off between the places that it is made of, in mm
const OFF: f64 = 0.004;

/// A path starts from this many pieces. An odd number, so that a path that repeats does not look
/// the same at each end
const PIECES: u32 = 37;

/// How often a piece is cut in half before the path counts as a jump
const CUTS: u32 = 12;

/// The most that one piece turns, in degrees
const MOST_TURN: f64 = 30.0;

/// Shares of a piece at which it is compared with the path. They have no common step
const LOOKS: [f64; 3] = [0.5, 0.21, 0.83];

/// The whole path is compared at the ends of this many even steps too, or a short bump between the
/// places of the first pieces stays unseen. Whatever takes 1/1000 of the range has four of them, and
/// a prime number keeps them off the places of a path that repeats
const STEPS: u32 = 4001;

/// Where a part is at a share of the range
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Key {
    pub(super) share: f64,
    pub(super) place: Affine,
}

/// A part of a path, which a turn and a slide at an even speed describe. They count from the place
/// at its start
pub(super) struct Piece {
    pub(super) low: f64,
    pub(super) start: Affine,
    degrees: f64,
    pub(super) moves: Vec<PartMove>,
}

/// The way of a part that no even turn or slide describes, such as a connecting rod or the slider
/// that it drives
#[derive(Clone, Debug)]
pub struct PartPath {
    pub(super) from: f64,
    pub(super) to: f64,
    middle: V3,
    pub(super) keys: Vec<Key>,
}

/// The ends of the range of a drive
#[derive(Clone, Copy)]
struct Range {
    from: f64,
    to: f64,
    /// The even steps at which a path is compared
    steps: u32,
}

impl Range {
    fn value(self, share: f64) -> f64 {
        self.from + (self.to - self.from) * share
    }

    fn key(self, share: f64, place: &impl Fn(f64) -> Affine) -> Result<Key, MotionError> {
        let value = self.value(share);
        let place = Placement::new(place(value)).map_err(|_| MotionError::BadPath { value })?;
        Ok(Key {
            share,
            place: place.map(),
        })
    }

    /// Whether a piece is where the path is, at a few places of its own and at all of the even
    /// steps in it
    fn is_even(
        self,
        [start, end]: [Key; 2],
        middle: V3,
        size: Bounds,
        place: &impl Fn(f64) -> Affine,
    ) -> Result<bool, MotionError> {
        let piece = self.piece(start, end, middle);
        if piece.degrees > MOST_TURN {
            return Ok(false);
        }
        let own = LOOKS.map(|part| start.share + (end.share - start.share) * part);
        let steps = f64::from(self.steps);
        let next = (start.share * steps).floor() + 1.0;
        let even = (0..self.steps)
            .map(|k| (next + f64::from(k)) / steps)
            .take_while(|&share| share < end.share);
        for share in own.into_iter().chain(even) {
            let there = self.key(share, place)?.place;
            let here = piece.at(self.value(share), self.value(start.share));
            if most_apart(here, there, size) > OFF {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// The even turn and slide from one place to the next
    fn piece(self, start: Key, end: Key, middle: V3) -> Piece {
        let span = (self.to - self.from) * (end.share - start.share);
        let back = Placement::of_rigid(start.place).inverse().map();
        let turn = back.then(end.place);
        let mut moves = Vec::new();
        // how much each axis leaves the other two gives the axis of the turn
        let spin = v3(
            turn.y.z - turn.z.y,
            turn.z.x - turn.x.z,
            turn.x.y - turn.y.x,
        );
        let degrees = atan2(spin.len(), turn.x.x + turn.y.y + turn.z.z - 1.0) * 180.0 / PI;
        let center = start.place.point(middle);
        if spin.len() > 0.0 {
            moves.push(PartMove::Turn {
                around: Axis {
                    through: center,
                    direction: Direction::of_unit(spin.unit()),
                },
                ratio: degrees / span,
            });
        }
        let along = end.place.point(middle) - center;
        if along.len() > 0.0 {
            moves.push(PartMove::Slide {
                along: Direction::of_unit(along.unit()),
                ratio: along.len() / span,
            });
        }
        Piece {
            low: start.share,
            start: start.place,
            degrees,
            moves,
        }
    }
}

impl PartPath {
    /// Follows a part while the drive goes from one value to another
    ///
    /// `place` takes the part from where it is modeled to where it is at a value of the drive.
    /// `size` holds the part as it is modeled, for which its [`Solid::bounds`](crate::Solid::bounds)
    /// are right. The path is made of short pieces that turn and slide evenly. It is compared with
    /// `place` at 4,000 even steps of the range and at three places of each piece, and is right to
    /// within 0.004 mm there for all of `size`. A jump is refused
    ///
    /// A function can only be looked at. What is proven about a motion is proven for the path as it
    /// was looked at, so a bump that is shorter than 1/1000 of the range may stay unseen. Give such
    /// a stretch a motion of its own over a shorter range
    pub fn new(
        from: f64,
        to: f64,
        size: Bounds,
        place: impl Fn(f64) -> Affine,
    ) -> Result<Self, MotionError> {
        Self::looked_at(1, from, to, size, place)
    }

    /// The same with so many times as many pieces and places at which it is compared, such as one for
    /// each turn of a crank
    pub(crate) fn looked_at(
        times: u32,
        from: f64,
        to: f64,
        size: Bounds,
        place: impl Fn(f64) -> Affine,
    ) -> Result<Self, MotionError> {
        let is_range = from.abs() <= REACH && to.abs() <= REACH && from != to;
        if !is_range {
            return Err(MotionError::BadRange);
        }
        let range = Range {
            from,
            to,
            steps: STEPS * times,
        };
        let middle = size.center();
        let mut start = range.key(0.0, &place)?;
        let mut keys = vec![start];
        // the pieces that are left, the first one last
        let pieces = PIECES * times;
        let mut left = (0..pieces)
            .map(|k| {
                let share = f64::from(pieces - k) / f64::from(pieces);
                Ok((range.key(share, &place)?, 0))
            })
            .collect::<Result<Vec<(Key, u32)>, MotionError>>()?;
        while let Some((end, cuts)) = left.pop() {
            if range.is_even([start, end], middle, size, &place)? {
                keys.push(end);
                start = end;
                continue;
            }
            if cuts == CUTS {
                return Err(MotionError::BadPath {
                    value: range.value(start.share),
                });
            }
            left.push((end, cuts + 1));
            let half = (start.share + end.share) / 2.0;
            left.push((range.key(half, &place)?, cuts + 1));
        }
        Ok(Self {
            from,
            to,
            middle,
            keys,
        })
    }

    /// Where the part is when the drive is at `value`. Before and after the path, it stays at the
    /// end
    pub fn placement_at(&self, value: f64) -> Placement {
        let share = ((value - self.from) / (self.to - self.from)).clamp(0.0, 1.0);
        Placement::of_rigid(self.at(share))
    }

    /// Where the part is at the ends of the pieces, by the value of the drive
    pub fn places(&self) -> impl Iterator<Item = (f64, Placement)> {
        let place = |key: &Key| {
            (
                self.range().value(key.share),
                Placement::of_rigid(key.place),
            )
        };
        self.keys.iter().map(place)
    }

    /// The same path for a part that something else moves afterwards, such as the play of the bearing
    /// that carries it. It is as right as this one, as nothing is looked at again
    #[must_use]
    pub fn then(&self, next: Placement) -> Self {
        let carried = |key: &Key| Key {
            share: key.share,
            place: key.place.then(next.map()),
        };
        Self {
            from: self.from,
            to: self.to,
            middle: self.middle,
            keys: self.keys.iter().map(carried).collect(),
        }
    }

    /// The place in the modeled part that goes straight in each piece, while the part turns
    /// around it
    pub fn middle(&self) -> V3 {
        self.middle
    }

    fn range(&self) -> Range {
        Range {
            from: self.from,
            to: self.to,
            steps: STEPS,
        }
    }

    /// The piece of the path at a share of the range
    pub(super) fn piece(&self, share: f64) -> Piece {
        // the last key is the end of a piece and no start
        let starts = &self.keys[1..self.keys.len() - 1];
        let i = starts.partition_point(|k| k.share <= share);
        let range = self.range();
        range.piece(self.keys[i], self.keys[i + 1], self.middle)
    }

    /// Where the part is at a share of the range
    pub(super) fn at(&self, share: f64) -> Affine {
        let piece = self.piece(share);
        let range = self.range();
        piece.at(range.value(share), range.value(piece.low))
    }
}

impl Piece {
    fn at(&self, value: f64, since: f64) -> Affine {
        self.start.then(map_of(&self.moves, value - since))
    }
}

/// The largest distance between two places of the corners of a box
fn most_apart(a: Affine, b: Affine, size: Bounds) -> f64 {
    size.corners()
        .into_iter()
        .fold(0.0f64, |far, p| far.max((a.point(p) - b.point(p)).len()))
}
