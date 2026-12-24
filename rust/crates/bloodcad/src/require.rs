//! What a design asks of its parts

use bloodcad_units::{Clearance, Density, Length, Mass, Positive, Typed, Volume};

use crate::digest::{Digested, Digester};
use crate::fault::{Fault, FaultCode, Result};
use crate::joints::latch::LatchRule;
use crate::measure::MaterialDensity;
use crate::motion::play::PartPlay;
use crate::motion::rule::MotionRule;
use crate::name::Name;
use crate::part::Part;
use crate::point::Point3;
use crate::printer::{Fit, Gap, Printer};
use crate::report::Answer;
use crate::text::tidy;

/// How far a measured gap may be off, in mm, which facets of curves take up
pub(crate) const GAP_WITHIN: f64 = 0.02;

/// How two parts of the finished object meet
///
/// Contact, clearance and press fit are separate, so a gap of zero is never a kind of clearance
#[derive(Clone, Debug, PartialEq)]
pub struct PartFit {
    pub(crate) first: Name,
    pub(crate) second: Name,
    pub(crate) rule: FitRule,
}

/// What a fit asks for
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum FitRule {
    Clearance {
        gap: Gap,
        within: Clearance,
        pull: Point3,
        in_round_hole: bool,
    },
    Press,
    RestsOn,
}

impl Digested for PartFit {
    fn digest_into(&self, d: &mut Digester) {
        let Self {
            first,
            second,
            rule,
        } = self;
        d.all(&[first, second, rule]);
    }
}

impl Digested for FitRule {
    fn digest_into(&self, d: &mut Digester) {
        match self {
            Self::Clearance {
                gap,
                within,
                pull,
                in_round_hole,
            } => {
                d.text("clearance");
                d.all(&[gap, &within.gap(), pull, in_round_hole]);
            }
            Self::Press => d.text("press"),
            Self::RestsOn => d.text("rests on"),
        }
    }
}

/// The gap of a clearance on one printer, in mm. Parts that touch are never within its limits
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GapLimits {
    /// With the allowance
    pub(crate) gap: f64,
    /// What of it is for a round hole that prints too small
    pub(crate) allowance: f64,
    pub(crate) within: f64,
}

impl GapLimits {
    /// Fails for a gap that is not larger than what it may be off, as no gap at all would pass then
    pub(crate) fn new(gap: f64, allowance: f64, within: f64) -> Result<Self> {
        let limits = Self {
            gap,
            allowance,
            within,
        };
        if limits.least() > 0.0 {
            return Ok(limits);
        }
        let mm = |x: f64| Length::mm(tidy(x));
        let reason = if gap > 0.0 {
            format!(
                "the gap of {} may be off by {}, so parts that touch would pass",
                mm(gap),
                mm(within)
            )
        } else {
            "the hole allowance of the printer leaves nothing of the gap".into()
        };
        let fault = Fault::new(FaultCode::NoGap, "clearance", reason);
        Err(fault.hint(format!("ask for more than {}", mm(within - allowance))))
    }

    /// The least that may be measured, as a report rounds it
    pub(crate) fn least(&self) -> f64 {
        tidy(self.gap - self.within)
    }

    /// The most that may be measured, as a report rounds it
    pub(crate) fn most(&self) -> f64 {
        tidy(self.gap + self.within)
    }
}

impl PartFit {
    fn between(first: &Part, second: &Part, rule: FitRule) -> Result<Self> {
        if first.name() == second.name() {
            let subject = format!("part {}", first.name());
            return Err(Fault::new(
                FaultCode::BadOptions,
                subject,
                "a fit is between two different parts",
            ));
        }
        Ok(Self {
            first: first.name().clone(),
            second: second.name().clone(),
            rule,
        })
    }

    /// Asks for a gap between two parts, measured as the shortest distance: a class such as
    /// [`Fit::Sliding`], or a [`Clearance`]
    ///
    /// The measured gap may be off by 0.02 mm, which facets of curves take up. A length has to be
    /// larger than that, or parts that touch would pass. [`Design::new`](crate::Design::new) knows
    /// the printer, and refuses a class whose gap is too small
    pub fn clearance(first: &Part, second: &Part, gap: impl Into<Gap>) -> Result<Self> {
        let gap = gap.into();
        if gap == Gap::Fit(Fit::Press) {
            let subject = format!("{}, {}", first.name(), second.name());
            let fault = Fault::new(
                FaultCode::NoGap,
                subject,
                "a press fit has no gap that a clearance could measure",
            );
            return Err(fault.hint(
                "use `press` for a tight fit, `of_class` where the class is an input, or `rests_on` for a part that lies on another one",
            ));
        }
        let within = Clearance::new(Length::mm(GAP_WITHIN))?;
        let fit = Self::between(
            first,
            second,
            FitRule::Clearance {
                gap,
                within,
                pull: Point3::ORIGIN,
                in_round_hole: false,
            },
        )?;
        fit.leaves_room()
    }

    /// The same, unless its gap is a length that is too small for any printer
    fn leaves_room(self) -> Result<Self> {
        if let FitRule::Clearance {
            gap: Gap::Exact(gap),
            within,
            ..
        } = self.rule
        {
            GapLimits::new(gap.gap().in_mm(), 0.0, within.gap().in_mm())
                .map_err(|e| self.names(e))?;
        }
        Ok(self)
    }

    /// The gap that it asks for on a printer. None for parts that touch or overlap
    pub(crate) fn limits(&self, printer: &Printer) -> Result<Option<GapLimits>> {
        let FitRule::Clearance {
            gap,
            within,
            in_round_hole,
            ..
        } = self.rule
        else {
            return Ok(None);
        };
        let allowance = if in_round_hole {
            printer.hole(Length::ZERO).in_mm() / 2.0
        } else {
            0.0
        };
        let gap = printer.gap(gap).in_mm() + allowance;
        GapLimits::new(gap, allowance, within.gap().in_mm())
            .map(Some)
            .map_err(|e| self.names(e))
    }

    /// The fault with both parts in it
    fn names(&self, fault: Fault) -> Fault {
        fault.about(format!("{}, {}", self.first, self.second))
    }

    /// What a class of fit asks for, such as one that is an input of a model
    ///
    /// A press fit asks for [`PartFit::press`], and any other class for a clearance with the second
    /// part `pulled` before the gap is measured. Parts that press sit tight in place, so it makes no
    /// difference to them
    pub fn of_class(
        first: &Part,
        second: &Part,
        class: Fit,
        pulled: impl Into<Point3>,
    ) -> Result<Self> {
        match class {
            Fit::Press => Self::press(first, second),
            Fit::Snug | Fit::Sliding | Fit::Loose => {
                Self::clearance(first, second, class)?.pulled(pulled)
            }
        }
    }

    /// Parts that go together with force. They may overlap by what the printer needs, but nowhere
    /// deeper
    pub fn press(first: &Part, second: &Part) -> Result<Self> {
        Self::between(first, second, FitRule::Press)
    }

    /// The first part lies on the second one
    pub fn rests_on(upper: &Part, lower: &Part) -> Result<Self> {
        Self::between(upper, lower, FitRule::RestsOn)
    }

    /// The same, with the second part moved before the gap is measured
    ///
    /// The gap between parts that rest on each other is zero. Give the way the part comes off, far
    /// enough to clear its seat and short enough to stay in the gap. Other fits than a clearance
    /// have no such way
    pub fn pulled(self, by: impl Into<Point3>) -> Result<Self> {
        let FitRule::Clearance {
            gap,
            within,
            in_round_hole,
            ..
        } = self.rule
        else {
            return Err(self.only_for_clearance("pulled"));
        };
        Ok(Self {
            rule: FitRule::Clearance {
                gap,
                within,
                pull: by.into(),
                in_round_hole,
            },
            ..self
        })
    }

    /// The same, with another limit for how far the measured gap may be off, which has to be
    /// smaller than the gap
    pub fn within(self, within: Clearance) -> Result<Self> {
        let FitRule::Clearance {
            gap,
            pull,
            in_round_hole,
            ..
        } = self.rule
        else {
            return Err(self.only_for_clearance("within"));
        };
        let fit = Self {
            rule: FitRule::Clearance {
                gap,
                within,
                pull,
                in_round_hole,
            },
            ..self
        };
        fit.leaves_room()
    }

    /// The same for a gap in a round hole with a diameter from
    /// [`Printer::hole`](crate::Printer::hole), which adds half of the allowance to it
    pub fn in_round_hole(self) -> Result<Self> {
        let FitRule::Clearance {
            gap, within, pull, ..
        } = self.rule
        else {
            return Err(self.only_for_clearance("in_round_hole"));
        };
        Ok(Self {
            rule: FitRule::Clearance {
                gap,
                within,
                pull,
                in_round_hole: true,
            },
            ..self
        })
    }

    fn only_for_clearance(&self, what: &str) -> Fault {
        let subject = format!("{}, {}", self.first, self.second);
        Fault::new(
            FaultCode::BadOptions,
            subject,
            format!("`{what}` is only for a clearance"),
        )
    }

    /// Whether the two hold each other by force
    pub(crate) fn is_press(&self) -> bool {
        self.rule == FitRule::Press
    }

    /// The names of both parts
    pub fn parts(&self) -> [&Name; 2] {
        [&self.first, &self.second]
    }
}

/// Something that has to hold for a part or for parts that move, beside what every part needs to
/// print
///
/// [`Motion::keeps_clear`](crate::Motion::keeps_clear) and
/// [`Motion::stays_down`](crate::Motion::stays_down) make those for parts that move,
/// [`PartPlay`](crate::PartPlay) for how far a part can go, and
/// [`SnapLatch::in_part`](crate::SnapLatch::in_part) for the force that opens a latch
#[derive(Clone, Debug, PartialEq)]
pub struct Requirement(Asked);

#[derive(Clone, Debug, PartialEq)]
enum Asked {
    OfPart(PartRule),
    OfMotion(Box<MotionRule>),
    OfPlay(PartPlay),
    OfLatch(LatchRule),
}

/// What has to hold for one part
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PartRule {
    pub(crate) part: Name,
    pub(crate) rule: Rule,
}

/// What a requirement asks for
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Rule {
    VolumeAtMost(Positive<Volume>),
    VolumeAtLeast(Positive<Volume>),
    MassAtMost {
        limit: Positive<Mass>,
        density: MaterialDensity,
    },
    /// Along x, y and z
    FitsIn([Positive<Length>; 3]),
}

impl Digested for Requirement {
    fn digest_into(&self, d: &mut Digester) {
        let Self(asked) = self;
        match asked {
            // this has no name of its own, as it was the only kind once
            Asked::OfPart(PartRule { part, rule }) => d.all(&[part, rule]),
            Asked::OfMotion(motion) => {
                d.text("motion");
                motion.digest_into(d);
            }
            Asked::OfPlay(play) => {
                d.text("play");
                play.digest_into(d);
            }
            Asked::OfLatch(rule) => {
                d.text("latch");
                rule.digest_into(d);
            }
        }
    }
}

impl Digested for Rule {
    fn digest_into(&self, d: &mut Digester) {
        match self {
            Self::VolumeAtMost(most) => {
                d.text("volume at most");
                most.digest_into(d);
            }
            Self::VolumeAtLeast(least) => {
                d.text("volume at least");
                least.digest_into(d);
            }
            Self::MassAtMost { limit, density } => {
                d.text("mass at most");
                d.all(&[limit, &density.get()]);
            }
            Self::FitsIn(room) => {
                d.text("fits in");
                room.digest_into(d);
            }
        }
    }
}

/// A limit of a requirement. Nothing can be told of a part from one that is no number, and none holds
/// at zero or below
fn limit<Q: Typed>(part: &Part, what: &str, value: Q) -> Result<Positive<Q>> {
    Positive::new(value).map_err(|e| Fault::from(e).about(format!("part {}, {what}", part.name())))
}

/// Every limit has to be a finite number above zero
impl Requirement {
    fn of(part: &Part, rule: Rule) -> Self {
        Self(Asked::OfPart(PartRule {
            part: part.name().clone(),
            rule,
        }))
    }

    pub(crate) fn of_motion(rule: MotionRule) -> Self {
        Self(Asked::OfMotion(Box::new(rule)))
    }

    pub(crate) fn of_play(play: PartPlay) -> Self {
        Self(Asked::OfPlay(play))
    }

    pub(crate) fn of_latch(rule: LatchRule) -> Self {
        Self(Asked::OfLatch(rule))
    }

    /// The part has at most this much material
    ///
    /// Volumes and masses are those of the facets that print. The facets of a round hole leave a
    /// little more material than its circle, and those of a ball a little less than the ball
    pub fn volume_at_most(part: &Part, most: Volume) -> Result<Self> {
        let most = limit(part, "most volume", most)?;
        Ok(Self::of(part, Rule::VolumeAtMost(most)))
    }

    /// The part has at least this much material, in the facets that print
    pub fn volume_at_least(part: &Part, least: Volume) -> Result<Self> {
        let least = limit(part, "least volume", least)?;
        Ok(Self::of(part, Rule::VolumeAtLeast(least)))
    }

    /// The part weighs at most this much, printed without hollows
    ///
    /// The density is above 0 and at most 100 g/cm³
    pub fn mass_at_most(part: &Part, most: Mass, density: Density) -> Result<Self> {
        let rule = Rule::MassAtMost {
            limit: limit(part, "most mass", most)?,
            density: MaterialDensity::new(format!("part {}, density", part.name()), density)?,
        };
        Ok(Self::of(part, rule))
    }

    /// The part as modeled is no larger than this along x, y and z
    pub fn fits_in(part: &Part, size: impl Into<Point3>) -> Result<Self> {
        let Point3 { x, y, z } = size.into();
        let room = [
            limit(part, "room along x", x)?,
            limit(part, "room along y", y)?,
            limit(part, "room along z", z)?,
        ];
        Ok(Self::of(part, Rule::FitsIn(room)))
    }

    /// The name of the part, or none for a motion, which is about several
    pub fn part(&self) -> Option<&Name> {
        match &self.0 {
            Asked::OfPart(rule) => Some(&rule.part),
            Asked::OfPlay(play) => Some(play.part()),
            Asked::OfLatch(rule) => Some(&rule.part),
            Asked::OfMotion(_) => None,
        }
    }

    /// All parts that a design needs for it
    pub(crate) fn names(&self) -> Vec<&Name> {
        match &self.0 {
            Asked::OfPlay(play) => play.names().collect(),
            _ => self.part().into_iter().collect(),
        }
    }

    /// The answers about parts that move, which are none for what is about one part at rest
    pub(crate) fn moving_answers(&self, parts: &[Part], fits: &[PartFit]) -> Vec<Answer> {
        match &self.0 {
            Asked::OfPart(_) => Vec::new(),
            Asked::OfMotion(motion) => motion.answers(parts, fits),
            Asked::OfPlay(play) => play.answers(parts, fits),
            Asked::OfLatch(rule) => vec![rule.answer()],
        }
    }

    pub(crate) fn rule(&self) -> Option<&PartRule> {
        match &self.0 {
            Asked::OfPart(rule) => Some(rule),
            Asked::OfMotion(_) | Asked::OfPlay(_) | Asked::OfLatch(_) => None,
        }
    }

    pub(crate) fn motion(&self) -> Option<&MotionRule> {
        match &self.0 {
            Asked::OfMotion(motion) => Some(motion),
            Asked::OfPart(_) | Asked::OfPlay(_) | Asked::OfLatch(_) => None,
        }
    }
}
