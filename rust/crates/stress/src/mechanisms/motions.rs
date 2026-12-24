//! Parts that move, made of boxes, so that where they meet follows from their sides alone

mod arms;
mod dents;
mod gaps;
mod hubs;
mod joins;
mod knobs;
mod rails;
mod sleds;
mod stacks;
mod stills;
mod swings;

use bloodcad_kernel::{
    Affine, BoxPosition, Direction, MotionError, PartMove, Play, ShapeError, Solid, V3, block, v3,
};

use super::MechanismVerdict;
use super::gears::hash_of;
use crate::dice::Dice;

pub(super) use arms::ArmCase;
pub(super) use dents::DentCase;
pub(super) use gaps::GapCase;
pub(super) use hubs::HubCase;
pub(super) use joins::JoinCase;
pub(super) use knobs::KnobCase;
pub(super) use rails::RailCase;
pub(super) use sleds::SledCase;
pub(super) use stacks::StackCase;
pub(super) use stills::StillCase;
pub(super) use swings::SwingCase;

/// What two boxes share across the way counts for sure from this width on, in mm. A part stops when
/// a ball of 0.02 mm fits into what it shares with another one
const SURE: f64 = 0.03;

/// And not at all up to this one
const NONE: f64 = 0.012;

/// A box between two corners, turned around z after that
#[derive(Clone, Copy, Debug)]
struct Bar {
    low: V3,
    high: V3,
    degrees: f64,
}

impl Bar {
    fn new(low: V3, high: V3) -> Self {
        Self {
            low,
            high,
            degrees: 0.0,
        }
    }

    fn solid(self) -> Result<Solid, ShapeError> {
        let made = block(self.high - self.low, BoxPosition::Corner(self.low))?;
        if self.degrees == 0.0 {
            Ok(made)
        } else {
            made.moved(Affine::turn_z(self.degrees))
        }
    }

    /// How much of the height both take, below zero for the gap between them
    fn shared_height(self, other: Self) -> f64 {
        self.high.z.min(other.high.z) - self.low.z.max(other.low.z)
    }
}

/// All bars as one solid in its place
fn whole(bars: &[Bar], place: Affine) -> Result<Solid, ShapeError> {
    let (first, more) = bars.split_first().expect("a part has a bar");
    more.iter()
        .try_fold(first.solid()?, |s, bar| s.union(&bar.solid()?))?
        .moved(place)
}

/// Whether two parts hold each other where they share so much
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Holds {
    Yes,
    No,
    /// So little that either answer is right
    Either,
}

impl Holds {
    fn by(shared: f64) -> Self {
        if shared >= SURE {
            Self::Yes
        } else if shared <= NONE {
            Self::No
        } else {
            Self::Either
        }
    }
}

/// Where one thing may stop the part: not before the first, and at the latest at the second
#[derive(Clone, Copy, Debug)]
struct Stop {
    from: f64,
    to: f64,
    holds: Holds,
}

/// Judges how far a part went when these are all the things in its way
fn judge_play(play: Result<Play, MotionError>, stops: &[Stop], free: f64) -> MechanismVerdict {
    let mut v = MechanismVerdict::default();
    let play = match play {
        Ok(play) => play,
        Err(e @ MotionError::Unproven { .. }) => {
            v.refused = Some(e.to_string());
            return v;
        }
        Err(e) => {
            v.faults.push(e.to_string());
            return v;
        }
    };
    // nobody gets past the first one that holds for sure
    let last = stops
        .iter()
        .filter(|s| s.holds == Holds::Yes)
        .fold(f64::INFINITY, |least, s| least.min(s.to));
    let went = play.travel;
    if play.stop.is_some() {
        let is_one = |s: &Stop| s.holds != Holds::No && went >= s.from && went <= s.to;
        v.check(went <= last && stops.iter().any(is_one), || {
            format!("it stops at {went} and not at one of {stops:?}")
        });
    } else {
        v.check(last == f64::INFINITY, || {
            format!("it goes on to {went} past one of {stops:?}")
        });
        v.check((went - free).abs() < 1e-6 * free.max(1.0), || {
            format!("it is free after {went} and not after {free}")
        });
    }
    v
}

fn play_text(play: &Result<Play, MotionError>) -> String {
    let nowhere = v3(0.0, 0.0, 0.0);
    match play {
        Ok(p) => {
            let at = p.stop.as_ref().map_or(nowhere, |s| s.place);
            let stopped = if p.stop.is_some() { "stops" } else { "free" };
            format!("{stopped} {}", hash_of([p.travel, at.x, at.y, at.z]))
        }
        Err(MotionError::Unproven { value, .. }) => format!("unproven {}", hash_of([*value])),
        Err(e) => format!("refused {e}"),
    }
}

impl Dice {
    /// A box somewhere on or over the floor, with a side of its own along the way
    fn upright(&mut self, high: f64) -> (f64, f64) {
        let stands = self.one_in(2);
        let (top, low, tall) = (
            self.between(0.1, high + 8.0),
            self.between(0.1, high + 6.0),
            self.between(0.2, 6.0),
        );
        if stands {
            (-1.0, top)
        } else {
            (low, low + tall)
        }
    }
}

fn way(place: Affine, along: V3) -> Direction {
    Direction::new(place.vector(along)).expect("a turned axis has a length")
}

fn slide(along: Direction, ratio: f64) -> PartMove {
    PartMove::Slide { along, ratio }
}
