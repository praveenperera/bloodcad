//! What came of a tolerance stack, and how sure that is

use std::fmt;

use feruscad_units::{Angle, Length, Quantity};

use super::range::{Range, SLACK};
use super::source::ToleranceOrigin;
use crate::digest::{Digested, Digester};
use crate::fault::{Fault, FaultCode, Result};
use crate::name::Name;
use crate::point::Point3;
use crate::printer::{Fit, Printer};
use crate::report::{Answer, Detail, Limits, Subject, Verdict};
use crate::text::{plain, tidy};

/// What the length that a stack is about has to be, in every combination of its tolerances
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StackLimits(Asked);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Asked {
    AtLeast(f64),
    AtMost(f64),
    Between(f64, f64),
    /// As the printer of the design has it
    Fit(Fit),
}

impl StackLimits {
    /// Never less than this
    pub fn at_least(least: Length) -> Result<Self> {
        Ok(Self(Asked::AtLeast(limit("least", least)?)))
    }

    /// Never more than this
    pub fn at_most(most: Length) -> Result<Self> {
        Ok(Self(Asked::AtMost(limit("most", most)?)))
    }

    /// Never outside of two lengths
    pub fn between(least: Length, most: Length) -> Result<Self> {
        let (low, high) = (limit("least", least)?, limit("most", most)?);
        if low > high {
            let reason = "the least length is above the most";
            return Err(
                Fault::new(FaultCode::OutOfRange, "limits of a stack", reason)
                    .measured(least, most),
            );
        }
        Ok(Self(Asked::Between(low, high)))
    }

    /// The lengths that belong to this class of fit on a printer. A gap that lies nearer to that of
    /// another class counts as that one, so the limits lie halfway between two classes
    pub(super) fn of(self, printer: &Printer) -> Self {
        let Asked::Fit(fit) = self.0 else {
            return self;
        };
        let place = fit as usize;
        let halfway = |tight: Fit, loose: Fit| {
            f64::midpoint(printer.gap(tight).in_mm(), printer.gap(loose).in_mm())
        };
        let least = (place > 0).then(|| halfway(Fit::ALL[place - 1], fit));
        let most = Fit::ALL.get(place + 1).map(|&next| halfway(fit, next));
        Self(match (least, most) {
            (Some(least), Some(most)) => Asked::Between(least, most),
            (Some(least), None) => Asked::AtLeast(least),
            (None, Some(most)) => Asked::AtMost(most),
            (None, None) => self.0,
        })
    }

    /// The least and the most in mm
    fn ends(self) -> (Option<f64>, Option<f64>) {
        match self.0 {
            Asked::AtLeast(least) => (Some(least), None),
            Asked::AtMost(most) => (None, Some(most)),
            Asked::Between(least, most) => (Some(least), Some(most)),
            Asked::Fit(_) => (None, None),
        }
    }

    /// How far a length is below the least one or above the most, and zero or less within
    fn lack(self, x: f64) -> f64 {
        let (least, most) = self.ends();
        let below = least.map_or(f64::NEG_INFINITY, |least| least - x);
        let above = most.map_or(f64::NEG_INFINITY, |most| x - most);
        below.max(above)
    }

    /// Whether every length of a range is allowed
    fn hold(self, all: Range) -> bool {
        self.lack(all.low).max(self.lack(all.high)) <= SLACK
    }

    /// How far even the best length of a range is outside, if none of them is allowed
    pub(super) fn missed_by(self, all: Range) -> Option<f64> {
        let (least, most) = self.ends();
        let below = least.map_or(f64::NEG_INFINITY, |least| least - all.high);
        let above = most.map_or(f64::NEG_INFINITY, |most| all.low - most);
        Some(below.max(above)).filter(|&by| by > SLACK)
    }

    /// Whether the low end of a range is farther outside than the high one, or closer to it
    pub(super) fn is_worse_at_low(self, all: Range) -> bool {
        self.lack(all.low) >= self.lack(all.high)
    }

    fn told(self) -> Option<Limits> {
        let mm = |x: f64| Quantity::from(Length::mm(tidy(x)));
        match self.ends() {
            (Some(least), Some(most)) => Some(Limits::Between(mm(least), mm(most))),
            (Some(least), None) => Some(Limits::AtLeast(mm(least))),
            (None, Some(most)) => Some(Limits::AtMost(mm(most))),
            (None, None) => None,
        }
    }
}

/// The gap stays in the class of this fit, by the gaps of the printer of the design
impl From<Fit> for StackLimits {
    fn from(fit: Fit) -> Self {
        Self(Asked::Fit(fit))
    }
}

/// A limit may be zero or below, as a length that a chain adds up may point backward
fn limit(what: &str, x: Length) -> Result<f64> {
    let mm = x.in_mm();
    if mm.abs() <= feruscad_kernel::REACH {
        return Ok(mm + 0.0);
    }
    let what = format!("limits of a stack, {what}");
    Err(Fault::new(
        FaultCode::OutOfReach,
        what,
        "it is no number, or out of reach",
    ))
}

impl Digested for StackLimits {
    fn digest_into(&self, d: &mut Digester) {
        match self.0 {
            Asked::AtLeast(least) => {
                d.text("at least");
                d.number(least);
            }
            Asked::AtMost(most) => {
                d.text("at most");
                d.number(most);
            }
            Asked::Between(least, most) => {
                d.text("between");
                d.number(least);
                d.number(most);
            }
            Asked::Fit(fit) => {
                d.text("fit");
                d.text(fit.as_str());
            }
        }
    }
}

/// How a bound was proven
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BoundMethod {
    /// The ends of every tolerance were added up, each step rounded outward
    IntervalSum,
    /// No point of either part moves farther than its tolerances add up to, so no distance changes
    /// by more
    TriangleInequality,
    /// A plane keeps the parts apart, and only what moves toward it counts
    SeparatingPlane,
}

impl BoundMethod {
    /// The name in reports
    pub fn as_str(self) -> &'static str {
        match self {
            Self::IntervalSum => "interval-sum",
            Self::TriangleInequality => "triangle-inequality",
            Self::SeparatingPlane => "separating-plane",
        }
    }
}

/// Why nothing is proven
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum NotProvenReason {
    /// The time or another limit of the budget was used up first
    OverBudget(String),
    /// The parts meet as modeled, so there is no gap to start from
    PartsMeet,
    /// A part does not have the face that the stack is about, or cannot be put in its place
    NoShape(String),
}

impl fmt::Display for NotProvenReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OverBudget(limit) => write!(f, "the budget was used up: {limit}"),
            Self::PartsMeet => f.write_str(
                "the parts meet or share material as modeled, so there is no gap to start from",
            ),
            Self::NoShape(why) => f.write_str(why),
        }
    }
}

/// What the verdict of a stack rests on
///
/// Only this crate makes one. A stack [`Holds`](Verdict::Holds) with `Proven` alone, so nothing that
/// was only tried out passes for certain
#[derive(Clone, Debug, PartialEq)]
pub enum StackEvidence {
    /// No combination of the tolerances gives a length outside of these two
    #[non_exhaustive]
    Proven {
        /// No combination gives less
        worst_min: Length,
        /// No combination gives more
        worst_max: Length,
        /// How that is known
        method: BoundMethod,
    },
    /// These are the least and the most of the combinations that were tried. Others may give less or
    /// more
    #[non_exhaustive]
    Sampled {
        /// The least length that came up
        observed_min: Length,
        /// The most that came up
        observed_max: Length,
        /// How many combinations of only largest and smallest values were tried
        corners_checked: usize,
        /// How many combinations in between
        random_samples: usize,
        /// A standard deviation, from the root of the sum of the squares
        rss_sigma: Length,
        /// Three of them
        rss_3sigma: Length,
    },
    /// Nothing is known
    #[non_exhaustive]
    NotProven {
        /// Why
        reason: NotProvenReason,
    },
}

impl StackEvidence {
    /// The name in reports
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Proven { .. } => "proven",
            Self::Sampled { .. } => "sampled",
            Self::NotProven { .. } => "not-proven",
        }
    }

    /// The mark in front of the text of an answer
    fn mark(&self) -> &'static str {
        match self {
            Self::Proven { .. } => "[PROVEN]",
            Self::Sampled { .. } => "[SAMPLED]",
            Self::NotProven { .. } => "[NOT PROVEN]",
        }
    }
}

/// An estimate of how often a length comes up, which proves nothing
///
/// It takes each tolerance as independent of the others, centered in its range, and as wide as six
/// standard deviations
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct StackStatistics {
    /// The length in the middle
    pub mean: Length,
    /// A standard deviation, from the root of the sum of the squares
    pub sigma: Length,
    /// Three of them. Some 99.7 % of the assemblies lie within this around the mean
    pub three_sigma: Length,
}

/// What one tolerance adds to a stack
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct StackShare {
    /// The name of the contributor
    pub name: Name,
    /// The part that it is about, if it names one
    pub part: Option<Name>,
    /// The tolerance for a person to read, such as `±0.1 mm`
    pub tolerance: String,
    /// Where its number comes from
    pub origin: ToleranceOrigin,
    /// The most that it takes from the length, which is zero or below
    pub least: Length,
    /// The most that it adds
    pub most: Length,
    /// Its part of the whole worst range, from 0 to 1
    pub share: f64,
    /// Its part of the variance, from 0 to 1
    pub variance_share: f64,
}

/// The value of one tolerance in one combination
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ToleranceValue {
    /// A size is off by this much
    Size(Length),
    /// Something is shifted by this
    Shift(Point3),
    /// Something leans by this much
    Turn(Angle),
}

impl fmt::Display for ToleranceValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let signed = |x: f64| {
            let sign = if tidy(x) > 0.0 { "+" } else { "" };
            format!("{sign}{}", plain(x))
        };
        match self {
            Self::Size(by) => write!(f, "{} mm", signed(by.in_mm())),
            Self::Shift(by) => {
                let [x, y, z] = [by.x, by.y, by.z].map(|x| plain(x.in_mm()));
                write!(f, "({x}, {y}, {z}) mm")
            }
            Self::Turn(by) => write!(f, "{} degrees", signed(by.in_degrees())),
        }
    }
}

/// One combination of the tolerances that breaks a limit
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct StackWitness {
    /// The value of each contributor in it, in their order
    pub values: Vec<(Name, ToleranceValue)>,
    /// The length that it gives
    pub length: Length,
    /// Where that is
    pub place: Option<Point3>,
}

/// What combinations came to that were tried one by one
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct StackSamples {
    /// The least length that came up
    pub observed_min: Length,
    /// The most that came up
    pub observed_max: Length,
    /// How many combinations of only largest and smallest values were tried
    pub corners_checked: usize,
    /// How many combinations in between
    pub random_samples: usize,
}

/// A range that no combination leaves
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct StackBound {
    /// No combination gives less. For a gap, a bound below zero means that nothing rules out that the
    /// parts meet
    pub min: Length,
    /// No combination gives more
    pub max: Length,
    /// How that is known
    pub method: BoundMethod,
}

/// Everything that is known about a tolerance stack
///
/// Its verdict follows from its evidence and cannot be set
#[derive(Clone, Debug, PartialEq)]
pub struct StackReport {
    head: Head,
    basis: Basis,
}

/// What a stack is about, whatever came of it
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Head {
    pub(super) name: Name,
    /// The parts that it is about, each once
    pub(super) parts: Vec<Name>,
    /// What the length is, such as `the gap between lid and box`
    pub(super) what: String,
    pub(super) limits: StackLimits,
}

/// The length as modeled and what each tolerance does to it
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Sum {
    pub(super) nominal: f64,
    pub(super) bound: Range,
    pub(super) method: BoundMethod,
    pub(super) statistics: StackStatistics,
    /// The largest first
    pub(super) shares: Vec<StackShare>,
}

/// What was found, with only what that kind of evidence has
#[derive(Clone, Debug, PartialEq)]
enum Basis {
    /// The bound alone settles it
    Bound {
        sum: Sum,
        /// Only for one that fails
        witness: Option<StackWitness>,
    },
    /// The bound crosses a limit, so combinations were tried
    Tried {
        sum: Sum,
        samples: StackSamples,
        witness: Option<StackWitness>,
    },
    /// The bound crosses a limit, and trying ended early
    Stopped { sum: Sum, reason: NotProvenReason },
    /// There is not even a bound. As modeled, a gap can already be too small
    Nothing {
        reason: NotProvenReason,
        as_modeled: Option<StackWitness>,
    },
}

/// What trying gave
pub(super) enum Trial {
    Done(StackSamples, Option<StackWitness>),
    Stopped(NotProvenReason),
}

impl StackReport {
    /// Judges a sum of which both ends are reached, so its bound settles every limit
    ///
    /// `witness` gives the combination at the end that breaks a limit
    pub(super) fn of_exact(head: Head, sum: Sum, witness: impl FnOnce() -> StackWitness) -> Self {
        let witness = (!head.limits.hold(sum.bound)).then(witness);
        let basis = Basis::Bound { sum, witness };
        Self { head, basis }
    }

    /// Judges a stack by its bound, and only tries combinations where that settles nothing
    ///
    /// `as_modeled` is the combination of only zeros, for a bound of which no length is allowed
    pub(super) fn of_bound(
        head: Head,
        sum: Sum,
        as_modeled: impl FnOnce() -> StackWitness,
        trial: impl FnOnce() -> Trial,
    ) -> Self {
        let limits = head.limits;
        let basis = if limits.hold(sum.bound) {
            Basis::Bound { sum, witness: None }
        } else if limits.missed_by(sum.bound).is_some() {
            Basis::Bound {
                sum,
                witness: Some(as_modeled()),
            }
        } else {
            match trial() {
                Trial::Done(samples, witness) => Basis::Tried {
                    sum,
                    samples,
                    witness,
                },
                Trial::Stopped(reason) => Basis::Stopped { sum, reason },
            }
        };
        Self { head, basis }
    }

    pub(super) fn nothing(
        head: Head,
        reason: NotProvenReason,
        as_modeled: Option<StackWitness>,
    ) -> Self {
        Self {
            head,
            basis: Basis::Nothing { reason, as_modeled },
        }
    }

    /// The name of the stack
    pub fn name(&self) -> &Name {
        &self.head.name
    }

    /// Whether it holds. Only a proven bound within the limits does
    pub fn verdict(&self) -> Verdict {
        match &self.basis {
            Basis::Bound { witness: None, .. } => Verdict::Holds,
            Basis::Bound {
                witness: Some(_), ..
            }
            | Basis::Tried {
                witness: Some(_), ..
            }
            | Basis::Nothing {
                as_modeled: Some(_),
                ..
            } => Verdict::Fails,
            Basis::Tried { witness: None, .. } | Basis::Stopped { .. } => Verdict::NotClear,
            Basis::Nothing {
                reason,
                as_modeled: None,
            } => match reason {
                NotProvenReason::NoShape(_) => Verdict::NotSupported,
                NotProvenReason::OverBudget(_) | NotProvenReason::PartsMeet => Verdict::NotClear,
            },
        }
    }

    /// What the verdict rests on
    pub fn evidence(&self) -> StackEvidence {
        match &self.basis {
            Basis::Bound { sum, .. } => StackEvidence::Proven {
                worst_min: Length::mm(sum.bound.low),
                worst_max: Length::mm(sum.bound.high),
                method: sum.method,
            },
            Basis::Tried { sum, samples, .. } => StackEvidence::Sampled {
                observed_min: samples.observed_min,
                observed_max: samples.observed_max,
                corners_checked: samples.corners_checked,
                random_samples: samples.random_samples,
                rss_sigma: sum.statistics.sigma,
                rss_3sigma: sum.statistics.three_sigma,
            },
            Basis::Stopped { reason, .. } | Basis::Nothing { reason, .. } => {
                StackEvidence::NotProven {
                    reason: reason.clone(),
                }
            }
        }
    }

    fn sum(&self) -> Option<&Sum> {
        match &self.basis {
            Basis::Bound { sum, .. } | Basis::Tried { sum, .. } | Basis::Stopped { sum, .. } => {
                Some(sum)
            }
            Basis::Nothing { .. } => None,
        }
    }

    /// The length as modeled, with every tolerance at zero
    pub fn nominal(&self) -> Option<Length> {
        self.sum().map(|sum| Length::mm(sum.nominal))
    }

    /// What no combination leaves. It is proven even where it crosses a limit and settles nothing
    pub fn bound(&self) -> Option<StackBound> {
        self.sum().map(|sum| StackBound {
            min: Length::mm(sum.bound.low),
            max: Length::mm(sum.bound.high),
            method: sum.method,
        })
    }

    /// The estimate from the root of the sum of the squares
    pub fn statistics(&self) -> Option<StackStatistics> {
        self.sum().map(|sum| sum.statistics)
    }

    /// What each tolerance does, the largest first
    pub fn shares(&self) -> &[StackShare] {
        self.sum().map_or(&[], |sum| &sum.shares)
    }

    /// The combinations that were tried, where the bound settled nothing
    pub fn samples(&self) -> Option<StackSamples> {
        match &self.basis {
            Basis::Tried { samples, .. } => Some(*samples),
            Basis::Bound { .. } | Basis::Stopped { .. } | Basis::Nothing { .. } => None,
        }
    }

    /// The combination that breaks a limit, for a stack that fails
    pub fn witness(&self) -> Option<&StackWitness> {
        match &self.basis {
            Basis::Bound { witness, .. } | Basis::Tried { witness, .. } => witness.as_ref(),
            Basis::Nothing { as_modeled, .. } => as_modeled.as_ref(),
            Basis::Stopped { .. } => None,
        }
    }

    /// The length that the verdict is about
    fn telling(&self) -> Option<Length> {
        if let Some(witness) = self.witness() {
            return Some(witness.length);
        }
        let bound = self.sum()?.bound;
        let limits = self.head.limits;
        let end = if limits.is_worse_at_low(bound) {
            bound.low
        } else {
            bound.high
        };
        Some(Length::mm(end))
    }

    fn text(&self) -> String {
        let what = &self.head.what;
        let mark = self.evidence().mark();
        let from = |low: Length, high: Length| {
            format!("from {} to {} mm", plain(low.in_mm()), plain(high.in_mm()))
        };
        let bound = |sum: &Sum| from(Length::mm(sum.bound.low), Length::mm(sum.bound.high));
        let mut text = match &self.basis {
            Basis::Bound { sum, witness: None } => format!(
                "{mark} {what} stays {} in every combination of the tolerances",
                bound(sum)
            ),
            Basis::Bound {
                sum,
                witness: Some(witness),
            } => format!(
                "{mark} {what} goes {} over the tolerances, and {witness}",
                bound(sum)
            ),
            Basis::Tried {
                sum,
                samples,
                witness,
            } => {
                let tried = format!(
                    "{} corners and {} random combinations gave {what} {}",
                    samples.corners_checked,
                    samples.random_samples,
                    from(samples.observed_min, samples.observed_max)
                );
                match witness {
                    Some(witness) => format!("{mark} {tried}, and {witness}"),
                    None => format!(
                        "{mark} {tried}, all within the limits, but that proves nothing about the others. Proven is only {}. Leave more room, or make a tolerance tighter",
                        bound(sum)
                    ),
                }
            }
            Basis::Stopped { sum, reason } => format!(
                "{mark} {what} is only known to stay {}, and {reason}",
                bound(sum)
            ),
            Basis::Nothing { reason, as_modeled } => match as_modeled {
                Some(_) => format!("{mark} {what} breaks its limit as modeled: {reason}"),
                None => format!("{mark} nothing is known about {what}: {reason}"),
            },
        };
        if let Some(sum) = self.sum() {
            let StackStatistics {
                mean, three_sigma, ..
            } = sum.statistics;
            text += &format!(
                ". An estimate is {} ± {} mm (RSS, 3 sigma)",
                plain(mean.in_mm()),
                plain(three_sigma.in_mm())
            );
            if let Some(largest) = sum.shares.first().filter(|own| own.share > 0.0) {
                text += &format!(
                    ". The most comes from {}, {} with {} % of the range",
                    largest.name,
                    largest.tolerance,
                    plain((largest.share * 100.0).round())
                );
            }
        }
        text
    }

    /// The answer that a design gives to it
    pub(crate) fn into_answer(self) -> Answer {
        let mut assumptions: Vec<String> = Vec::new();
        for own in self.shares() {
            let told = match own.origin {
                ToleranceOrigin::Design => continue,
                ToleranceOrigin::Measured { setting } => {
                    format!("{} is made from the measured {setting}", own.name)
                }
                ToleranceOrigin::Default { setting } => {
                    format!("{} is made from {setting}, which nobody measured", own.name)
                }
            };
            assumptions.push(told);
        }
        if self.sum().is_some() {
            assumptions.push("the estimate takes each tolerance as independent, centered in its range and six standard deviations wide".into());
        }
        Answer {
            parts: self.head.parts.clone(),
            detail: Some(Detail::Stack(self.head.name.clone())),
            measured: self.telling().map(|x| Length::mm(tidy(x.in_mm())).into()),
            limits: self.head.limits.told(),
            place: self.witness().and_then(|w| w.place),
            assumptions,
            ..Answer::new(Subject::ToleranceStack, self.verdict(), self.text())
        }
        .with_stack(self)
    }
}

/// What the report of a design says about it
impl fmt::Display for StackReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text())
    }
}

/// What it gives and with which values
impl fmt::Display for StackWitness {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let values: Vec<String> = self
            .values
            .iter()
            .map(|(name, value)| format!("{name} = {value}"))
            .collect();
        let length = plain(self.length.in_mm());
        write!(f, "it is {length} mm with {}", values.join(", "))
    }
}

/// What one tolerance does, before all are compared with each other
pub(super) struct Effect {
    pub(super) name: Name,
    pub(super) part: Option<Name>,
    pub(super) tolerance: String,
    pub(super) origin: ToleranceOrigin,
    pub(super) range: Range,
}

/// The estimate and the shares of all tolerances of a stack
pub(super) fn compared(nominal: f64, effects: Vec<Effect>) -> (StackStatistics, Vec<StackShare>) {
    let width: f64 = effects.iter().map(|e| e.range.width()).sum();
    let squares: f64 = effects
        .iter()
        .map(|e| e.range.width() * e.range.width())
        .sum();
    let middle: f64 = effects.iter().map(|e| e.range.middle()).sum();
    let sigma = squares.sqrt() / 6.0;
    let part_of = |own: f64, all: f64| if all > 0.0 { own / all } else { 0.0 };
    let mut shares: Vec<StackShare> = effects
        .into_iter()
        .map(|e| {
            let own = e.range.width();
            StackShare {
                name: e.name,
                part: e.part,
                tolerance: e.tolerance,
                origin: e.origin,
                least: Length::mm(e.range.low),
                most: Length::mm(e.range.high),
                share: part_of(own, width),
                variance_share: part_of(own * own, squares),
            }
        })
        .collect();
    // those that do as much stay in the order of the design
    shares.sort_by(|a, b| b.share.total_cmp(&a.share));
    let statistics = StackStatistics {
        mean: Length::mm(nominal + middle),
        sigma: Length::mm(sigma),
        three_sigma: Length::mm(3.0 * sigma),
    };
    (statistics, shares)
}
