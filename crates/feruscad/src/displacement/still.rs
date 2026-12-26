//! Clearance with play for parts that stand still, in an assembly and as a requirement of a design

use std::sync::Arc;

use feruscad_kernel::{self as kernel, MayTouch, PartTrack, REACH};
use feruscad_units::Length;

use super::check::{Named, Scene, owners};
use super::envelope::PlayEnvelope;
use super::evidence::PlayEvidence;
use crate::assembly::Assembly;
use crate::digest::{Digested, Digester};
use crate::fault::{Fault, FaultCode, Result};
use crate::name::Name;
use crate::part::Part;
use crate::report::{Answer, AnswerKey, Detail, Subject};
use crate::require::{PartFit, Requirement};

/// A clearance with play that a design has to hold
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StillRule {
    parts: Vec<Name>,
    gap: Length,
    touching: Vec<[String; 2]>,
    play: Vec<PlayEnvelope>,
}

impl Assembly {
    /// Proves that all parts keep a distance from each other wherever their play lets them go
    ///
    /// The first answer comes from a bound: the gap as modeled, less the most that the play of both
    /// parts moves any point of them, and less what facets leave out of round shapes. Where that is
    /// enough, the gap is proven for every place between the limits of the play. Where it is not, the
    /// extreme places are looked at. One with too little room is a fault that says how the parts are
    /// off there, and if all of them have room the fault is [`FaultCode::Undecided`], as nobody looked
    /// between them. [`play_evidence`](Self::play_evidence) tells these apart without a fault
    ///
    /// The pairs in `touching` may touch, such as a shaft in its bearing. They are compared where they
    /// are modeled, and may not share material there. What play does between them is not looked at, as
    /// it is what lets them touch
    ///
    /// ```
    /// use feruscad::{Assembly, BearingPlay, Direction, Part, PlayEnvelope, Point3, Solid, mm};
    ///
    /// # fn main() -> feruscad::Result<()> {
    /// let block = |x| Solid::block(mm(10.0), mm(10.0), mm(10.0), Point3::new(mm(x), mm(0.0), mm(0.0)));
    /// let both = Assembly::group("device")?
    ///     .with(Assembly::of(&Part::new("frame", &block(0.0)?)?)?)?
    ///     .with(Assembly::of(&Part::new("slide", &block(10.4)?)?)?)?;
    ///
    /// let loose = PlayEnvelope::new("slide", BearingPlay::new(Direction::Z, mm(0.1))?)?;
    /// both.check_clearance_with_play(mm(0.25), &[], &[loose])?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn check_clearance_with_play(
        &self,
        gap: Length,
        touching: &[[&str; 2]],
        play: &[PlayEnvelope],
    ) -> Result<PlayEvidence> {
        let found = self.play_evidence(gap, touching, play)?;
        found.clone().into_fault(gap).map_or(Ok(found), Err)
    }

    /// What [`check_clearance_with_play`](Self::check_clearance_with_play) finds out, also where the
    /// gap does not hold or nobody can tell. Only [`PlayEvidence::Proven`] says that it holds
    pub fn play_evidence(
        &self,
        gap: Length,
        touching: &[[&str; 2]],
        play: &[PlayEnvelope],
    ) -> Result<PlayEvidence> {
        let placed = self.placed()?;
        let parts: Vec<(&str, &Arc<kernel::Solid>)> = placed
            .iter()
            .map(|(name, s)| (name.as_str(), &s.0))
            .collect();
        look_at(&parts, gap, &bonds_of(touching, MayTouch::UpTo(0.0)), play)
    }
}

type Bonds<'a> = Vec<([&'a str; 2], MayTouch)>;

fn bonds_of<'a>(pairs: &[[&'a str; 2]], may: MayTouch) -> Bonds<'a> {
    pairs.iter().map(|&pair| (pair, may)).collect()
}

fn look_at(
    parts: &[(&str, &Arc<kernel::Solid>)],
    gap: Length,
    bonds: &Bonds<'_>,
    play: &[PlayEnvelope],
) -> Result<PlayEvidence> {
    let gap = check_gap(gap)?;
    let names: Vec<&str> = parts.iter().map(|(name, _)| *name).collect();
    let bonds = numbered(&names, bonds)?;
    let still = |&(name, solid)| -> Named<'_> { (name, solid, PartTrack::Moves(Vec::new())) };
    Scene::new(parts.iter().map(still).collect(), None, bonds, play)?.evidence(gap)
}

/// Refuses a gap that is none, and gives a zero below zero as zero, since both are the same wish
pub(super) fn check_gap(gap: Length) -> Result<Length> {
    if (0.0..=REACH).contains(&gap.in_mm()) {
        return Ok(gap + Length::ZERO);
    }
    let reason = "a clearance is 0 mm or more, and in reach";
    Err(Fault::new(FaultCode::OutOfRange, "clearance", reason).measured(gap, Length::ZERO))
}

/// The pairs by the numbers of their parts
pub(super) fn numbered(names: &[&str], bonds: &Bonds<'_>) -> Result<Vec<([usize; 2], MayTouch)>> {
    let number = |name: &str| {
        names.iter().position(|n| *n == name).ok_or_else(|| {
            let reason = "a pair that may touch names a part that is not there";
            Fault::new(FaultCode::UnknownPart, format!("part {name}"), reason)
                .hint(format!("the parts are {}", names.join(", ")))
        })
    };
    bonds
        .iter()
        .map(|&([a, b], may)| Ok(([number(a)?, number(b)?], may)))
        .collect()
}

/// Refuses parts that hold together and are not in the same envelope, since play would tear them apart
pub(super) fn check_joined(pairs: &[[&str; 2]], play: &[PlayEnvelope]) -> Result<()> {
    let owner = |name: &str| play.iter().position(|p| p.holds(name));
    match pairs.iter().find(|[a, b]| owner(a) != owner(b)) {
        None => Ok(()),
        Some([a, b]) => {
            let reason = "the parts hold together, and yet play lets only one of them go, or each its own way";
            Err(Fault::new(FaultCode::Torn, format!("{a}, {b}"), reason)
                .hint("name both in the same envelope"))
        }
    }
}

impl Requirement {
    /// Asks of a design that parts keep a distance from each other wherever their play lets them go,
    /// as [`Assembly::check_clearance_with_play`] proves it
    ///
    /// The parts are compared where the finished object has them. Two that a
    /// [`press`](PartFit::press) fit of the design holds together are not compared, and belong into the
    /// same envelope. The answer holds only if it is proven. A pose without enough room fails it, and
    /// if nobody can tell the answer is not clear
    ///
    /// ```
    /// use feruscad::{BearingPlay, Direction, Part, PlayEnvelope, Point3, Requirement, Solid, mm};
    ///
    /// # fn main() -> feruscad::Result<()> {
    /// let block = |x| Solid::block(mm(10.0), mm(10.0), mm(10.0), Point3::new(mm(x), mm(0.0), mm(0.0)));
    /// let (frame, slide) = (Part::new("frame", &block(0.0)?)?, Part::new("slide", &block(10.4)?)?);
    /// let loose = PlayEnvelope::new(&slide, BearingPlay::new(Direction::Z, mm(0.1))?)?;
    /// let rule = Requirement::clearance_with_play(&[&frame, &slide], mm(0.2), &[], &[loose])?;
    /// # let _ = rule;
    /// # Ok(())
    /// # }
    /// ```
    pub fn clearance_with_play(
        parts: &[&Part],
        gap: Length,
        touching: &[[&str; 2]],
        play: &[PlayEnvelope],
    ) -> Result<Self> {
        let gap = check_gap(gap)?;
        if parts.len() < 2 {
            let reason = "a clearance is between two parts at least";
            return Err(Fault::new(FaultCode::BadCount, "clearance", reason));
        }
        let names: Vec<&str> = parts.iter().map(|p| p.name().as_str()).collect();
        for (i, name) in names.iter().enumerate() {
            if names[..i].contains(name) {
                let reason = "the clearance names this part twice";
                let subject = format!("part {name}");
                return Err(Fault::new(FaultCode::NameTaken, subject, reason));
            }
        }
        numbered(&names, &bonds_of(touching, MayTouch::UpTo(0.0)))?;
        owners(&names, play)?;
        Ok(Self::of_still(StillRule {
            parts: parts.iter().map(|p| p.name().clone()).collect(),
            gap,
            touching: touching.iter().map(|p| p.map(str::to_owned)).collect(),
            play: play.to_vec(),
        }))
    }
}

impl StillRule {
    pub(crate) fn names(&self) -> &[Name] {
        &self.parts
    }

    /// The pairs of its parts that the design presses together
    fn pressed<'a>(&self, fits: &'a [PartFit]) -> Vec<[&'a str; 2]> {
        fits.iter()
            .filter(|fit| fit.is_press())
            .map(PartFit::parts)
            .filter(|pair| pair[0] != pair[1] && pair.iter().all(|name| self.parts.contains(name)))
            .map(|pair| pair.map(Name::as_str))
            .collect()
    }

    /// Refuses play between parts that the design presses together
    pub(crate) fn check_fits(&self, fits: &[PartFit]) -> Result<()> {
        check_joined(&self.pressed(fits), &self.play)
    }

    /// What tells it from others about the same parts
    pub(crate) fn key(&self) -> AnswerKey {
        AnswerKey {
            subject: Subject::PlayClearance,
            parts: self.parts.clone(),
            detail: Some(detail(false, &self.play)),
        }
    }

    /// The answer for the parts of a design, which has all of them
    pub(crate) fn answer(&self, parts: &[Part], fits: &[PartFit]) -> Answer {
        let pressed = self.pressed(fits);
        let touching: Vec<[&str; 2]> = self
            .touching
            .iter()
            .map(|pair| pair.each_ref().map(String::as_str))
            .collect();
        let found = || -> Result<PlayEvidence> {
            let own = parts.iter().filter(|p| self.parts.contains(p.name()));
            let placed = own
                .map(|p| Ok((p.name().as_str(), p.placed_whole()?)))
                .collect::<Result<Vec<_>>>()?;
            let placed: Vec<_> = placed.iter().map(|(name, solid)| (*name, solid)).collect();
            // the first bond of a pair counts, and a press fit says more than that both may touch
            let mut bonds = bonds_of(&pressed, MayTouch::Joined);
            bonds.extend(bonds_of(&touching, MayTouch::UpTo(0.0)));
            look_at(&placed, self.gap, &bonds, &self.play)
        };
        let mut answer = self
            .key()
            .apply(unless_refused(found()).into_answer(self.gap));
        for [a, b] in &pressed {
            let text = format!("{a} and {b} hold together, and are not compared");
            answer.assumptions.push(text);
        }
        for [a, b] in touching.iter().filter(|pair| !is_in(&pressed, pair)) {
            answer.assumptions.push(may_touch_text(a, b));
        }
        tell(&self.play, &mut answer.assumptions);
        answer
    }
}

fn is_in(pairs: &[[&str; 2]], [a, b]: &[&str; 2]) -> bool {
    pairs.iter().any(|p| p == &[*a, *b] || p == &[*b, *a])
}

/// A check that could not go to its end has proven nothing
pub(super) fn unless_refused(found: Result<PlayEvidence>) -> PlayEvidence {
    found.unwrap_or_else(|fault| PlayEvidence::NotProven {
        reason: fault.reason.clone(),
    })
}

fn may_touch_text(a: &str, b: &str) -> String {
    format!("{a} and {b} may touch, so they are only compared where they are modeled")
}

/// What the play is, which nobody measured here
pub(super) fn tell(play: &[PlayEnvelope], assumptions: &mut Vec<String>) {
    let limits = play
        .iter()
        .map(|own| format!("the play has these limits. {own}"));
    assumptions.extend(limits);
    assumptions.push("parts are rigid, and what bends is in the limits of a load".into());
}

pub(crate) fn detail(is_moving: bool, play: &[PlayEnvelope]) -> Detail {
    let loose = play.iter().flat_map(PlayEnvelope::parts);
    Detail::Loose {
        parts: loose.map(str::to_owned).collect(),
        is_moving,
    }
}

impl Digested for StillRule {
    fn digest_into(&self, d: &mut Digester) {
        let Self {
            parts,
            gap,
            touching,
            play,
        } = self;
        d.all(&[parts, gap, touching, play]);
    }
}
