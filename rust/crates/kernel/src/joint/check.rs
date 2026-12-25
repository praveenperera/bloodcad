//! Proves that the halves of a joint go together, move and hold

use std::sync::Arc;

use super::latch::Latched;
use super::shape::slide;
use super::size::JOINT_BITTEN;
use super::spring::{PASSING, RESTING};
use super::swing::{JointSwing, SwingGap, SwingNear};
use super::{
    Gives, HeldBy, Joint, JointExtra, JointFault, JointHalf, JointTravel, Kept, Moves, motion_of,
    some_of,
};
use crate::error::ShapeError;
use crate::motion::{Approach, Motion, MotionError, MotionReport, PartMove};
use crate::placement::Placement;
use crate::solid::Solid;
use crate::vector::V3;

/// How closely a movement is looked at that only has to be stopped, in mm
const LOOK: f64 = 0.01;

/// Rounding may take a little off a clearance, in mm
const ROUNDING: f64 = 1e-6;

impl Joint {
    /// Proves that the halves go together, move through their range with their clearance, and hold
    /// each other
    ///
    /// Halves that bend, stretch or melt on the way in only have to pass. While the second half
    /// moves, the arm of a latch is out and may be anywhere on its way, and it is at rest in the
    /// end
    pub fn check(&self) -> Result<(), JointFault> {
        self.check_moves()?;
        if let Some(open) = self.open_latch()? {
            return Err(JointFault::Unlatched {
                value: open.value,
                place: open.latch.tip,
                change: self.latch_change(&open)?,
            });
        }
        self.check_holds()
    }

    /// All of `check` but whether latches and holds stop the second half
    pub(super) fn check_moves(&self) -> Result<(), JointFault> {
        if let Moves::Latched { latched, .. } = &self.moves {
            self.check_arms(latched)?;
        }
        for half in [JointHalf::First, JointHalf::Second] {
            if self.half(half).bodies()?.len() > 1 {
                return Err(JointFault::InPieces { half });
            }
        }
        for (step, t) in self.way_in.iter().enumerate() {
            // the third part goes in last
            let (m, least) = match self.gives.forced() {
                Some(f) => (motion_of(&f.first, &f.second, None, t)?, 0.0),
                // a finger holds a latch out of the way
                None => (
                    motion_of(self.pulled(), &self.second, None, t)?,
                    self.clearance,
                ),
            };
            if let Some(near) = first_fault(&m, least)? {
                return Err(blocked(step, &near));
            }
        }
        if let Some(e) = &self.extra
            && let Some(t) = &e.way_in
        {
            self.check_extra(e, t, self.way_in.len())?;
        }
        self.check_spring()?;
        let jam = |first: &Arc<Solid>, travel: &JointTravel| {
            let m = motion_of(first, &self.second, self.extra.as_ref(), travel)?;
            match first_fault(&m, self.clearance)? {
                Some(near) => Err(JointFault::Jams {
                    value: near.value,
                    gap: near.gap,
                    place: near.place,
                }),
                None => Ok(()),
            }
        };
        match (&self.moves, &self.gives) {
            (Moves::Free { travel, repeats }, _) => {
                let to = repeats.map_or(travel.to, |r| travel.from + r);
                jam(&self.first, &travel.clone().with_range(travel.from, to))
            }
            (Moves::Swings(swing), _) => self.check_swing(swing),
            // nobody knows how far out an arm is while the lid moves: the lid pushes it, and a
            // finger may let go
            (Moves::Latched { travel, latched }, _) => jam(&Arc::new(latched.swept()?), travel),
            (Moves::No, Gives::Melts(_)) => Ok(()),
            // the way in only shows forced halves in their bent shape
            (Moves::No, Gives::Nothing | Gives::Springs { .. }) => {
                self.check_gap(&self.second.moved(self.place.map())?)
            }
        }
    }

    /// Proves that every lean to every side with every turn keeps the clearance
    fn check_swing(&self, swing: &JointSwing) -> Result<(), JointFault> {
        // what is inside of the other half there has no surface near it, and stays inside
        self.check_gap(&self.second.moved(swing.place.map())?)?;
        let least = self.clearance - ROUNDING;
        match swing.nearest_below(&self.first, &self.second, least)? {
            SwingGap::Clear => Ok(()),
            SwingGap::Below(SwingNear { gap, place, at }) => {
                Err(JointFault::SwingJams { at, gap, place })
            }
            SwingGap::Unknown(at) => Err(JointFault::SwingUnclear { at }),
        }
    }

    /// Proves that what springs aside on the way in finds the room for that
    ///
    /// The way in is proven for the halves where they are most bent. So a spring has to get there
    /// before the halves meet, and back once they are together, and your own parts may be between
    fn check_spring(&self) -> Result<(), JointFault> {
        let Gives::Springs { spring, .. } = &self.gives else {
            return Ok(());
        };
        let (own, others) = match spring.half {
            JointHalf::First => (&self.own.first, &self.own.second),
            JointHalf::Second => (&self.own.second, &self.own.first),
        };
        // a spring of the second half is looked at where that prints
        let seen = |e: JointFault, place: Placement| match (e, spring.half) {
            (JointFault::SpringBlocked { gap, place: there }, JointHalf::Second) => {
                let place = place.point(there);
                JointFault::SpringBlocked { gap, place }
            }
            (e, _) => e,
        };
        if !own.is_empty() {
            let own: Vec<&Solid> = own.iter().map(|s| &**s).collect();
            let found = spring.shape.check_room(&own, RESTING);
            found.map_err(|e| seen(e, self.place))?;
        }
        let start = self.way_in.first().map(|t| t.at(t.from));
        for place in start.into_iter().chain([self.place]) {
            let there = match spring.half {
                JointHalf::First => place,
                JointHalf::Second => place.inverse(),
            };
            let others: Vec<Solid> = others
                .iter()
                .map(|s| s.moved(there.map()))
                .collect::<Result<_, _>>()?;
            let others: Vec<&Solid> = others.iter().collect();
            if !others.is_empty() {
                let found = spring.shape.check_room(&others, PASSING);
                found.map_err(|e| seen(e, place))?;
            }
        }
        Ok(())
    }

    /// Fails if a part comes closer to the first half than the clearance
    pub(super) fn check_gap(&self, part: &Solid) -> Result<(), JointFault> {
        let gap = gap_of(&self.first, part)?;
        if gap < self.clearance - ROUNDING {
            Err(JointFault::Tight {
                gap,
                place: between(&self.first, part)?,
            })
        } else {
            Ok(())
        }
    }

    pub(super) fn check_holds(&self) -> Result<(), JointFault> {
        for (hold, h) in self.holds.iter().enumerate() {
            let pull = slide(self.place, h.along, 0.0, h.play);
            if stop(&self.motion(&pull)?)?.is_none() {
                return Err(JointFault::Slips { hold });
            }
        }
        Ok(())
    }

    /// Proves that the third part goes in last, that it cannot leave the way it came or go on
    /// through, and that both halves close around it
    ///
    /// A loose pin may turn with either half. It is round but for the flat side that it prints on, and
    /// that side is open over less than 180 degrees. The second half goes around by 180, so it has met
    /// the round side of a pin that stands still wherever it could catch on one that turns
    fn check_extra(&self, e: &JointExtra, t: &JointTravel, step: usize) -> Result<(), JointFault> {
        let other = self.second.moved(self.place.map())?;
        let open;
        let first = match e.held_by() {
            Some(HeldBy::Bite { room, .. }) => {
                open = Arc::new(self.first.cut(room)?);
                &open
            }
            Some(HeldBy::Shape { .. }) | None => &self.first,
        };
        let m = motion_of(first, e.on_way(), None, t)?.with_part("other", other.clone(), &[])?;
        if let Some(near) = first_fault(&m, self.clearance)? {
            return Err(blocked(step, &near));
        }
        let Kept::Held(held) = &e.kept else {
            return Ok(());
        };
        match &held.by {
            HeldBy::Shape { .. } => {
                self.check_gap(&e.solid.moved(e.place.map())?)?;
                let ways = t.moves.iter().filter_map(|m| match m {
                    PartMove::Slide { along, .. } => Some(*along),
                    PartMove::Turn { .. } => None,
                });
                for d in ways.flat_map(|along| [along, along.reversed()]) {
                    let pull = slide(e.place, d, 0.0, 2.0 * self.clearance + 0.1);
                    if stop(&motion_of(&self.first, &e.solid, None, &pull)?)?.is_none() {
                        return Err(JointFault::FallsOut);
                    }
                }
            }
            HeldBy::Bite { grip, core, .. } => {
                // it only makes room for its thread, and does not drill a hole that your own part
                // has closed
                if gap_of(&self.first, core)? == 0.0 {
                    return Err(JointFault::Blocked {
                        step,
                        gap: 0.0,
                        place: between(&self.first, core)?,
                    });
                }
                if shared_volume(&self.first, grip)? < JOINT_BITTEN * grip.volume() {
                    return Err(JointFault::FallsOut);
                }
            }
        }
        let around = &held.around;
        if around.closes(&self.first, JointHalf::First)?
            && around.closes(&other, JointHalf::Second)?
        {
            Ok(())
        } else {
            Err(JointFault::FallsOut)
        }
    }

    /// The half that stays, with every latch held open as by a finger. Without a latch, it is the
    /// same as [`first`](Self::first)
    pub fn pulled(&self) -> &Arc<Solid> {
        match &self.moves {
            Moves::Latched {
                latched: Latched { pulled, .. },
                ..
            } => pulled,
            Moves::No | Moves::Free { .. } | Moves::Swings(_) => &self.first,
        }
    }
}

/// Where parts meet or come closest, if that is closer than the clearance
fn first_fault(m: &Motion, clearance: f64) -> Result<Option<Approach>, MotionError> {
    let least = (clearance - ROUNDING).max(0.0);
    Ok(match m.closest((clearance / 10.0).max(LOOK), least)? {
        MotionReport::Collides(a) => Some(a),
        MotionReport::Clear { closest } => closest,
    })
}

/// Where the drive is when a part is stopped by another one
pub(super) fn stop(m: &Motion) -> Result<Option<f64>, MotionError> {
    Ok(match m.check(LOOK)? {
        MotionReport::Collides(a) => Some(a.value),
        MotionReport::Clear { .. } => None,
    })
}

/// What two solids share, in mm³
pub(super) fn shared_volume(a: &Solid, b: &Solid) -> Result<f64, ShapeError> {
    Ok(some_of(a.intersect(b))?.map_or(0.0, |both| both.volume()))
}

/// The middle between the nearest places of two solids
pub(super) fn between(a: &Solid, b: &Solid) -> Result<V3, ShapeError> {
    let near = a.closest_points(b)?;
    Ok(near.first + (near.second - near.first) * 0.5)
}

fn blocked(step: usize, near: &Approach) -> JointFault {
    JointFault::Blocked {
        step,
        gap: near.gap,
        place: near.place,
    }
}

/// The distance of two solids, 0 if they meet
pub(super) fn gap_of(a: &Solid, b: &Solid) -> Result<f64, ShapeError> {
    Ok(a.gap_to(b)?.unwrap_or(0.0))
}
