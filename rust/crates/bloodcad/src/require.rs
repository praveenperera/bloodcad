//! What a design asks of its parts

use bloodcad_units::{Clearance, Density, Length, Mass, Volume};

use crate::fault::{Fault, FaultCode, Result};
use crate::holding::Holding;
use crate::name::Name;
use crate::part::Part;
use crate::point::Point3;
use crate::printer::{Fit, Gap};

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
    /// The measured gap may be off by 0.02 mm, which facets of curves take up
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
                "use `press` for a tight fit, or `rests_on` for a part that lies on another one",
            ));
        }
        let within = Clearance::new(Length::mm(0.02))?;
        Self::between(
            first,
            second,
            FitRule::Clearance {
                gap,
                within,
                pull: Point3::ORIGIN,
                in_round_hole: false,
            },
        )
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

    /// The same, with another limit for how far the measured gap may be off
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
        Ok(Self {
            rule: FitRule::Clearance {
                gap,
                within,
                pull,
                in_round_hole,
            },
            ..self
        })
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

    /// The names of both parts
    pub fn parts(&self) -> [&Name; 2] {
        [&self.first, &self.second]
    }
}

/// Something that has to hold for a part, beside what every part needs to print
#[derive(Clone, Debug, PartialEq)]
pub struct Requirement {
    pub(crate) part: Name,
    pub(crate) rule: Rule,
}

/// What a requirement asks for
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Rule {
    VolumeAtMost(Volume),
    VolumeAtLeast(Volume),
    MassAtMost { limit: Mass, density: Density },
    FitsIn(Point3),
    Holds(Box<Holding>),
}

impl Requirement {
    fn of(part: &Part, rule: Rule) -> Self {
        Self {
            part: part.name().clone(),
            rule,
        }
    }

    /// The part has at most this much material
    pub fn volume_at_most(part: &Part, limit: Volume) -> Self {
        Self::of(part, Rule::VolumeAtMost(limit))
    }

    /// The part has at least this much material
    pub fn volume_at_least(part: &Part, limit: Volume) -> Self {
        Self::of(part, Rule::VolumeAtLeast(limit))
    }

    /// The part weighs at most this much, printed without hollows
    pub fn mass_at_most(part: &Part, limit: Mass, density: Density) -> Self {
        Self::of(part, Rule::MassAtMost { limit, density })
    }

    /// The part as modeled is no larger than this along x, y and z
    pub fn fits_in(part: &Part, size: impl Into<Point3>) -> Self {
        Self::of(part, Rule::FitsIn(size.into()))
    }

    /// The part holds a load, in the filament that it prints with. That needs a profile, which
    /// [`Filament::with_profile`](crate::Filament::with_profile) gives it
    ///
    /// The answer comes from a model that nobody has compared with broken parts yet. It takes from
    /// seconds to minutes
    pub fn holds(part: &Part, what: Holding) -> Result<Self> {
        what.check(part)?;
        Ok(Self::of(part, Rule::Holds(Box::new(what))))
    }

    /// The name of the part
    pub fn part(&self) -> &Name {
        &self.part
    }
}
