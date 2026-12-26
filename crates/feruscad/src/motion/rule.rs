//! A motion as something that a design has to hold

use std::fmt;
use std::sync::Arc;

use feruscad_kernel::{
    self as kernel, Direction as Way, MayTouch, MotionError, MotionReport, PartMove, PartTrack,
    ShapeErrorKind,
};
use feruscad_units::{Angle, Length, Volume};
use kernel::motion_certificate::{Options, Outcome, Unsupported};

use super::{Drive, Motion, rough};
use crate::digest::{Digest, Digested, Digester};
use crate::displacement::{PlayEnvelope, answer_moving, check_joined, refused_moving};
use crate::fault::{Fault, FaultCode, FaultPlace, Result};
use crate::group::{RigidGroup, pairs_of};
use crate::name::Name;
use crate::part::Part;
use crate::place::Direction;
use crate::point::Point3;
use crate::report::{Answer, AnswerKey, Basis, Detail, Limits, Subject, Verdict};
use crate::require::{PartFit, Requirement};
use crate::solid::Solid;
use crate::text::tidy;

/// The smallest gap is told to within this, in mm
const TOLD: f64 = 0.01;

/// A motion with either drive
#[derive(Clone)]
pub enum AnyMotion {
    Turns(Motion<Angle>),
    Slides(Motion<Length>),
}

/// A part that has another shape in a motion than in the files
#[derive(Clone, Debug)]
pub(super) struct Bent {
    name: String,
    /// The shape that it has in the design, at its placement
    placed: Arc<kernel::Solid>,
}

/// How much the volume of what bends may change, as a share. A model of a bent beam is not exact
const BENT_VOLUME: f64 = 0.05;

/// What has to hold over the whole range
#[derive(Clone, Debug, PartialEq)]
enum Asked {
    KeepsClear {
        gap: Length,
    },
    /// The same wherever the play of the parts lets them go
    KeepsClearWithPlay {
        gap: Length,
        play: Vec<PlayEnvelope>,
    },
    StaysDown {
        held: Vec<String>,
        ways: Vec<WayUp>,
        climb: Length,
    },
    /// Nobody looks at how the parts rest, for this reason
    SkipsRest {
        reason: String,
    },
}

/// One way up in which the finished object is used
#[derive(Clone, Debug, PartialEq)]
struct WayUp {
    name: String,
    up: Way,
}

/// A motion with what has to hold in it
///
/// The proof is made when the design is verified, and with the solids that are in here. The design
/// compares these with its own parts, so that it is never about other shapes than those in the files
#[derive(Clone)]
pub(crate) struct MotionRule {
    motion: AnyMotion,
    asked: Asked,
}

/// The certification result for a motion requirement in a design.
#[derive(Clone, Debug, PartialEq)]
pub struct MotionCertification {
    /// The participating parts, in motion order.
    pub parts: Vec<String>,
    /// The requested gap for a clearance requirement.
    pub gap: Option<Length>,
    /// The proof or the reason clearance was not certified.
    pub outcome: Outcome,
}

/// Which parts of a design are in a motion, and what of the motion is not of the design
struct Cast<'a> {
    ours: Vec<&'a Part>,
    others: Vec<&'a str>,
    unseen: Vec<&'a str>,
}

/// A rest requirement asks a separate question for each orientation
enum Check<'a> {
    Gap(Length),
    WithPlay(Length, &'a [PlayEnvelope]),
    Rest(&'a [String], &'a WayUp, Length),
    Skip(&'a str),
}

impl Asked {
    fn checks(&self) -> Vec<Check<'_>> {
        match self {
            Self::KeepsClear { gap } => vec![Check::Gap(*gap)],
            Self::KeepsClearWithPlay { gap, play } => vec![Check::WithPlay(*gap, play)],
            Self::StaysDown { held, ways, climb } => ways
                .iter()
                .map(|way| Check::Rest(held, way, *climb))
                .collect(),
            Self::SkipsRest { reason } => vec![Check::Skip(reason)],
        }
    }
}

impl Check<'_> {
    fn key(&self, cast: &Cast<'_>) -> AnswerKey {
        let (subject, detail) = match self {
            Self::Gap(_) => (Subject::Motion, None),
            Self::WithPlay(_, play) => (
                Subject::PlayClearance,
                Some(crate::displacement::detail(true, play)),
            ),
            Self::Rest(_, way, _) => (Subject::Rest, Some(Detail::Way(way.name.clone()))),
            Self::Skip(_) => (Subject::Rest, None),
        };
        AnswerKey {
            subject,
            parts: cast.ours.iter().map(|part| part.name().clone()).collect(),
            detail,
        }
    }
}

impl<D: Drive> Motion<D> {
    /// Asks of a design that all parts that move against each other keep this gap over the whole
    /// range, as [`Motion::check`] proves it
    ///
    /// Give it to [`Design::new`](crate::Design::new) with the other requirements. The design proves
    /// it when it is verified, says the smallest gap in the report, and gives no files without it.
    /// The parts with the names of its own have to be its own to the last digit, so add them
    /// with [`Motion::with_part`]. Others may be in the motion too, such as a screw that you buy, and
    /// the report names them
    pub fn keeps_clear(&self, gap: Length) -> Result<Requirement> {
        let is_gap = (0.0..=kernel::REACH).contains(&gap.in_mm());
        if !is_gap {
            return Err(Fault::of_motion::<D>(MotionError::BadSize, gap));
        }
        self.asks(Asked::KeepsClear { gap })
    }

    /// Asks of a design that every loose part lies on another one over the whole range and climbs by
    /// no more than `climb`, as [`Motion::check_rest`] proves it
    ///
    /// `ways` names each way up in which the finished object is used, such as `("standing",
    /// Direction::Z)` and `("on its back", Direction::Y)`, with the direction that points away from
    /// the ground. Each gets an answer of its own. The same holds for the parts as in
    /// [`Motion::keeps_clear`]
    pub fn stays_down(
        &self,
        held: &[&str],
        ways: &[(&str, Direction)],
        climb: Length,
    ) -> Result<Requirement> {
        let is_climb = (0.01..=10.0).contains(&climb.in_mm());
        if !is_climb {
            return Err(Fault::of_motion::<D>(MotionError::BadSize, climb));
        }
        let names: Vec<&str> = self.made.parts().map(|p| p.name).collect();
        if let Some(name) = held.iter().find(|n| !names.contains(n)) {
            let name = (*name).to_owned();
            return Err(Fault::of_motion::<D>(
                MotionError::NoSuchPart { name },
                climb,
            ));
        }
        if all_held(&self.made, held) {
            let reason = "something holds every part, so none can sink or climb";
            return Err(Fault::new(FaultCode::BadCount, "motion", reason));
        }
        if ways.is_empty() {
            let reason = "it names no way up, so nobody knows where the ground is";
            return Err(Fault::new(FaultCode::BadCount, "motion", reason));
        }
        for (i, (name, _)) in ways.iter().enumerate() {
            let fault = |code, reason| Err(Fault::new(code, format!("way up {name:?}"), reason));
            if name.trim().is_empty() {
                return fault(
                    FaultCode::BadName,
                    "a way up needs a name to tell it from others",
                );
            }
            if ways[..i].iter().any(|(other, _)| other == name) {
                return fault(FaultCode::NameTaken, "two ways up have this name");
            }
        }
        let ways = ways.iter().map(|&(name, up)| WayUp {
            name: name.to_owned(),
            up: up.0,
        });
        self.asks(Asked::StaysDown {
            held: held.iter().map(|&n| n.to_owned()).collect(),
            ways: ways.collect(),
            climb,
        })
    }

    /// Leaves out how the parts rest, and puts the reason as a warning into the report of a design
    ///
    /// It is for parts that do not go straight down, such as a planet that rolls between the teeth of
    /// its gears
    pub fn skips_rest(&self, reason: &str) -> Result<Requirement> {
        if reason.trim().is_empty() {
            let reason = "it needs a reason why nobody looks at how the parts rest";
            return Err(Fault::new(FaultCode::BadOptions, "motion", reason));
        }
        self.asks(Asked::SkipsRest {
            reason: reason.trim().to_owned(),
        })
    }

    /// The play is known to be about parts of the motion
    pub(crate) fn asks_with_play(
        &self,
        gap: Length,
        play: Vec<PlayEnvelope>,
    ) -> Result<Requirement> {
        self.asks(Asked::KeepsClearWithPlay { gap, play })
    }

    fn asks(&self, asked: Asked) -> Result<Requirement> {
        if self.made.parts().count() < 2 {
            let reason = "a motion needs two parts at least, or nothing can be in the way";
            return Err(Fault::new(FaultCode::BadCount, "motion", reason));
        }
        let motion = D::any(self.clone());
        Ok(Requirement::of_motion(MotionRule { motion, asked }))
    }

    /// The answers for one motion, whose parts are known to be those of the design
    fn answers(
        &self,
        asked: &Asked,
        cast: &Cast<'_>,
        fits: &[PartFit],
        groups: &[RigidGroup],
    ) -> Vec<Answer> {
        let bound = self.bound(asked, cast, fits, groups);
        let [from, to] = self.range;
        let told = bound.as_ref().unwrap_or(self);
        let has_path = told.made.parts().any(|part| part.is_on_path());
        asked
            .checks()
            .into_iter()
            .map(|check| {
                let key = check.key(cast);
                let refused = |(e, limit)| Self::refused(key.subject, e, limit);
                let mut answer = match (&check, &bound) {
                    (Check::Gap(gap), Ok(m)) => m.clear(*gap).unwrap_or_else(refused),
                    (Check::Gap(gap), Err(e)) => refused((e.clone(), *gap)),
                    (Check::WithPlay(gap, play), Ok(m)) => {
                        answer_moving::<D>(&m.made, self.ends(), *gap, play)
                    }
                    (Check::WithPlay(gap, play), Err(e)) => {
                        refused_moving(refused((e.clone(), *gap)), play)
                    }
                    (Check::Rest(held, way, climb), Ok(m)) => {
                        m.down(held, way.up, *climb).unwrap_or_else(refused)
                    }
                    (Check::Rest(_, _, climb), Err(e)) => refused((e.clone(), *climb)),
                    (Check::Skip(reason), _) => Answer::warning(
                        key.subject,
                        Verdict::Skipped,
                        format!("nobody looks at how the parts rest: {reason}"),
                    ),
                };
                answer.limits = match check {
                    Check::Gap(gap) | Check::WithPlay(gap, _) => Some(Limits::AtLeast(gap.into())),
                    Check::Rest(_, way, climb) => {
                        answer.text = format!("{}, {}", way.name, answer.text);
                        Some(Limits::AtMost(climb.into()))
                    }
                    Check::Skip(_) => None,
                };
                answer.text = format!("from {from} to {to}, {}", answer.text);
                if has_path {
                    answer.verdict = match answer.verdict {
                        Verdict::Holds(_) => Verdict::Holds(Basis::Sampled),
                        Verdict::Fails(Basis::Bounded) => Verdict::Fails(Basis::Sampled),
                        verdict => verdict,
                    };
                }
                cast.tell(&mut answer);
                told.tell(asked, &mut answer.assumptions);
                key.apply(answer)
            })
            .collect()
    }

    /// The same with parts as one that a press fit or a rigid group of the design holds together, unless
    /// the motion says itself what the two do
    ///
    /// Where the motion says how deep two parts of a group may be in each other, that is still proven when
    /// it is about gaps. When it is about rest, they are one in any case, as neither sinks alone
    fn bound(
        &self,
        asked: &Asked,
        cast: &Cast<'_>,
        fits: &[PartFit],
        groups: &[RigidGroup],
    ) -> std::result::Result<Self, MotionError> {
        let is_ours = |name: &&Name| cast.ours.iter().any(|p| p.name() == *name);
        let is_named = |[a, b]: [&str; 2]| {
            let mut named = self.made.touching();
            named.any(|(names, _)| names == [a, b] || names == [b, a])
        };
        let mut made = self.made.clone();
        for fit in fits.iter().filter(|fit| fit.is_press()) {
            let pair = fit.parts();
            let [a, b] = pair.map(Name::as_str);
            if !is_named([a, b]) && pair.iter().all(is_ours) {
                made = made.with_joined(a, b)?;
            }
        }
        let rests = matches!(asked, Asked::StaysDown { .. });
        for group in groups {
            let names: Vec<&Name> = group.part_names().filter(is_ours).collect();
            for [a, b] in pairs_of(&names) {
                let [a, b] = [a, b].map(|name| name.as_str());
                if rests || !is_named([a, b]) {
                    made = made.with_joined(a, b)?;
                }
            }
        }
        Ok(Self {
            made,
            ..self.clone()
        })
    }

    fn clear(&self, gap: Length) -> std::result::Result<Answer, (MotionError, Length)> {
        // a gap that is too small is told as well as one that is not
        let accuracy = (gap.in_mm() / 10.0).clamp(0.001, TOLD);
        let checked = self.made.check_clearance(gap.in_mm(), accuracy);
        checked.map_err(|e| (e, gap))?;
        // the gap is proven from here on, and this only tells how much more there is
        let nearest = match self.made.check(TOLD) {
            Ok(MotionReport::Clear { closest }) => Ok(closest),
            Ok(MotionReport::Collides(a)) => return Err((MotionError::Collision(a), gap)),
            Err(MotionError::Shape(e)) => return Err((MotionError::Shape(e), gap)),
            Err(e) => Err(e),
        };
        let holds = |text| Answer::new(Subject::Motion, Verdict::Holds(Basis::Bounded), text);
        Ok(match nearest {
            Ok(Some(a)) => Answer {
                measured: Some(Length::mm(tidy(a.gap)).into()),
                place: Some(a.place.into()),
                ..holds(format!(
                    "{} and {} come closest at {}",
                    a.first,
                    a.second,
                    D::of_count(rough(a.value))
                ))
            },
            Ok(None) => holds("no parts move against each other but those that may touch".into()),
            Err(_) => {
                holds("the checked gap holds, and how much larger it is could not be told".into())
            }
        })
    }

    fn down(
        &self,
        held: &[String],
        up: Way,
        climb: Length,
    ) -> std::result::Result<Answer, (MotionError, Length)> {
        let held: Vec<&str> = held.iter().map(String::as_str).collect();
        let rests = self.made.at_rest(&held, up, climb.in_mm());
        let rests = rests.map_err(|e| (e, climb))?;
        let highest = rests.iter().max_by(|a, b| a.climbs.total_cmp(&b.climbs));
        let Some(top) = highest else {
            let reason = "something holds every part, so none can sink or climb";
            return Ok(Answer::new(
                Subject::Rest,
                Verdict::Fails(Basis::Exhaustive),
                reason.into(),
            ));
        };
        let verdict = if top.climbs <= climb.in_mm() {
            Verdict::Holds(Basis::Bounded)
        } else {
            Verdict::Fails(Basis::Sampled)
        };
        let sunk: Vec<String> = rests
            .iter()
            .map(|r| {
                let deep = Length::mm(tidy(r.sinks));
                format!("{} sinks by up to {deep} onto {}", r.name, r.onto)
            })
            .collect();
        let text = format!(
            "{} climbs the most, over {} at {}. {}",
            top.name,
            top.over,
            D::of_count(rough(top.value)),
            sunk.join(", ")
        );
        Ok(Answer {
            measured: Some(Length::mm(tidy(top.climbs)).into()),
            place: Some(top.place.into()),
            ..Answer::new(Subject::Rest, verdict, text)
        })
    }

    /// The answer for what did not hold, or for what nobody can tell
    fn refused(subject: Subject, e: MotionError, limit: Length) -> Answer {
        let verdict = match e {
            // a search that ended early has seen nothing wrong
            MotionError::Unproven { .. }
            | MotionError::CloseClimb { .. }
            | MotionError::Shape(_)
            | MotionError::NoSuchPart { .. } => Verdict::NotClear,
            MotionError::Falls { .. } | MotionError::BadPath { .. } => {
                Verdict::Fails(Basis::Sampled)
            }
            MotionError::Collision(_) | MotionError::TooClose(_) | MotionError::Torn { .. } => {
                Verdict::Fails(Basis::Bounded)
            }
            MotionError::BadRange
            | MotionError::BadRatio
            | MotionError::SameName { .. }
            | MotionError::BadSize => Verdict::Fails(Basis::Exhaustive),
        };
        let meets = matches!(e, MotionError::Collision(_)) && subject == Subject::Motion;
        let fault = Fault::of_motion::<D>(e, limit);
        let place: Option<Point3> = fault.place.and_then(|p| match p {
            FaultPlace::Space(p) => Some(p),
            FaultPlace::Drawing(_) => None,
        });
        let hints = fault.hints.iter().map(|hint| format!(". {hint}"));
        Answer {
            measured: match fault.measured {
                None if meets => Some(Length::ZERO.into()),
                found => found,
            },
            place,
            ..Answer::new(
                subject,
                verdict,
                format!("{}{}", fault.reason, hints.collect::<String>()),
            )
        }
    }

    /// What the proof takes for granted
    fn tell(&self, asked: &Asked, assumptions: &mut Vec<String>) {
        // play is what brings a shaft and its bearing together, so it has no part in how deep they may be
        let as_modeled = match asked {
            Asked::KeepsClearWithPlay { .. } => {
                ", and are only compared with that where they are modeled"
            }
            _ => "",
        };
        for ([first, second], may) in self.made.touching() {
            assumptions.push(match may {
                MayTouch::UpTo(deep) => format!(
                    "{first} and {second} may touch, and be up to {} deep in each other{as_modeled}",
                    Length::mm(deep)
                ),
                MayTouch::Joined => {
                    format!("{first} and {second} hold together, and are not compared")
                }
            });
        }
        for p in self.made.parts().filter(kernel::MotionPart::is_on_path) {
            assumptions.push(format!(
                "the interpolated path of {} stands for the path between the 4,000 places where it was looked at",
                p.name
            ));
        }
        for bent in &self.bent {
            assumptions.push(format!(
                "{} has another shape in this motion than in the files, as something bends it",
                bent.name
            ));
        }
        assumptions.push(match asked {
            Asked::SkipsRest { .. } => return,
            Asked::KeepsClear { .. } | Asked::KeepsClearWithPlay { .. } => {
                "gaps are those of the facets that print, which lie up to 0.01 mm inside of round shapes, and up to 0.02 mm inside of balls and rings".into()
            }
            Asked::StaysDown { .. } => {
                "loose parts go straight down, and do not tilt, roll or shift".into()
            }
        });
    }
}

impl AnyMotion {
    pub(super) fn made(&self) -> &kernel::Motion {
        match self {
            Self::Turns(m) => &m.made,
            Self::Slides(m) => &m.made,
        }
    }

    fn bent(&self) -> &[Bent] {
        match self {
            Self::Turns(m) => &m.bent,
            Self::Slides(m) => &m.bent,
        }
    }
}

impl MotionRule {
    pub(crate) fn keys(&self, parts: &[Part]) -> Vec<AnswerKey> {
        let cast = Cast::new(self.motion.made(), parts);
        self.asked
            .checks()
            .iter()
            .map(|check| check.key(&cast))
            .collect()
    }

    pub(super) fn motion(&self) -> &AnyMotion {
        &self.motion
    }

    /// Refuses a design that has none of its parts, that has another shape or place under the same
    /// name, or whose press fits hold every part of a rest check
    pub(crate) fn check_parts(&self, parts: &[Part]) -> Result<()> {
        let mut is_ours = false;
        for own in self.motion.made().parts() {
            let Some(part) = parts.iter().find(|p| p.name().as_str() == own.name) else {
                continue;
            };
            is_ours = true;
            let placed = part.placed_whole()?;
            let bent = self.motion.bent().iter().find(|b| b.name == own.name);
            let own = bent.map_or(&**own.solid, |b| &*b.placed);
            if !is_equal(own, &placed) {
                let reason = "a motion moves another solid than this part of the design, so its proof would be about another shape";
                return Err(Fault::new(
                    FaultCode::WrongSolid,
                    format!("part {}", part.name()),
                    reason,
                )
                .hint("add the part to the motion after it has its shape and place"));
            }
        }
        if !is_ours {
            let names: Vec<&str> = self.motion.made().parts().map(|p| p.name).collect();
            let reason = "none of the parts of a motion is in the design";
            return Err(Fault::new(FaultCode::UnknownPart, names.join(", "), reason)
                .hint("give the parts the same names in both"));
        }
        Ok(())
    }

    /// Refuses a motion whose press fits and rigid groups conflict with play or leave no part loose
    pub(crate) fn check_loose(
        &self,
        parts: &[Part],
        fits: &[PartFit],
        groups: &[RigidGroup],
    ) -> Result<()> {
        if let Asked::KeepsClearWithPlay { play, .. } = &self.asked
            && let Ok(made) = self.bound(parts, fits, groups)
        {
            check_joined(&made, play)?;
        }
        if let Asked::StaysDown { held, .. } = &self.asked {
            let bound = self.bound(parts, fits, groups);
            let held: Vec<&str> = held.iter().map(String::as_str).collect();
            if let Ok(made) = bound
                && all_held(&made, &held)
            {
                let reason = "something holds every part, so none can sink or climb";
                return Err(Fault::new(FaultCode::BadCount, "motion", reason));
            }
        }
        Ok(())
    }

    /// The motion with the press fits and rigid groups of a design
    fn bound(
        &self,
        parts: &[Part],
        fits: &[PartFit],
        groups: &[RigidGroup],
    ) -> std::result::Result<kernel::Motion, MotionError> {
        let cast = Cast::new(self.motion.made(), parts);
        match &self.motion {
            AnyMotion::Turns(m) => m.bound(&self.asked, &cast, fits, groups).map(|m| m.made),
            AnyMotion::Slides(m) => m.bound(&self.asked, &cast, fits, groups).map(|m| m.made),
        }
    }

    /// Fails unless it has all parts of a rigid group or none, and moves none of them against another
    pub(crate) fn check_bound(&self, group: &RigidGroup) -> Result<()> {
        let is_in = |name: &&str| self.motion.made().parts().any(|p| p.name == *name);
        let (names, missing): (Vec<&str>, Vec<&str>) =
            group.member_names().into_iter().partition(is_in);
        if let ([own, ..], [other, ..]) = (&names[..], &missing[..]) {
            return Err(Fault::new(
                FaultCode::Torn,
                format!("{own}, {other}"),
                format!(
                    "a motion has {own} and not {other}, which the rigid group {} binds together, so nobody would look at what is in the way of {other}",
                    group.name()
                ),
            )
            .hint("add all of the group to the motion, such as with `with_group`"));
        }
        match self.motion.clone() {
            AnyMotion::Turns(m) => m.with_all_joined(&names).map(drop),
            AnyMotion::Slides(m) => m.with_all_joined(&names).map(drop),
        }
    }

    /// Proves it for the parts of a design, which passed [`MotionRule::check_parts`], and
    /// [`MotionRule::check_bound`] for each group
    pub(crate) fn answers(
        &self,
        parts: &[Part],
        fits: &[PartFit],
        groups: &[RigidGroup],
    ) -> Vec<Answer> {
        let cast = Cast::new(self.motion.made(), parts);
        match &self.motion {
            AnyMotion::Turns(m) => m.answers(&self.asked, &cast, fits, groups),
            AnyMotion::Slides(m) => m.answers(&self.asked, &cast, fits, groups),
        }
    }

    pub(crate) fn certify(
        &self,
        fits: &[PartFit],
        options: Options,
    ) -> Option<MotionCertification> {
        let parts: Vec<_> = self
            .motion
            .made()
            .parts()
            .map(|p| p.name.to_owned())
            .collect();
        let (gap, outcome) = match self.asked {
            Asked::SkipsRest { .. } => return None,
            Asked::StaysDown { .. } => (None, Outcome::Unsupported(Unsupported::Claim)),
            Asked::KeepsClearWithPlay { gap, .. } => {
                (Some(gap), Outcome::Unsupported(Unsupported::Claim))
            }
            Asked::KeepsClear { gap } => {
                let pressed = fits.iter().filter(|fit| fit.is_press()).any(|fit| {
                    let [a, b] = fit.parts();
                    a != b
                        && [a, b]
                            .iter()
                            .all(|name| parts.iter().any(|part| part == name.as_str()))
                });
                let outcome = if pressed {
                    Outcome::Unsupported(Unsupported::Contact)
                } else {
                    match &self.motion {
                        AnyMotion::Turns(m) => m.certify_clearance(gap, options),
                        AnyMotion::Slides(m) => m.certify_clearance(gap, options),
                    }
                };
                (Some(gap), outcome)
            }
        };
        Some(MotionCertification {
            parts,
            gap,
            outcome,
        })
    }

    fn digest(&self) -> Digest {
        let mut d = Digester::default();
        self.digest_into(&mut d);
        d.end()
    }
}

impl Digested for MotionRule {
    fn digest_into(&self, d: &mut Digester) {
        let Self { motion, asked } = self;
        asked.digest_into(d);
        match motion {
            AnyMotion::Turns(m) => {
                d.text("turns");
                m.digest_into(d);
            }
            AnyMotion::Slides(m) => {
                d.text("slides");
                m.digest_into(d);
            }
        }
    }
}

impl Digested for Asked {
    fn digest_into(&self, d: &mut Digester) {
        match self {
            Self::KeepsClear { gap } => {
                d.text("keeps clear");
                gap.digest_into(d);
            }
            Self::KeepsClearWithPlay { gap, play } => {
                d.text("keeps clear with play");
                gap.digest_into(d);
                play.digest_into(d);
            }
            Self::StaysDown { held, ways, climb } => {
                d.text("stays down");
                d.all(&[held, ways, climb]);
            }
            Self::SkipsRest { reason } => {
                d.text("skips rest");
                d.text(reason);
            }
        }
    }
}

impl Digested for WayUp {
    fn digest_into(&self, d: &mut Digester) {
        let Self { name, up } = self;
        d.all(&[name, &up.vector()]);
    }
}

impl Digested for Bent {
    fn digest_into(&self, d: &mut Digester) {
        let Self { name, placed } = self;
        d.all(&[name, &**placed]);
    }
}

impl<D: Drive> Digested for Motion<D> {
    fn digest_into(&self, d: &mut Digester) {
        let Self { made, range, bent } = self;
        range.iter().for_each(|end| d.number(end.count()));
        d.count(made.parts().count());
        for kernel::MotionPart { name, solid, track } in made.parts() {
            d.text(name);
            d.all(&[&**solid, track]);
        }
        bent.digest_into(d);
        d.count(made.touching().count());
        for ([first, second], may) in made.touching() {
            d.text(first);
            d.text(second);
            match may {
                MayTouch::UpTo(deep) => {
                    d.text("up to");
                    d.number(deep);
                }
                MayTouch::Joined => d.text("joined"),
            }
        }
    }
}

impl Digested for PartTrack {
    fn digest_into(&self, d: &mut Digester) {
        match self {
            Self::Moves(moves) => {
                d.text("moves");
                moves.digest_into(d);
            }
            Self::Path(path) => {
                d.text("path");
                // with the range of the motion, these are all that a path is
                path.middle().digest_into(d);
                d.count(path.places().count());
                for (value, place) in path.places() {
                    d.number(value);
                    place.map().digest_into(d);
                }
            }
        }
    }
}

impl Digested for PartMove {
    fn digest_into(&self, d: &mut Digester) {
        match self {
            Self::Turn { around, ratio } => {
                d.text("turn");
                let kernel::Axis { through, direction } = around;
                d.all(&[through, &direction.vector()]);
                d.number(*ratio);
            }
            Self::Slide { along, ratio } => {
                d.text("slide");
                along.vector().digest_into(d);
                d.number(*ratio);
            }
        }
    }
}

/// Without the triangles, which would fill pages
impl fmt::Debug for MotionRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<&str> = self.motion.made().parts().map(|p| p.name).collect();
        write!(f, "{:?} of {}", self.asked, names.join(", "))
    }
}

impl PartialEq for MotionRule {
    fn eq(&self, other: &Self) -> bool {
        self.digest() == other.digest()
    }
}

/// Refuses a shape that is no bent form of a part
fn check_bent(part: &Part, modeled: &kernel::Solid, shape: &kernel::Solid) -> Result<()> {
    let wrong = |reason: String| {
        Err(Fault::new(
            FaultCode::WrongSolid,
            format!("part {}", part.name()),
            reason,
        ))
    };
    let count = |s: &kernel::Solid| s.bodies().map(|b| b.len());
    let counts = count(modeled).and_then(|a| Ok([a, count(shape)?]));
    let [ours, theirs] =
        counts.map_err(|e| Fault::new(FaultCode::Undecided, "motion", e.to_string()))?;
    if ours != theirs {
        return wrong(format!(
            "it has {ours} bodies, and its bent shape has {theirs}"
        ));
    }
    let still = match modeled.intersect(shape) {
        Ok(both) => both.volume(),
        Err(e) if e.kind == ShapeErrorKind::Nothing => 0.0,
        Err(e) => return Err(Fault::of_shape("motion", e)),
    };
    let (before, after) = (modeled.volume(), shape.volume());
    let told = |x: f64| Volume::mm3(tidy(x));
    if still < before / 2.0 {
        return wrong(format!(
            "its bent shape shares only {} of its {}, and most of a part stays where it is as an arm of it bends. Move the shape to where the part is modeled",
            told(still),
            told(before)
        ));
    }
    let (gone, new) = (before - still, after - still);
    if (gone - new).abs() > BENT_VOLUME * gone.max(new) + 1e-6 * before {
        return wrong(format!(
            "its bent shape lacks {} of it, and has {} elsewhere. What bends keeps its volume, so the two differ by something else",
            told(gone),
            told(new)
        ));
    }
    Ok(())
}

/// Whether every part of `made` is held, either directly or through joined parts
fn all_held(made: &kernel::Motion, held: &[&str]) -> bool {
    let names: Vec<&str> = made.parts().map(|p| p.name).collect();
    let mut bodies: Vec<usize> = (0..names.len()).collect();
    for ([first, second], may) in made.touching() {
        if may != MayTouch::Joined {
            continue;
        }
        let Some(a) = names.iter().position(|&n| n == first) else {
            continue;
        };
        let Some(b) = names.iter().position(|&n| n == second) else {
            continue;
        };
        let (one, two) = (bodies[a], bodies[b]);
        for body in &mut bodies {
            if *body == one {
                *body = two;
            }
        }
    }
    let fixed: Vec<usize> = held
        .iter()
        .filter_map(|h| names.iter().position(|n| n == h))
        .map(|i| bodies[i])
        .collect();
    bodies.iter().all(|b| fixed.contains(b))
}

/// Whether two solids have the same triangles to the last digit. A zero has no sign here, as it is one
/// place either way
pub(crate) fn is_equal(a: &kernel::Solid, b: &kernel::Solid) -> bool {
    std::ptr::eq(a, b) || a.corners() == b.corners() && a.points() == b.points()
}

impl<'a> Cast<'a> {
    fn new(motion: &'a kernel::Motion, parts: &'a [Part]) -> Self {
        let names: Vec<&str> = motion.parts().map(|p| p.name).collect();
        let (ours, unseen): (Vec<&Part>, Vec<&Part>) = parts
            .iter()
            .partition(|p| names.contains(&p.name().as_str()));
        let is_other = |n: &&str| !ours.iter().any(|p| p.name().as_str() == *n);
        Self {
            others: names.iter().copied().filter(is_other).collect(),
            unseen: unseen.iter().map(|p| p.name().as_str()).collect(),
            ours,
        }
    }

    /// What of both is not in the other one
    fn tell(&self, answer: &mut Answer) {
        let list = |names: &[&str]| names.join(", ");
        if !self.others.is_empty() {
            let text = format!(
                ". In the motion and not in the design: {}",
                list(&self.others)
            );
            answer.text += &text;
        }
        if !self.unseen.is_empty() {
            let text = format!(
                ". Not looked at, as the motion has none: {}",
                list(&self.unseen)
            );
            answer.text += &text;
        }
        for part in self.ours.iter().filter(|p| !p.seams().is_empty()) {
            answer.assumptions.push(format!(
                "the pieces of {} are together as it was modeled",
                part.name()
            ));
        }
    }
}

impl<D: Drive> Motion<D> {
    /// Adds a part of a design where it goes in the finished object, with all of its bodies
    ///
    /// It makes all of these moves, one after the other, and stays where it is without any. This is
    /// the same as [`Motion::with_moving`] with the solid and the name of the part, and
    /// the design knows the part again
    pub fn with_part(self, part: &Part, moves: &[D::Follow]) -> Result<Self> {
        let whole = Solid(part.placed_whole()?);
        self.with_moving(part.name().as_str(), &whole, moves)
    }

    /// Adds a part of a design with another shape for this motion, such as a box whose latch a finger
    /// holds open while the lid turns
    ///
    /// `shape` is where the part is modeled, such as a box with
    /// [`SnapLatch::pulled`](crate::SnapLatch::pulled). Most of the part has to stay where it is, and
    /// what bends keeps its volume to within a twentieth, so anything else is refused. Nothing here
    /// looks at the part in its own shape: [`JointPair::check`](crate::JointPair::check) proves that
    /// a latch then stops its lid
    pub fn with_bent(self, part: &Part, shape: &Solid, moves: &[D::Follow]) -> Result<Self> {
        let modeled = part.whole()?;
        check_bent(part, &modeled, shape.kernel())?;
        let placed_modeled = part.placed_whole()?;
        let placed = shape.kernel().moved(part.place().0);
        let placed = placed.map_err(|e| Fault::of_shape("place", e))?;
        let name = part.name().as_str();
        let mut all = self.with_moving(name, &Solid(Arc::new(placed)), moves)?;
        all.bent.push(Bent {
            name: name.to_owned(),
            placed: placed_modeled,
        });
        Ok(all)
    }
}
