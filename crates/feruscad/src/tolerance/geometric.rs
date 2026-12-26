//! Tolerances of two parts, on their real solids

use feruscad_kernel::trig::sin;
use feruscad_kernel::{self as kernel, ORIGIN, V3, check_budget, in_parallel};
use feruscad_units::{Angle, Length};

use super::chain::check_names;
use super::range::Range;
use super::report::{
    Effect, Head, NotProvenReason, ResolvedLimits, StackLimits, StackReport, StackSamples,
    StackWitness, Sum, ToleranceValue, Trial, compared,
};
use super::sample::{Chance, Value, between, corners};
use super::solids::{Apart, MEETING, apart, beside, round_ends, support};
use super::source::{OnSolid, StackTolerance};
use super::view::{Missed, Pair, Sample, Seen, View};
use crate::digest::{Digested, Digester};
use crate::fault::{Fault, FaultCode, Result};
use crate::name::Name;
use crate::part::Part;
use crate::place::{Axis, Direction};
use crate::printer::Printer;
use crate::text::{point_text, way_text};

/// The most that a design can ask for
const MOST_SAMPLES: usize = 10_000;

/// A gap, an offset or a step between two parts of a design, over all of their tolerances
///
/// It is measured on the solids of the parts, where the finished object has them. First a bound is
/// proven: no part moves farther than its tolerances add up to, and the facets of curves count too.
/// Where that settles nothing, combinations of the tolerances are tried on the solids. One that breaks
/// a limit fails the design, and if none does the answer is
/// [`NotClear`](crate::Verdict::NotClear), as trying proves nothing.
///
/// ```
/// # use feruscad::{GeometricStack, Part, PartTolerance, Point3, Requirement, Solid, StackLimits, mm};
/// # let cube = |x| Solid::block(mm(10.0), mm(10.0), mm(10.0), Point3::new(mm(x), mm(0.0), mm(0.0)));
/// # let (tray, lid) = (Part::new("tray", &cube(0.0)?)?, Part::new("lid", &cube(10.5)?)?);
/// let stack = GeometricStack::clearance("lid-gap", &tray, &lid, StackLimits::at_least(mm(0.1))?)?
///     .tolerance("lid-size", &lid, PartTolerance::bilateral(mm(0.1))?)?
///     .tolerance("tray-size", &tray, PartTolerance::bilateral(mm(0.2))?)?;
/// let rule: Requirement = stack.into();
/// # let _ = rule;
/// # Ok::<(), feruscad::Fault>(())
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct GeometricStack {
    name: Name,
    parts: [Name; 2],
    measure: Measure,
    limits: StackLimits,
    tolerances: Vec<Own>,
    samples: usize,
    seed: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Measure {
    /// The shortest distance between the two
    Clearance,
    /// How far the axis of the second one lies from that of the first, at the end of its round face
    Coaxial([Axis; 2]),
    /// How much farther the second one reaches along a direction
    Step(Direction),
}

/// A tolerance of one of the two parts
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Own {
    pub(super) name: Name,
    pub(super) side: Which,
    pub(super) tolerance: StackTolerance,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Which {
    First,
    Second,
}

impl Which {
    pub(super) fn of<T>(self, [first, second]: &[T; 2]) -> &T {
        match self {
            Self::First => first,
            Self::Second => second,
        }
    }

    /// 1 for the second part, and -1 for the first one
    pub(super) fn sign(self) -> f64 {
        match self {
            Self::First => -1.0,
            Self::Second => 1.0,
        }
    }
}

impl GeometricStack {
    /// How many combinations between the ends a stack tries unless it says otherwise
    pub const SAMPLES: usize = 64;

    fn new(
        name: &str,
        [first, second]: [&Part; 2],
        measure: Measure,
        limits: StackLimits,
    ) -> Result<Self> {
        let name = Name::new(name)?;
        if first.name() == second.name() {
            let reason = format!("it is about {} and itself", first.name());
            return Err(Fault::new(
                FaultCode::BadOptions,
                format!("stack {name}"),
                reason,
            ));
        }
        Ok(Self {
            name,
            parts: [first.name().clone(), second.name().clone()],
            measure,
            limits,
            tolerances: Vec::new(),
            samples: Self::SAMPLES,
            seed: 0,
        })
    }

    /// The gap between two parts. Take a [`Fit`](crate::Fit) for the limits to ask that the gap stays
    /// in its class
    ///
    /// A gap is never below zero: parts that touch and parts that overlap have none. So `Fit::Press`
    /// and distance limits below zero are refused. [`PartFit::press`](crate::PartFit::press) asks for an
    /// overlap, and a [`ToleranceChain`](crate::ToleranceChain) adds up how large it gets
    pub fn clearance(
        name: &str,
        first: &Part,
        second: &Part,
        limits: impl Into<StackLimits>,
    ) -> Result<Self> {
        let limits = limits
            .into()
            .for_distance(&format!("stack {name}, limits of a gap"))?;
        Self::new(name, [first, second], Measure::Clearance, limits)
    }

    /// The axis of a round face of the second part stays within `most` of the axis of one of the first
    /// part, over the whole length of its face
    ///
    /// Both axes are where the finished object has them. A part without a cylinder or cone around its
    /// axis gives no answer that holds. The size of a part does not move its axis, so only tolerances of
    /// a place or an angle count. An offset is never below zero, so neither is `most`
    pub fn coaxial(
        name: &str,
        (first, of_first): (&Part, impl Into<Axis>),
        (second, of_second): (&Part, impl Into<Axis>),
        most: Length,
    ) -> Result<Self> {
        let axes = [of_first.into(), of_second.into()];
        let limits = StackLimits::at_most(most)?
            .for_distance(&format!("stack {name}, limits of an offset"))?;
        Self::new(name, [first, second], Measure::Coaxial(axes), limits)
    }

    /// How much farther the second part reaches along a direction than the first one, such as the step
    /// between two tops. It is below zero where the second one ends first
    pub fn step(
        name: &str,
        first: &Part,
        second: &Part,
        along: Direction,
        limits: impl Into<StackLimits>,
    ) -> Result<Self> {
        Self::new(name, [first, second], Measure::Step(along), limits.into())
    }

    /// Adds a tolerance of one of the two parts, under a name of its own
    pub fn tolerance(
        mut self,
        name: &str,
        part: &Part,
        tolerance: impl Into<StackTolerance>,
    ) -> Result<Self> {
        let name = Name::new(name)?;
        let side = if *part.name() == self.parts[0] {
            Which::First
        } else if *part.name() == self.parts[1] {
            Which::Second
        } else {
            let reason = format!("it is about {} and {}", self.parts[0], self.parts[1]);
            let subject = format!("stack {}, tolerance of {}", self.name, part.name());
            return Err(Fault::new(FaultCode::UnknownPart, subject, reason));
        };
        self.tolerances.push(Own {
            name,
            side,
            tolerance: tolerance.into(),
        });
        check_names(&self.name, self.tolerances.iter().map(|own| &own.name))?;
        Ok(self)
    }

    /// How many combinations between the ends to try, at most 10,000, and a number that picks them. The
    /// same number always picks the same ones
    pub fn samples(self, count: usize, seed: u32) -> Result<Self> {
        if count > MOST_SAMPLES {
            let reason = format!("a stack tries at most {MOST_SAMPLES} combinations, not {count}");
            let subject = format!("stack {}, samples", self.name);
            return Err(Fault::new(FaultCode::BadCount, subject, reason));
        }
        Ok(Self {
            samples: count,
            seed: seed as usize,
            ..self
        })
    }

    /// Its name
    pub fn name(&self) -> &Name {
        &self.name
    }

    /// The two parts that it is about
    pub(super) fn parts(&self) -> [&Name; 2] {
        self.parts.each_ref()
    }

    /// Requires a tolerance, without which it would be a plain clearance. A design and
    /// [`ToleranceStack::judged`](crate::ToleranceStack::judged) ask this too, so it is for a caller that
    /// wants to know where the stack is made
    pub fn check(&self) -> Result<()> {
        check_names(&self.name, self.tolerances.iter().map(|own| &own.name))
    }

    fn what(&self) -> String {
        let [first, second] = &self.parts;
        match self.measure {
            Measure::Clearance => format!("the gap between {first} and {second}"),
            Measure::Coaxial(_) => {
                format!("the offset of the axis of {second} from that of {first}")
            }
            Measure::Step(along) => format!(
                "the step from {first} to {second} along {}",
                way_text(along.0)
            ),
        }
    }

    /// Judges it for a design that has both parts
    pub(super) fn judged(&self, parts: &[Part], printer: &Printer) -> StackReport {
        let head = Head {
            name: self.name.clone(),
            parts: self.parts.to_vec(),
            what: self.what(),
            limits: if matches!(self.measure, Measure::Clearance) {
                self.limits.resolve_distance(printer)
            } else {
                self.limits.resolve(printer)
            },
        };
        let [Some(first), Some(second)] = self
            .parts
            .each_ref()
            .map(|name| parts.iter().find(|p| p.name() == name))
        else {
            let reason = NotProvenReason::NoShape("the design lacks one of its parts".into());
            return StackReport::nothing(head, reason, None);
        };
        let pair = match Pair::of([first, second]) {
            Ok(pair) => pair,
            Err(missed) => return StackReport::nothing(head, missed.into(), None),
        };
        let choices: Vec<OnSolid> = self
            .tolerances
            .iter()
            .map(|own| own.tolerance.on_solid(*own.side.of(&pair.ups), printer))
            .collect();
        match self.view(&pair, &choices) {
            Ok(view) => self.judged_in(head, view),
            Err(missed) => {
                let error = pair.error();
                let breaks_limit = |high| {
                    head.limits
                        .missed_by(Range::new(f64::NEG_INFINITY, high))
                        .is_some()
                };
                let as_modeled = match missed {
                    Missed::Overlap(at) if error == 0.0 || breaks_limit(error) => {
                        Some(self.witness(&zeros(&choices), Range::new(0.0, error), Some(at)))
                    }
                    Missed::Meet(at) if breaks_limit(error + MEETING) => Some(self.witness(
                        &zeros(&choices),
                        Range::new(0.0, error + MEETING),
                        Some(at),
                    )),
                    _ => None,
                };
                StackReport::nothing(head, missed.into(), as_modeled)
            }
        }
    }

    /// Finds what is measured and how far each tolerance can move it
    fn view<'a>(
        &'a self,
        pair: &'a Pair,
        choices: &'a [OnSolid],
    ) -> std::result::Result<View<'a>, Missed> {
        check_budget()?;
        let seen = match self.measure {
            Measure::Clearance => match apart(&pair.solids[0], &pair.solids[1])? {
                Apart::Gap { first, second } => Seen::Gap { first, second },
                Apart::Meet(at) => return Err(Missed::Meet(at)),
                Apart::Overlap(at) => return Err(Missed::Overlap(at)),
                Apart::Unclear => {
                    return Err(Missed::Shape(
                        "nothing can tell whether the parts are apart as modeled".into(),
                    ));
                }
            },
            Measure::Coaxial(axes) => {
                let axes = axes.map(kernel::Axis::from);
                for (side, axis) in axes.iter().enumerate() {
                    if round_ends(&pair.solids[side], *axis).is_none() {
                        return Err(Missed::Shape(format!(
                            "{} has no round face around the axis along {} through {}",
                            self.parts[side],
                            way_text(axis.direction),
                            point_text(axis.through)
                        )));
                    }
                }
                let ends = round_ends(&pair.solids[1], axes[1]).expect("it was just found");
                Seen::Offset {
                    line: axes[0],
                    ends,
                }
            }
            Measure::Step(along) => Seen::Step {
                along: along.0.vector(),
                tops: [0, 1]
                    .map(|side| support(&pair.solids[side], &pair.facets[side], along.0.vector())),
            },
        };
        // an axis is where its face says, and the size of anything else rests on its facets
        if !matches!(seen, Seen::Offset { .. }) {
            let mut each = self.parts.iter().zip(&pair.facets);
            if let Some((part, _)) = each.find(|(_, facets)| !facets.most().is_finite()) {
                return Err(Missed::Curve(part.clone()));
            }
        }
        let most = self.most_moves(pair, choices, &seen);
        Ok(View::new(&self.tolerances, pair, choices, seen, most))
    }

    /// The farthest that each tolerance can take any point that matters, in mm
    ///
    /// Turns come before shifts, and a later turn has the longer arm that the ones before leave it
    fn most_moves(&self, pair: &Pair, choices: &[OnSolid], seen: &Seen) -> Vec<f64> {
        let mut most: Vec<f64> = choices
            .iter()
            .map(|on| match *on {
                OnSolid::Grow { by, .. } | OnSolid::Shift { by, .. } => by.most(),
                OnSolid::Disc { radius, .. } => radius,
                OnSolid::Turn { .. } => 0.0,
            })
            .collect();
        let of_side = |side: Which| {
            let rows = 0..self.tolerances.len();
            rows.filter(move |&i| self.tolerances[i].side == side)
        };
        let is_grown = |i: usize| matches!(choices[i], OnSolid::Grow { .. });
        let is_turn = |i: usize| matches!(choices[i], OnSolid::Turn { .. });
        let mut turn = |rows: Vec<usize>, points: &dyn Fn(kernel::Axis) -> f64, before: f64| {
            let mut before = before;
            for i in rows {
                if let OnSolid::Turn { axis, degrees } = choices[i] {
                    let half = sin(degrees.to_radians() / 2.0);
                    most[i] = 2.0 * (points(axis) + before) * half * (1.0 + 1e-12);
                    before += most[i];
                }
            }
            before
        };
        let sizes = |side: Which, wanted: &dyn Fn(usize) -> bool| -> f64 {
            let rows = of_side(side).filter(|&i| wanted(i));
            rows.map(|i| match choices[i] {
                OnSolid::Grow { by, .. } | OnSolid::Shift { by, .. } => by.most(),
                OnSolid::Disc { radius, .. } => radius,
                OnSolid::Turn { .. } => 0.0,
            })
            .sum()
        };
        match seen {
            Seen::Gap { .. } | Seen::Step { .. } => {
                for side in [Which::First, Which::Second] {
                    let solid = side.of(&pair.solids);
                    let far = |axis| farthest(solid.points().iter().copied(), axis);
                    // the shape behind the facets may be a little larger
                    let grown = sizes(side, &is_grown) + side.of(&pair.facets).most();
                    turn(of_side(side).collect(), &far, grown);
                }
            }
            // the ends move with their part, and then back by what the line does
            Seen::Offset { ends, .. } => {
                let far = |axis| farthest(ends.iter().copied(), axis);
                let mut before = turn(of_side(Which::Second).collect(), &far, 0.0);
                let is_moved = |i: usize| !is_grown(i) && !is_turn(i);
                before += sizes(Which::Second, &is_moved) + sizes(Which::First, &is_moved);
                let mut back: Vec<usize> = of_side(Which::First).collect();
                back.reverse();
                turn(back, &far, before);
            }
        }
        most
    }

    fn judged_in(&self, head: Head, mut view: View<'_>) -> StackReport {
        let nominal = view.nominal();
        let bounded = view.bounded();
        let effects = self
            .tolerances
            .iter()
            .zip(&bounded.effects)
            .map(|(own, &range)| Effect {
                name: own.name.clone(),
                part: Some(own.side.of(&self.parts).clone()),
                tolerance: own.tolerance.to_string(),
                origin: own.tolerance.origin(),
                range,
            })
            .collect();
        let (statistics, shares) = compared(nominal, effects);
        let sum = Sum {
            nominal,
            bound: bounded.bound,
            method: bounded.method,
            statistics,
            shares,
            assumptions: self.assumptions(&view),
        };
        let limits = head.limits;
        let zeros = zeros(view.choices);
        let place = view.place();
        let as_modeled = || self.witness(&zeros, Range::only(nominal), Some(place));
        let requires_separation = matches!(self.measure, Measure::Clearance);
        StackReport::of_bound(head, sum, requires_separation, as_modeled, || {
            self.tried(&mut view, limits, &zeros)
        })
    }

    /// What the bound takes for granted about the solids
    fn assumptions(&self, view: &View<'_>) -> Vec<String> {
        let mut found = Vec::new();
        if matches!(view.seen, Seen::Offset { .. }) {
            return found;
        }
        let is_size = |on: &OnSolid| matches!(on, OnSolid::Grow { by, .. } if *by != Range::ZERO);
        if view.choices.iter().any(is_size) {
            found.push("each point of a surface moves by no more than its tolerance, so a sharp corner grows round. Where flat faces move out as a whole, their corner reaches farther than that".into());
        }
        for (part, facets) in self.parts.iter().zip(&view.pair.facets) {
            if facets.is_mesh() {
                found.push(format!("the triangles of {part} are its exact shape where nobody recorded what they follow, as for a mesh from a file or a thread, up to the digits of its points"));
            }
        }
        found
    }

    /// Tries combinations, or says why that ended early
    fn tried(&self, view: &mut View<'_>, limits: ResolvedLimits, zeros: &[Value]) -> Trial {
        if let Err(missed) = view.part_layers(&self.parts) {
            return Trial::Stopped(missed.into());
        }
        let mut chance = Chance::new(self.seed as u64);
        let picks = view.picks();
        let ends = corners(&picks, |i, value| view.closing(i, value), &mut chance);
        let first_random = 1 + ends.len();
        let mut all = vec![zeros.to_vec()];
        all.extend(ends);
        all.extend(between(&picks, self.samples, &mut chance));
        let found: std::result::Result<Vec<Sample>, Missed> =
            in_parallel(&all, |values| view.sample(values))
                .into_iter()
                .collect();
        let found = match found.and_then(|found| Ok(check_budget().map(|()| found)?)) {
            Ok(found) => found,
            Err(missed) => return Trial::Stopped(missed.into()),
        };
        // both ends count where only a range is known, so a combination that breaks a limit is never
        // outside of what was observed
        let mut observed = Range::new(f64::INFINITY, f64::NEG_INFINITY);
        let (mut corners_checked, mut random_samples, mut unclear_samples) = (0, 0, 0);
        for (row, own) in found.iter().enumerate() {
            if !own.is_clear() {
                unclear_samples += 1;
                continue;
            }
            observed = observed.holding(own.length.low).holding(own.length.high);
            if row >= first_random {
                random_samples += 1;
            } else if row > 0 {
                corners_checked += 1;
            }
        }
        let worst = all
            .iter()
            .zip(&found)
            .filter_map(|(values, own)| {
                let miss = if own.overlaps {
                    f64::INFINITY
                } else {
                    limits.missed_by(own.range)?
                };
                Some((miss, values, own))
            })
            // the first of those that are as bad
            .reduce(|worst, next| if next.0 > worst.0 { next } else { worst });
        let samples = StackSamples {
            observed_min: Length::mm(observed.low),
            observed_max: Length::mm(observed.high),
            corners_checked,
            random_samples,
            unclear_samples,
        };
        let witness = worst.map(|(_, values, own)| self.witness(values, own.length, own.place));
        Trial::Done(samples, witness)
    }

    /// A combination that breaks a limit, with what is known about its length
    fn witness(&self, values: &[Value], length: Range, place: Option<V3>) -> StackWitness {
        let told = |(own, value): (&Own, &Value)| {
            let value = match *value {
                Value::Grow(by) => ToleranceValue::Size(Length::mm(own.tolerance.as_written(by))),
                Value::Shift(by) => ToleranceValue::Shift(by.into()),
                Value::Turn(by) => ToleranceValue::Turn(Angle::degrees(by)),
            };
            (own.name.clone(), value)
        };
        StackWitness {
            values: self.tolerances.iter().zip(values).map(told).collect(),
            length: Length::mm(length.high),
            is_at_most: length.low < length.high,
            place: place.map(Into::into),
        }
    }
}

/// The combination with every tolerance at zero
fn zeros(choices: &[OnSolid]) -> Vec<Value> {
    let zero = |on: &OnSolid| match on {
        OnSolid::Grow { .. } => Value::Grow(0.0),
        OnSolid::Shift { .. } | OnSolid::Disc { .. } => Value::Shift(ORIGIN),
        OnSolid::Turn { .. } => Value::Turn(0.0),
    };
    choices.iter().map(zero).collect()
}

/// The distance of the farthest point from an axis
fn farthest(points: impl Iterator<Item = V3>, axis: kernel::Axis) -> f64 {
    let way = axis.direction.vector();
    let each = points.map(|p| beside(p - axis.through, way).len());
    each.fold(0.0, f64::max)
}

impl Digested for Own {
    fn digest_into(&self, d: &mut Digester) {
        let Self {
            name,
            side,
            tolerance,
        } = self;
        name.digest_into(d);
        d.text(match side {
            Which::First => "first",
            Which::Second => "second",
        });
        tolerance.digest_into(d);
    }
}

impl Digested for Measure {
    fn digest_into(&self, d: &mut Digester) {
        match self {
            Self::Clearance => d.text("clearance"),
            Self::Coaxial(axes) => {
                d.text("coaxial");
                axes.digest_into(d);
            }
            Self::Step(along) => {
                d.text("step");
                along.digest_into(d);
            }
        }
    }
}

impl Digested for GeometricStack {
    fn digest_into(&self, d: &mut Digester) {
        let Self {
            name,
            parts,
            measure,
            limits,
            tolerances,
            samples,
            seed,
        } = self;
        d.all(&[name, parts, measure, limits, tolerances, samples, seed]);
    }
}
