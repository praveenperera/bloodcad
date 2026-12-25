//! What to change on a latch that lets go

use std::fmt;
use std::sync::Arc;

use super::super::check::shared_volume;
use super::super::fault::Refusal;
use super::super::shape::boxed;
use super::super::size::{JOINT_HOLD, JOINT_SLANT};
use super::super::{Joint, JointFault, Moves, some_of};
use super::seat::OpenLatch;
use super::{LEDGE, SnapLatchSpec, snap_latch};
use crate::vector::v3;

/// What to change on a latch that lets go
///
/// A `height` or `grip` that is named here was tried: the joint then passes its whole check with the
/// latch of these sizes alone. As a text it is what to do
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LatchChange {
    /// The nose is not right above the lid. This is the `height` that fits
    Height(f64),
    /// The nose does not reach far enough over the lid. This is the `grip` that does
    Grip(f64),
    /// Neither alone is enough
    Both {
        /// The height that fits
        height: f64,
        /// The grip that reaches
        grip: f64,
    },
    /// No nose that prints is long enough
    Lid {
        /// The edge of the lid ends so far behind the front wall, in mm
        behind: f64,
        /// The joint lets it slide away by so much more, in mm
        play: f64,
        /// Both together may be this, in mm
        most: f64,
    },
    /// A cut of your own took away some of the nose. The right size can only be told once that cut is
    /// gone
    OwnCut,
    /// No size that holds was found
    NotFound,
}

impl fmt::Display for LatchChange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Height(height) => write!(
                f,
                "height to {height}, since the nose is not right above the lid"
            ),
            Self::Grip(grip) => write!(
                f,
                "grip to {grip}, since the nose has to reach farther over the lid"
            ),
            Self::Both { height, grip } => write!(f, "height to {height} and grip to {grip}"),
            Self::Lid { behind, play, most } => {
                let how = if behind > most {
                    "bring the edge of the lid forward. A smaller clearance of the joint is not \
                     enough"
                } else if behind > 0.0 {
                    "bring the edge of the lid forward, or make the clearance of the joint smaller"
                } else {
                    "make the clearance of the joint smaller"
                };
                write!(
                    f,
                    "no size of the latch. The edge of the lid is {behind} mm behind the front wall, \
                     and the joint lets it slide away by {play} mm more. Both together may be {most} \
                     mm, so {how}"
                )
            }
            Self::OwnCut => write!(
                f,
                "your own cut first, which takes away some of its nose. Then check again"
            ),
            Self::NotFound => write!(f, "not found"),
        }
    }
}

/// The next number up with two decimals, so that a named size is short and still no smaller than what
/// it stands for
fn rounded_up(x: f64) -> f64 {
    (x * 100.0 - 1e-4).ceil() / 100.0
}

fn rounded_down(x: f64) -> f64 {
    (x * 100.0).floor() / 100.0
}

fn rounded(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

impl Joint {
    /// What makes a latch hold that lets go
    pub(in super::super) fn latch_change(
        &self,
        open: &OpenLatch<'_>,
    ) -> Result<LatchChange, JointFault> {
        let (t, latch) = (open.travel, open.latch);
        let spec = latch.shape.spec;
        let there = latch.place;
        // all sizes are tried on a whole arm, so with a cut in the nose they would say nothing
        let around = boxed(
            v3(spec.nose, spec.gap + spec.grip + 1.0, latch.shape.top + 1.0),
            v3(spec.length, -spec.gap, 0.0),
        )?;
        let nose = latch.arm.intersect(&around.moved(there.map())?)?;
        if shared_volume(&nose, &self.first)? < nose.volume() - 1e-3 {
            return Ok(LatchChange::OwnCut);
        }
        // what is below the nose, seen from the latch
        let lid = self
            .second
            .moved(t.at(t.to).map())?
            .moved(there.inverse().map())?;
        let below = boxed(
            v3(spec.nose, 11.0, 2.0 * spec.height),
            v3(spec.length, -1.0, 0.0),
        )?;
        let Some(near) = some_of(lid.intersect(&below))? else {
            return Ok(LatchChange::NotFound);
        };
        let behind = near.bounds().low.y.max(0.0);
        let edge = near.intersect(&boxed(
            v3(spec.nose, LEDGE + 1.0, 2.0 * spec.height),
            v3(spec.length, behind - 1.0, 0.0),
        )?)?;
        let play = self.latch_play((open.latched, t), latch, LEDGE)?;
        let height = rounded_up(edge.bounds().high.z);
        let need = behind + play + JOINT_HOLD;
        let most = LEDGE - spec.clearance * (JOINT_SLANT - 1.0);
        // the way of the lid is only known to about 0.01 mm
        let grip = rounded_up(need + 0.02).min(rounded_down(most));
        let is_long_enough = need <= most;
        let holds = |spec| self.holds_with(open, spec);
        if (height - spec.height).abs() > 1e-6 && holds(SnapLatchSpec { height, ..spec })? {
            return Ok(LatchChange::Height(height));
        }
        if is_long_enough && grip > spec.grip {
            if holds(SnapLatchSpec { grip, ..spec })? {
                return Ok(LatchChange::Grip(grip));
            }
            if holds(SnapLatchSpec {
                height,
                grip,
                ..spec
            })? {
                return Ok(LatchChange::Both { height, grip });
            }
        }
        if is_long_enough {
            return Ok(LatchChange::NotFound);
        }
        Ok(LatchChange::Lid {
            behind: rounded(behind),
            play: rounded(play),
            most: rounded_down(most - JOINT_HOLD),
        })
    }

    /// Whether the joint passes its check with a latch of these sizes in place of all that it has
    fn holds_with(&self, open: &OpenLatch<'_>, spec: SnapLatchSpec) -> Result<bool, JointFault> {
        let trial = || -> Result<bool, Refusal> {
            let bare = Self {
                first: Arc::clone(&open.latched.rest),
                moves: Moves::Free {
                    travel: open.travel.clone(),
                    repeats: None,
                },
                ..self.clone()
            };
            let whole = bare.with_latch(&snap_latch(spec)?, open.latch.place)?;
            whole.check_moves()?;
            if whole.open_latch()?.is_some() {
                return Ok(false);
            }
            whole.check_holds()?;
            Ok(true)
        };
        match trial() {
            Ok(holds) => Ok(holds),
            Err(Refusal::Unfit) => Ok(false),
            Err(Refusal::Broken(e)) => Err(e),
        }
    }
}
