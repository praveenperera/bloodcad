//! Clearance with play for parts that follow a drive

use feruscad_kernel::{self as kernel, MayTouch, MotionError};
use feruscad_units::Length;

use super::check::{DriveRange, Named, Scene, owners};
use super::envelope::{PlayEnvelope, PlayParts, PlaySources};
use super::evidence::PlayEvidence;
use super::still::{check_gap, detail, numbered, tell, unless_refused};
use crate::fault::{Fault, FaultCode, Result};
use crate::motion::{Drive, Motion};
use crate::report::{Answer, Verdict};
use crate::require::Requirement;

/// A [`Motion`] whose parts have play, from [`Motion::with_play`]
///
/// Its checks are about every place that the play allows, at every place of the drive. Those of the
/// motion itself leave play out, so it keeps them for itself
///
/// ```
/// use feruscad::{Direction, FaultCode, Motion, Point3, Pushed, ShaftClearance, Solid, mm};
///
/// # fn main() -> feruscad::Result<()> {
/// let block = |x, y| Solid::block(mm(4.0), mm(4.0), mm(4.0), Point3::new(mm(x), mm(y), mm(0.0)));
/// // a slider passes a post with 0.5 mm between them
/// let passes = Motion::new(mm(0.0), mm(20.0))?
///     .with_moving("slider", &block(0.0, 0.0)?, &[Pushed::along(Direction::X)])?
///     .with_still("post", &block(10.0, 4.5)?)?;
/// passes.check(mm(0.2))?;
///
/// let tight = ShaftClearance::radial_gap(Direction::X, mm(0.1))?;
/// passes.clone().with_play("slider", tight)?.check(mm(0.2))?;
///
/// let worn = ShaftClearance::radial_gap(Direction::X, mm(0.6))?;
/// let fault = passes.with_play("slider", worn)?.check(mm(0.2)).unwrap_err();
/// assert_eq!(fault.code, FaultCode::Collides);
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Debug)]
pub struct MotionWithPlay<D: Drive> {
    motion: Motion<D>,
    play: Vec<PlayEnvelope>,
}

impl<D: Drive> Motion<D> {
    /// The same motion with play: for one part or for several that go together, by one reason to be
    /// off or by several. Add it after all parts
    ///
    /// Only the checks of what comes out know about the play. See [`PlayFrame`](crate::PlayFrame) for
    /// whether the axis of a play goes along with the part
    pub fn with_play(
        self,
        parts: impl Into<PlayParts>,
        sources: impl Into<PlaySources>,
    ) -> Result<MotionWithPlay<D>> {
        let play = vec![PlayEnvelope::new(parts, sources)?];
        MotionWithPlay::of(self, play)
    }

    /// Asks of a design that all parts that move or have play keep this gap from each other over the
    /// whole range, wherever their play lets them go
    ///
    /// It is [`Motion::keeps_clear`] with play, and the parts of the design are found the same way. The
    /// answer holds only if it is proven for all places, as [`MotionWithPlay::check`] says
    pub fn keeps_clear_with_play(&self, gap: Length, play: &[PlayEnvelope]) -> Result<Requirement> {
        let gap = check_gap(gap)?;
        check_play(self.kernel(), play)?;
        self.asks_with_play(gap, play.to_vec())
    }
}

impl<D: Drive> MotionWithPlay<D> {
    fn of(motion: Motion<D>, play: Vec<PlayEnvelope>) -> Result<Self> {
        check_play(motion.kernel(), &play)?;
        Ok(Self { motion, play })
    }

    /// The same with play of other parts. A part has one envelope, so give it all of its sources at once
    pub fn with_play(
        self,
        parts: impl Into<PlayParts>,
        sources: impl Into<PlaySources>,
    ) -> Result<Self> {
        let Self { motion, mut play } = self;
        play.push(PlayEnvelope::new(parts, sources)?);
        Self::of(motion, play)
    }

    /// Proves that all parts that move or have play keep this gap over the whole range, wherever their
    /// play lets them go
    ///
    /// The first answer comes from a bound, as in
    /// [`Assembly::check_clearance_with_play`](crate::Assembly::check_clearance_with_play). Where that
    /// is not enough, each extreme place of the play gets a whole [`Motion`] of its own, which goes over
    /// the range without a step. So a clash is told with the place of the drive and with how the parts
    /// are off there. If all of them have room, the fault is [`FaultCode::Undecided`]
    ///
    /// Parts that may touch are checked as modeled, as in [`Motion::check`]
    pub fn check(&self, gap: Length) -> Result<PlayEvidence> {
        let found = self.evidence(gap)?;
        found.clone().into_fault(gap).map_or(Ok(found), Err)
    }

    /// What [`check`](Self::check) finds out, also where the gap does not hold or nobody can tell. Only
    /// [`PlayEvidence::Proven`] says that it holds
    pub fn evidence(&self, gap: Length) -> Result<PlayEvidence> {
        look_at::<D>(self.motion.kernel(), self.motion.ends(), gap, &self.play)
    }

    /// Asks it of a design, as [`Motion::keeps_clear_with_play`]
    pub fn keeps_clear(&self, gap: Length) -> Result<Requirement> {
        self.motion.keeps_clear_with_play(gap, &self.play)
    }
}

/// Refuses play that is about no part of the motion or tears parts apart
pub(crate) fn check_play(made: &kernel::Motion, play: &[PlayEnvelope]) -> Result<()> {
    let names: Vec<&str> = made.parts().map(|p| p.name).collect();
    owners(&names, play)?;
    check_joined(made, play)?;
    // a bearing that goes along with its parts is one place, so they have to stay together
    for own in play.iter().filter(|own| own.goes_along()) {
        let mut parts = own.parts();
        let Some(first) = parts.next() else { continue };
        for other in parts {
            let of_motion = |e: MotionError| Fault::of_motion::<Length>(e, Length::ZERO);
            if made.first_gap(first, other).map_err(of_motion)?.is_some() {
                let reason = "the parts move against each other, and yet one play that goes along with them has both";
                return Err(
                    Fault::new(FaultCode::Torn, format!("{first}, {other}"), reason).hint(
                        "give each an envelope of its own, or use `PlayFrame::World` for a play that stays in place",
                    ),
                );
            }
        }
    }
    Ok(())
}

/// Refuses joined parts of a motion that are not in the same envelope
pub(crate) fn check_joined(made: &kernel::Motion, play: &[PlayEnvelope]) -> Result<()> {
    let joined: Vec<[&str; 2]> = made
        .touching()
        .filter(|(_, may)| *may == MayTouch::Joined)
        .map(|(pair, _)| pair)
        .collect();
    super::still::check_joined(&joined, play)
}

fn look_at<D: Drive>(
    made: &kernel::Motion,
    ends: [f64; 2],
    gap: Length,
    play: &[PlayEnvelope],
) -> Result<PlayEvidence> {
    let gap = check_gap(gap)?;
    let parts: Vec<Named<'_>> = made
        .parts()
        .map(|p| (p.name, p.solid, p.track.clone()))
        .collect();
    let names: Vec<&str> = parts.iter().map(|(name, ..)| *name).collect();
    let bonds = numbered(&names, &made.touching().collect())?;
    let drive = DriveRange {
        ends,
        counted: |count| D::of_count(count).into(),
    };
    Scene::new(parts, Some(drive), bonds, play)?.evidence(gap)
}

/// The answer about a motion with play, without the parts, the range and the bonds that it is about
pub(crate) fn answer_moving<D: Drive>(
    made: &kernel::Motion,
    ends: [f64; 2],
    gap: Length,
    play: &[PlayEnvelope],
) -> Answer {
    let found = check_joined(made, play).and_then(|()| look_at::<D>(made, ends, gap, play));
    of_play(unless_refused(found).into_answer(gap), play)
}

/// The same where the press fits of a design do not go with the motion, so that nothing is looked at.
/// `own` says why
pub(crate) fn refused_moving(own: Answer, play: &[PlayEnvelope]) -> Answer {
    // what fails without a look at any place has no evidence, which is about how sure such a look is
    let evidence = (own.verdict == Verdict::NotClear).then(|| PlayEvidence::NotProven {
        reason: own.text.clone(),
    });
    of_play(Answer { evidence, ..own }, play)
}

/// An answer about a motion with what its play is
fn of_play(mut own: Answer, play: &[PlayEnvelope]) -> Answer {
    own.detail = Some(detail(true, play));
    tell(play, &mut own.assumptions);
    own
}
