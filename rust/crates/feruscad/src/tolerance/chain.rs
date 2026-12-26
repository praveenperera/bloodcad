//! Lengths that add up, each with its tolerance

use feruscad_kernel::trig::{atan2, hypot, sin};
use feruscad_kernel::{REACH, V3};
use feruscad_units::{Angle, Length};

use super::range::Range;
use super::report::{
    BoundMethod, Effect, Head, StackLimits, StackReport, StackWitness, Sum, ToleranceValue,
    compared,
};
use super::source::{OnLength, StackTolerance};
use crate::digest::{Digested, Digester};
use crate::fault::{Fault, FaultCode, Result};
use crate::name::Name;
use crate::part::Part;
use crate::place::Direction;
use crate::printer::Printer;

/// The most contributors of one stack
pub(super) const MOST_CONTRIBUTORS: usize = 100;

/// One length of a [`ToleranceChain`], with how far it may be off
#[derive(Clone, Debug, PartialEq)]
pub struct Contributor {
    name: Name,
    part: Option<Name>,
    nominal: Length,
    tolerance: StackTolerance,
    along: Direction,
    times: f64,
}

impl Contributor {
    /// A length that counts once. One below zero runs backward
    ///
    /// Its tolerance is always about the number as it stands, so `+0.2/-0` on a length of -10 mm gives
    /// from -10 to -9.8 mm. For a size that takes away from the chain, give it as the drawing has it
    /// and let it count backward with [`Contributor::times`]. That turns its tolerance around too, and
    /// 10 mm with `+0.2/-0` takes away from 10 to 10.2 mm
    ///
    /// Without [`Contributor::along`] it runs the way that the chain measures by default, along x
    pub fn new(name: &str, nominal: Length, tolerance: impl Into<StackTolerance>) -> Result<Self> {
        let name = Name::new(name)?;
        if !in_reach(nominal.in_mm()) {
            let reason = "its length is no number, or out of reach";
            return Err(Fault::new(
                FaultCode::OutOfReach,
                format!("contributor {name}"),
                reason,
            ));
        }
        Ok(Self {
            name,
            part: None,
            nominal,
            tolerance: tolerance.into(),
            along: Direction::X,
            times: 1.0,
        })
    }

    /// Its name
    pub fn name(&self) -> &Name {
        &self.name
    }

    /// Names the part that it is about, which the design then has to have
    #[must_use]
    pub fn of(self, part: &Part) -> Self {
        Self {
            part: Some(part.name().clone()),
            ..self
        }
    }

    /// The way that it runs, for a chain in space
    #[must_use]
    pub fn along(self, along: Direction) -> Self {
        Self { along, ..self }
    }

    /// How often it counts: -1 for a length that is taken away, 0.5 for a diameter of which only the
    /// radius matters. Its tolerance counts as often, so -1 also swaps its plus and its minus
    pub fn times(self, times: f64) -> Result<Self> {
        if !times.is_finite() || times == 0.0 || times.abs() > 1000.0 {
            let reason = "how often a length counts is a number up to 1000, and not zero";
            return Err(Fault::new(
                FaultCode::OutOfRange,
                format!("contributor {}, times", self.name),
                reason,
            ));
        }
        Ok(Self { times, ..self })
    }

    /// What it adds to the chain with its tolerance at zero, and what the tolerance adds to that
    fn seen(&self, measured: V3) -> (Range, Reached) {
        let own = self.along.0.vector();
        let nominal = Range::only(self.nominal.in_mm());
        let base = nominal.times(self.times).times_share(share(own, measured));
        let reached = match self.tolerance.on_length() {
            OnLength::Size(by) => {
                let range = by.times(self.times).times_share(share(own, measured));
                let is_turned = self.times * own.dot(measured) < 0.0;
                let ends = if is_turned {
                    [by.high, by.low]
                } else {
                    [by.low, by.high]
                };
                Reached {
                    range,
                    ends: ends.map(|x| ToleranceValue::Size(Length::mm(x))),
                }
            }
            OnLength::Shift(way, by) => {
                let range = by.times(self.times).times_share(share(way, measured));
                let is_turned = self.times * way.dot(measured) < 0.0;
                let ends = if is_turned {
                    [by.high, by.low]
                } else {
                    [by.low, by.high]
                };
                Reached {
                    range,
                    ends: ends.map(|x| ToleranceValue::Shift((way * x).into())),
                }
            }
            OnLength::Disc { around, radius } => {
                let beside = measured - around * around.dot(measured);
                let seen = beside.len();
                let by = self.times.abs() * radius * seen;
                let toward = if seen > ROUNDED {
                    beside * (radius / seen * self.times.signum())
                } else {
                    beside * 0.0
                };
                Reached {
                    range: if seen > ROUNDED {
                        grown(Range::around_zero(by), by)
                    } else {
                        Range::ZERO
                    },
                    ends: [-1.0, 1.0].map(|x| ToleranceValue::Shift((toward * x).into())),
                }
            }
            OnLength::Turn { around, degrees } => {
                let arm = own * (self.nominal.in_mm() * self.times);
                turned(arm, around, degrees, measured)
            }
        };
        (base, reached)
    }
}

/// Shares of unit vectors this small come from rounding
const ROUNDED: f64 = 1e-15;

/// What a tolerance adds, and its value at each end of that
struct Reached {
    range: Range,
    ends: [ToleranceValue; 2],
}

/// How much of a direction runs along another one. Rounding may put it off by a little, but for world
/// axes it is exact
fn share(way: V3, measured: V3) -> Range {
    let near = way.dot(measured);
    if near == 0.0 || near.abs() == 1.0 {
        Range::only(near)
    } else {
        Range::only(near).widened(4.0 * f64::EPSILON)
    }
}

impl Range {
    /// Times a share that is only known within a range
    fn times_share(self, share: Range) -> Self {
        if share.low == share.high {
            return self.times(share.low);
        }
        let (a, b) = (self.times(share.low), self.times(share.high));
        a.holding(b.low).holding(b.high)
    }
}

/// Wider by what a few steps of rounding can leave out of numbers of this size
fn grown(range: Range, size: f64) -> Range {
    range.widened(16.0 * f64::EPSILON * size)
}

/// What an arm loses and gains along the measured way as it turns by up to an angle
///
/// Around an axis, the arm along the way is `c + p cos t + q sin t`, which has its ends where the
/// angle does or where the arm points along or against the way
fn turned(arm: V3, around: V3, degrees: f64, measured: V3) -> Reached {
    let beside = arm - around * around.dot(arm);
    let (p, q) = (beside.dot(measured), around.cross(arm).dot(measured));
    let most = degrees.to_radians();
    let added = |angle: f64| {
        let sine = sin(angle);
        // the same as p * (cosine - 1), without the loss of digits
        let half = sin(angle / 2.0);
        q * sine - 2.0 * p * half * half
    };
    let peak = atan2(q, p);
    let peaks = [
        (peak, hypot(p, q) - p),
        (peak - std::f64::consts::PI, -hypot(p, q) - p),
        (peak + std::f64::consts::PI, -hypot(p, q) - p),
    ];
    let mut all = vec![(0.0, 0.0), (-most, added(-most)), (most, added(most))];
    all.extend(peaks.into_iter().filter(|(angle, _)| angle.abs() < most));
    let by_length = |a: &&(f64, f64), b: &&(f64, f64)| a.1.total_cmp(&b.1);
    let least = *all.iter().min_by(by_length).expect("it has its ends");
    let greatest = *all.iter().max_by(by_length).expect("it has its ends");
    let range = Range::new(least.1, greatest.1);
    Reached {
        range: if most == 0.0 {
            Range::ZERO
        } else {
            // the sum of the two parts beside the axis is never longer than this
            grown(range, 2.0 * arm.len())
        },
        ends: [least.0, greatest.0].map(|x| ToleranceValue::Turn(Angle::degrees(x.to_degrees()))),
    }
}

fn in_reach(mm: f64) -> bool {
    mm.abs() <= REACH
}

/// Lengths that add up to one, each with its own tolerance
///
/// The least and the most of a chain are proven: every tolerance counts at its worst, and both ends
/// are really reached. [`StackStatistics`](crate::StackStatistics) also estimates what most
/// assemblies come to
///
/// ```
/// # use feruscad::{Contributor, Length, PartTolerance, Printer, StackLimits, ToleranceChain, Verdict, mm};
/// let slot = Contributor::new("slot", mm(10.5), PartTolerance::bilateral(mm(0.1))?)?;
/// let tab = Contributor::new("tab", mm(10.0), PartTolerance::bilateral(mm(0.2))?)?.times(-1.0)?;
/// let chain = ToleranceChain::new("slot-gap", vec![slot, tab])?;
/// let found = chain.judged(StackLimits::at_least(mm(0.1))?, &Printer::unmeasured());
/// assert_eq!(found.verdict(), Verdict::Holds);
/// assert!((found.bound().expect("a chain has one").min - mm(0.2)).abs() < mm(1e-9));
/// # Ok::<(), feruscad::Fault>(())
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct ToleranceChain {
    name: Name,
    contributors: Vec<Contributor>,
    measured: Direction,
}

impl ToleranceChain {
    /// A chain along x. The names of its contributors differ
    pub fn new(name: &str, contributors: Vec<Contributor>) -> Result<Self> {
        let name = Name::new(name)?;
        check_names(&name, contributors.iter().map(|c| &c.name))?;
        for own in &contributors {
            let is_turn = matches!(own.tolerance.on_length(), OnLength::Turn { .. });
            if is_turn && own.nominal == Length::ZERO {
                let reason = "an angle does nothing to a length of zero";
                let subject = format!("contributor {}", own.name);
                return Err(Fault::new(FaultCode::BadOptions, subject, reason)
                    .hint("give the length of the arm that leans"));
            }
        }
        Ok(Self {
            name,
            contributors,
            measured: Direction::X,
        })
    }

    /// The same chain measured along another direction. Each length counts by how much of it runs
    /// that way
    #[must_use]
    pub fn measured_along(self, measured: Direction) -> Self {
        Self { measured, ..self }
    }

    /// Its name
    pub fn name(&self) -> &Name {
        &self.name
    }

    /// The parts that it names, each once
    pub(super) fn parts(&self) -> Vec<&Name> {
        let mut found: Vec<&Name> = Vec::new();
        for part in self.contributors.iter().filter_map(|c| c.part.as_ref()) {
            if !found.contains(&part) {
                found.push(part);
            }
        }
        found
    }

    /// Adds it up and compares it with limits. The printer only matters for the limits of a fit
    pub fn judged(&self, limits: impl Into<StackLimits>, printer: &Printer) -> StackReport {
        let measured = self.measured.0.vector();
        let (mut nominal, mut bound) = (Range::ZERO, Range::ZERO);
        let mut effects = Vec::with_capacity(self.contributors.len());
        let mut ends = Vec::with_capacity(self.contributors.len());
        for own in &self.contributors {
            let (base, reached) = own.seen(measured);
            nominal = nominal.plus(base);
            bound = bound.plus(base).plus(reached.range);
            effects.push(Effect {
                name: own.name.clone(),
                part: own.part.clone(),
                tolerance: own.tolerance.to_string(),
                origin: own.tolerance.origin(),
                range: reached.range,
            });
            ends.push((own.name.clone(), reached.ends));
        }
        let (statistics, shares) = compared(nominal.middle(), effects);
        let limits = limits.into().resolve(printer);
        let head = Head {
            name: self.name.clone(),
            parts: self.parts().into_iter().cloned().collect(),
            what: format!("the length of {}", self.name),
            limits,
        };
        let sum = Sum {
            nominal: nominal.middle(),
            bound,
            method: BoundMethod::IntervalSum,
            statistics,
            shares,
            assumptions: Vec::new(),
        };
        let witness = || {
            let is_low = limits.is_worse_at_low(bound);
            StackWitness {
                values: ends
                    .into_iter()
                    .map(|(name, [low, high])| (name, if is_low { low } else { high }))
                    .collect(),
                length: Length::mm(if is_low { bound.low } else { bound.high }),
                is_at_most: false,
                place: None,
            }
        };
        StackReport::of_exact(head, sum, witness)
    }
}

/// Requires some contributors, and not too many, with a name of its own for each
pub(super) fn check_names<'a>(
    stack: &Name,
    names: impl ExactSizeIterator<Item = &'a Name>,
) -> Result<()> {
    let count = names.len();
    if !(1..=MOST_CONTRIBUTORS).contains(&count) {
        let reason = format!(
            "a tolerance stack has from 1 to {MOST_CONTRIBUTORS} tolerances, and this one has {count}"
        );
        return Err(Fault::new(
            FaultCode::BadCount,
            format!("stack {stack}"),
            reason,
        ));
    }
    let mut seen = std::collections::HashSet::new();
    for name in names {
        if !seen.insert(name) {
            let reason = "two tolerances of one stack have this name";
            let subject = format!("stack {stack}, {name}");
            return Err(Fault::new(FaultCode::NameTaken, subject, reason));
        }
    }
    Ok(())
}

impl Digested for Contributor {
    fn digest_into(&self, d: &mut Digester) {
        let Self {
            name,
            part,
            nominal,
            tolerance,
            along,
            times,
        } = self;
        d.all(&[name, part, nominal, tolerance, along]);
        d.number(*times);
    }
}

impl Digested for ToleranceChain {
    fn digest_into(&self, d: &mut Digester) {
        let Self {
            name,
            contributors,
            measured,
        } = self;
        d.all(&[name, contributors, measured]);
    }
}
