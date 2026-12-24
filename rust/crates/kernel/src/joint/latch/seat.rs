//! Latches on a joint, and proofs that they open and hold

use std::sync::Arc;

use super::super::check::{gap_of, shared_volume, stop};
use super::super::shape::slide;
use super::super::size::JOINT_HOLD;
use super::super::{
    HeldBy, Joint, JointError, JointFault, JointHalf, JointTravel, Moves, motion_of,
};
use super::arm::Arm;
use super::{PASSES, ROOTED, SnapLatch};
use crate::affine::Affine;
use crate::error::ShapeError;
use crate::joint::JOINT_OPEN;
use crate::motion::Motion;
use crate::placement::Placement;
use crate::plane::Direction;
use crate::solid::Solid;
use crate::vector::V3;

/// The latches of a joint
#[derive(Clone, Debug)]
pub(in super::super) struct Latched {
    /// The first half with all arms pulled out
    pub(in super::super) pulled: Arc<Solid>,
    /// The first half without any arm
    pub(in super::super) rest: Arc<Solid>,
    pub(in super::super) latches: Vec<SeatedLatch>,
}

/// What proves that a latch works, where it is in the first half
#[derive(Clone, Debug)]
pub(in super::super) struct SeatedLatch {
    pub(super) shape: Arm,
    pub(super) place: Placement,
    pub(super) arm: Solid,
    /// Where the foot has to be in the wall
    pub(super) root: Solid,
    /// The inner end of the nose, above the lid
    pub(super) tip: V3,
    /// The way of the nose as it opens
    pub(super) out: Direction,
}

/// A latch that lets go
pub(in super::super) struct OpenLatch<'a> {
    pub(super) latched: &'a Latched,
    pub(super) travel: &'a JointTravel,
    pub(super) latch: &'a SeatedLatch,
    /// Up to where the second half opens
    pub(in super::super) value: f64,
}

impl Joint {
    /// Adds a latch to the half that stays, which keeps the other half at the end of its travel, such
    /// as a lid that is shut
    ///
    /// `place` moves the latch from where [`snap_latch`](super::snap_latch) draws it to the front
    /// wall of your box. [`check`](Self::check) then moves the second half with the arm pulled out,
    /// and proves that the arm at rest keeps it shut. The nose has to reach over it by 0.3 mm even
    /// when it has slid away as far as the joint lets it. The foot has to be on the wall, and your own
    /// parts clear of the rest of the arm. The clearance of the joint becomes that of the latch if
    /// that is smaller. The joint needs a [`travel`](Self::travel)
    pub fn with_latch(&self, latch: &SnapLatch, place: Placement) -> Result<Self, JointError> {
        let (travel, rest, mut latches) = match &self.moves {
            Moves::No => {
                return Err(JointError::BadSize {
                    name: "travel of the joint",
                });
            }
            Moves::Free { travel, .. } => (travel, &self.first, Vec::new()),
            Moves::Latched { travel, latched } => (travel, &latched.rest, latched.latches.clone()),
        };
        let proof = latch.proof.moved(place)?;
        let joined = self.join(JointHalf::First, &proof.arm)?;
        latches.push(proof);
        let pulled = self.pulled().union(&latch.pulled.moved(place.map())?)?;
        Ok(Self {
            moves: Moves::Latched {
                travel: travel.clone(),
                latched: Latched {
                    pulled: Arc::new(pulled),
                    rest: Arc::clone(rest),
                    latches,
                },
            },
            clearance: self.clearance.min(latch.spec().clearance),
            ..joined
        })
    }

    /// Proves that each arm stands on the first half with its foot, and that nothing else of that
    /// half is in its way
    pub(in super::super) fn check_arms(&self, l: &Latched) -> Result<(), JointFault> {
        // what is loose holds nothing, so only the largest body counts
        let bodies = self.first.bodies();
        let mut largest = bodies.first().unwrap_or(&self.first);
        for b in &bodies {
            if b.volume() > largest.volume() {
                largest = b;
            }
        }
        for (k, latch) in l.latches.iter().enumerate() {
            if shared_volume(&latch.root, &l.rest)? < ROOTED * latch.root.volume() {
                return Err(JointFault::ArmLoose);
            }
            // your own part may have cut some of the arm since. The rest of it has to hang together
            // with the box
            let hangs = shared_volume(&latch.arm, largest)?;
            if hangs < shared_volume(&latch.arm, &self.first)? - 1e-3 {
                return Err(JointFault::ArmLoose);
            }
            // the arms of other latches are in the way too
            let arms = l.latches.iter().enumerate();
            let arms = arms.filter(|&(m, _)| m != k).map(|(_, other)| &other.arm);
            let others: Vec<&Solid> = [&*l.rest].into_iter().chain(arms).collect();
            // the lid pushes the nose aside as it comes down, and a finger pulls behind the nose, at
            // the end of the tab or anywhere between
            for to in latch.shape.pushes() {
                latch.check_push(&others, to)?;
            }
        }
        Ok(())
    }

    /// How far the joint lets the lid slide away from the nose, on its own or together with a loose
    /// pin, up to `most`
    pub(super) fn latch_play(
        &self,
        open: (&Latched, &JointTravel),
        latch: &SeatedLatch,
        most: f64,
    ) -> Result<f64, JointFault> {
        let (l, t) = open;
        let away = |place| slide(place, latch.out.reversed(), 0.0, most);
        let slides = |against: &Arc<Solid>, part: &Solid, place| {
            let way = away(place);
            let met = stop(&motion_of(against, part, None, &way)?)?;
            Ok::<f64, JointFault>(met.unwrap_or(most))
        };
        let shut = t.at(t.to);
        let play = slides(&l.rest, &self.second, shut)?;
        let Some(e) = &self.extra else {
            return Ok(play);
        };
        let pin = Arc::new(e.solid.moved(e.place.map())?);
        let loose = match e.held_by() {
            Some(HeldBy::Shape { .. }) => slides(&l.rest, &e.solid, e.place)?,
            Some(HeldBy::Bite { .. }) | None => 0.0,
        };
        Ok(play.min(loose + slides(&pin, &self.second, shut)?))
    }

    /// Proves that the halves fit at the end of the travel with the latches at rest, and that each
    /// one stops the way back. Otherwise it gives the first latch that lets go
    pub(in super::super) fn open_latch(&self) -> Result<Option<OpenLatch<'_>>, JointFault> {
        let Moves::Latched {
            travel: t,
            latched: l,
        } = &self.moves
        else {
            return Ok(None);
        };
        let shut = t.at(t.to);
        self.check_gap(&self.second.moved(shut.map())?)?;
        for latch in &l.latches {
            // the lid may lift by the gap and a little more at the nose until it is stopped
            let under = shut.inverse().point(latch.tip);
            let (mut near, mut far) = (t.to, t.from);
            for _ in 0..60 {
                let value = (near + far) / 2.0;
                let lifts = t.at(value).point(under).distance_to(latch.tip);
                if lifts > latch.shape.spec.clearance + 0.1 {
                    far = value;
                } else {
                    near = value;
                }
            }
            let lets_go = || {
                Ok(Some(OpenLatch {
                    latched: l,
                    travel: t,
                    latch,
                    value: far,
                }))
            };
            let grip = latch.shape.spec.grip;
            let play = self.latch_play((l, t), latch, grip)?;
            if play >= grip {
                return lets_go();
            }
            // an arm that is farther out by as much meets the lid just as the lid that has slid away
            // meets the arm
            let aside = Affine::shift(latch.out.vector() * (play + JOINT_HOLD));
            let arm = latch.arm.intersect(&self.first)?.moved(aside)?;
            let back = Motion::new(t.to, far)?
                .with_part("arm", arm, &[])?
                .with_part("second", self.second.moved(t.place.map())?, &t.moves)?;
            if stop(&back)?.is_none() {
                return lets_go();
            }
        }
        Ok(None)
    }
}

impl Latched {
    /// The half that stays, with every latch at all places that a finger or the lid can push it to
    pub(in super::super) fn swept(&self) -> Result<Solid, ShapeError> {
        let mut all = Solid::clone(&self.pulled);
        for latch in &self.latches {
            all = all.union(&latch.shape.swept()?.moved(latch.place.map())?)?;
        }
        Ok(all)
    }
}

impl SeatedLatch {
    fn moved(&self, place: Placement) -> Result<Self, ShapeError> {
        let map = place.map();
        Ok(Self {
            shape: self.shape.clone(),
            place: self.place.then(place),
            arm: self.arm.moved(map)?,
            root: self.root.moved(map)?,
            tip: place.point(self.tip),
            out: place.direction(self.out),
        })
    }

    /// Proves that the arm is free at rest, and meets nothing on its way out when it is pushed at
    /// `to` mm from the wall
    fn check_push(&self, others: &[&Solid], to: f64) -> Result<(), JointFault> {
        let out = self.shape.spec.out();
        let way = self.shape.way(out, to);
        let mut share = 0.0;
        loop {
            let free = self.shape.free(share * out, to)?.moved(self.place.map())?;
            let gaps = others.iter().map(|o| gap_of(&free, o));
            let gap = gaps.fold(f64::INFINITY, f64::min);
            let least = if share == 0.0 {
                JOINT_OPEN - 1e-6
            } else {
                PASSES
            };
            if gap < least {
                return Err(JointFault::ArmBlocked { gap });
            }
            if share >= 1.0 {
                return Ok(());
            }
            // no place of the arm can cross the gap before that
            share = (share + gap / way).min(1.0);
        }
    }
}
