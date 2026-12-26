//! What a filament is known to take, for one question
//!
//! A [`Limit`] has no other maker than the functions here. Each measurement is first weighed against
//! the question: whether the part takes at least as much, at most as much, or whether it only counts
//! against the part. What cannot carry an answer ends in a [`Gap`] that says why, and a low value
//! counts even then

use feruscad_units::{Positive, Pressure};

use crate::answer::Assumption;
use crate::careful::{
    BARS, USUAL_BARS, Worth, averages, careful_end, lowest, spread_behind, stiffest_end, two_thirds,
};
use crate::decide::LimitRange;
use crate::evidence::{
    Endured, Known, LineWay, Meaning, Measurement, Outcome, PrintSettings, Property, Pulled,
    Reading, Specimen, Spread, Temperature, Treated, Values, Water, WhoseData,
};
use crate::gap::{Gap, Need, Unfit, UnfitData};
use crate::profile::{Product, Profile, ProfileKind};
use crate::question::{Lasts, Lines, Service};

/// Standards that also set how warm the laboratory is
const SET_THE_HEAT: [&str; 4] = ["ISO 527", "ISO 178", "ASTM D638", "ASTM D790"];

/// How many degrees a laboratory may be off
const HEAT_OFF: f64 = 2.0;

/// The stress that a filament is known to take, in MPa, with the measurements that say so
#[derive(Clone, Debug, PartialEq)]
pub struct Limit {
    range: LimitRange,
    known: Basis,
}

/// How stiff a printed filament is known to be, in MPa, with the measurements that say so
#[derive(Clone, Debug, PartialEq)]
pub struct Stiffness {
    least: f64,
    most: Option<f64>,
    known: Basis,
}

/// What a limit rests on
#[derive(Clone, Debug, Default, PartialEq)]
struct Basis {
    evidence: Vec<Measurement>,
    assumptions: Vec<Assumption>,
    gaps: Vec<Gap>,
}

impl Basis {
    fn add(&mut self, other: Self) {
        self.evidence.extend(other.evidence);
        self.gaps.extend(other.gaps);
        for assumption in other.assumptions {
            self.assume(assumption);
        }
    }

    fn assume(&mut self, assumption: Assumption) {
        if !self.assumptions.contains(&assumption) {
            self.assumptions.push(assumption);
        }
    }
}

impl Limit {
    /// The careful end is the lowest one that any test gives, as far as nobody knows that the part has
    /// it easier than the bars. The other one is the average of bars that were like the part, and
    /// the largest number there is if there are none
    pub fn range(&self) -> LimitRange {
        self.range
    }

    /// Whether a part may hold by it. Otherwise it only tells what breaks, and [`gaps`](Self::gaps)
    /// says why
    pub fn carries(&self) -> bool {
        self.known.gaps.is_empty()
    }

    /// What is missing for a part to hold by it
    pub fn gaps(&self) -> &[Gap] {
        &self.known.gaps
    }

    /// The measurements that it rests on. Never empty
    pub fn evidence(&self) -> &[Measurement] {
        &self.known.evidence
    }

    /// What it takes for granted about them
    pub fn assumptions(&self) -> &[Assumption] {
        &self.known.assumptions
    }
}

impl Stiffness {
    /// The least that counts, by the same rules as the careful end of a [`Limit`]
    pub fn least(&self) -> f64 {
        self.least
    }

    /// The most that counts: the greatest of 1.5 times the average, the average plus three times the
    /// spread, and the stiffest bar. Nothing if the bars may have been softer than the part or their
    /// spread is not known
    pub fn most(&self) -> Option<f64> {
        self.most
    }

    /// Whether a part may hold by it
    pub fn carries(&self) -> bool {
        self.known.gaps.is_empty()
    }

    /// What is missing for a part to hold by it
    pub fn gaps(&self) -> &[Gap] {
        &self.known.gaps
    }

    /// The measurements that it rests on. Never empty
    pub fn evidence(&self) -> &[Measurement] {
        &self.known.evidence
    }

    /// What it takes for granted about them
    pub fn assumptions(&self) -> &[Assumption] {
        &self.known.assumptions
    }
}

/// Which bars tell something
#[derive(Clone, Copy, PartialEq, Eq)]
enum Wanted {
    /// For lines that run across each other, from bars like that or with all lines square to the pull,
    /// which take less
    Crossed,
    /// The same from bars whose lines all ran along the pull, or in an unknown way. They may have taken
    /// more than the part
    AnyLines,
    AcrossLayers,
}

impl Wanted {
    /// Nothing for bars that were pulled in a way that tells nothing about this one
    fn weigh(self, m: &Measurement) -> Option<(Worth, Option<Unfit>)> {
        // nobody confirmed what it says about its direction either
        if !is_found(m) {
            return Some((Worth::UNKNOWN, Some(Unfit::NotFound)));
        }
        let lines = match (self, m.property.pulled()) {
            (_, Pulled::NotSaid) => return Some((Worth::UNKNOWN, Some(Unfit::NoDirection))),
            (Self::AcrossLayers, Pulled::AcrossLayers) => return Some((Worth::SAME, None)),
            (Self::AcrossLayers, Pulled::InLayers(_)) => {
                return Some((Worth::BETTER, Some(Unfit::InLayers)));
            }
            (Self::Crossed | Self::AnyLines, Pulled::InLayers(lines)) => lines,
            _ => return None,
        };
        let worth = match lines {
            Known::Is(LineWay::Crossed) => Worth::SAME,
            Known::Is(LineWay::Square) => Worth::NOT_BETTER,
            Known::Is(LineWay::Along) => Worth::BETTER,
            Known::NotSaid => Worth::UNKNOWN,
        };
        let reason = (!worth.is_floor).then(|| Unfit::OtherLines(lines.clone()));
        Some((worth, reason))
    }

    fn need(self, lasts: Lasts) -> Need {
        match (self, lasts) {
            (Self::AcrossLayers, Lasts::Moment) => Need::AcrossLayers,
            (Self::AcrossLayers, Lasts::For(_)) => Need::AcrossLayersFor(lasts),
            (_, Lasts::Moment) => Need::InLayers(LineWay::Crossed),
            (_, Lasts::For(_)) => Need::InLayersFor(LineWay::Crossed, lasts),
        }
    }
}

/// A measurement beside a question
struct Weighed<'a> {
    of: &'a Measurement,
    worth: Worth,
    /// The same, but for the heat of the test
    in_any_heat: Worth,
    /// How warm the bars were, in degrees Celsius, if that was warmer than the part gets
    warmer: Option<f64>,
    /// Why no part holds by it
    reasons: Vec<Unfit>,
    assumptions: Vec<Assumption>,
}

impl<'a> Weighed<'a> {
    fn new(of: &'a Measurement) -> Self {
        Self {
            of,
            worth: Worth::SAME,
            in_any_heat: Worth::SAME,
            warmer: None,
            reasons: Vec::new(),
            assumptions: Vec::new(),
        }
    }

    fn is(&mut self, worth: Worth, reason: impl Into<Option<Unfit>>) {
        self.worth = self.worth.and(worth);
        self.in_any_heat = self.in_any_heat.and(worth);
        self.reasons.extend(reason.into());
    }

    /// The bars were warmer than the part gets, and still took what they took
    fn was_warmer(&mut self, heat: Temperature) {
        self.worth = self.worth.and(Worth::WORSE);
        self.warmer = Some(heat.in_celsius());
    }

    /// The bars may have taken more only since their lines ran in a better or an unknown way
    fn allow_lines(&mut self) -> Option<Known<LineWay>> {
        let at = self
            .reasons
            .iter()
            .position(|r| matches!(r, Unfit::OtherLines(_)))?;
        let Unfit::OtherLines(lines) = self.reasons.remove(at) else {
            return None;
        };
        self.worth.is_floor = self.reasons.is_empty();
        self.worth.is_ceiling = false;
        Some(lines)
    }

    /// Everything that is said to be other than in the part, with its heat, also where the part has it
    /// easier
    fn differences(&self, service: &Service) -> Vec<Unfit> {
        let mut all = self.reasons.clone();
        // nobody confirmed the rest of what it says
        if !is_found(self.of) {
            return all;
        }
        if let Pulled::InLayers(lines) = self.of.property.pulled()
            && *lines == Known::Is(LineWay::Square)
        {
            all.push(Unfit::OtherLines(lines.clone()));
        }
        let (asked, tested) = (service.water.said().copied(), self.of.water.said().copied());
        if let (Some(asked @ Water::Dry), Some(Water::Damp)) = (asked, tested) {
            let tested = self.of.water.clone();
            all.push(Unfit::OtherWater { asked, tested });
        }
        if let Known::Is(Specimen::Printed(settings)) = &self.of.specimen
            && let Known::Is(filled @ ..100) = settings.filled_percent
        {
            all.push(Unfit::NotSolid(filled));
        }
        if self.of.temperature != Known::Is(service.warmest) {
            all.push(Unfit::OtherHeat {
                asked: service.warmest,
                tested: self.of.temperature.clone(),
            });
        }
        all
    }

    fn unfit(&self) -> UnfitData {
        UnfitData {
            source: self.of.source.clone(),
            reasons: self.reasons.clone(),
        }
    }

    fn settings(&self) -> &PrintSettings {
        match &self.of.specimen {
            Known::Is(Specimen::Printed(settings)) => settings,
            _ => &PrintSettings::NOT_SAID,
        }
    }
}

/// The numbers of one test with several bars
struct Numbers {
    careful: f64,
    average: f64,
    /// The stiffest that these bars may be, if their spread is known
    stiffest: Option<f64>,
}

/// What came out of all pulls of one kind
struct Pulls {
    careful: f64,
    /// The highest average of bars that take no less than the part
    most: Option<f64>,
    known: Basis,
}

/// Which property is asked for
#[derive(Clone, Copy, PartialEq, Eq)]
enum What {
    Strength,
    Stiffness,
}

impl What {
    fn of(self, property: &Property) -> Option<&Values<Pressure>> {
        match (self, property) {
            (Self::Strength, Property::Strength(_, values))
            | (Self::Stiffness, Property::Stiffness(_, values)) => Some(values),
            _ => None,
        }
    }
}

impl Profile {
    /// What the plastic takes in the plane of the layers, for lines that run this way in the part
    ///
    /// Lines that all run one way hold together sideways no better than layers do, so the limit of
    /// layers counts for them
    pub fn strength_in_layers(&self, lines: Lines, service: &Service) -> Result<Limit, Gap> {
        match lines {
            Lines::Crossed => self.strength(Wanted::Crossed, service),
            Lines::OneWay => {
                let Limit { range, known } = self.strength_across_layers(service)?;
                // along its lines a part may take far more, so this does not tell when it breaks
                let range = LimitRange::new(range.careful(), f64::MAX).unwrap_or(range);
                Ok(Limit { range, known })
            }
        }
    }

    /// How much pull layers take from each other
    pub fn strength_across_layers(&self, service: &Service) -> Result<Limit, Gap> {
        self.strength(Wanted::AcrossLayers, service)
    }

    /// How stiff a part is in the plane of its layers when the load comes
    pub fn stiffness(&self, lines: Lines, service: &Service) -> Result<Stiffness, Gap> {
        let wanted = match lines {
            Lines::Crossed => Wanted::Crossed,
            Lines::OneWay => Wanted::AcrossLayers,
        };
        let need = |gap: Gap| match gap {
            Gap::Evidence { unfit, .. } => Gap::Evidence {
                need: Need::Stiffness,
                unfit,
            },
            other => other,
        };
        let found = self.pulls(What::Stiffness, wanted, service).map_err(need)?;
        // the stiffest that a part may be along its lines is that of bars like it, or with all lines
        // along the pull
        let mut ceilings: Vec<(Weighed, Option<Numbers>)> = (self.measurements().iter())
            .filter_map(|m| self.weigh(What::Stiffness, Wanted::AnyLines, m, service))
            .collect();
        admit_heat(&mut ceilings);
        let mut most: Option<(f64, usize)> = None;
        let mut is_unbounded = false;
        for (i, (w, numbers)) in ceilings.iter().enumerate() {
            if !w.worth.is_ceiling {
                continue;
            }
            let Some(stiffest) = numbers.as_ref().and_then(|n| n.stiffest) else {
                is_unbounded = true;
                continue;
            };
            if most.is_none_or(|(best, _)| stiffest > best) {
                most = Some((stiffest, i));
            }
        }
        let mut known = found.known;
        known.gaps = known.gaps.into_iter().map(need).collect();
        let most = if is_unbounded {
            None
        } else {
            most.filter(|&(most, _)| most >= found.careful)
                .map(|(most, i)| {
                    let (w, _) = &ceilings[i];
                    if !known.evidence.contains(w.of) {
                        known.evidence.push(w.of.clone());
                    }
                    for assumption in &w.assumptions {
                        known.assume(assumption.clone());
                    }
                    most
                })
        };
        Ok(Stiffness {
            least: found.careful,
            most,
            known,
        })
    }

    fn strength(&self, wanted: Wanted, service: &Service) -> Result<Limit, Gap> {
        let Pulls {
            mut careful,
            most,
            mut known,
        } = self.pulls(What::Strength, wanted, service)?;
        if let Lasts::For(_) = service.lasts {
            let (carried, tests) = self.carried(wanted, service)?;
            careful = careful.min(carried);
            known.add(tests);
        }
        let range = LimitRange::new(careful, most.unwrap_or(f64::MAX).max(careful));
        range
            .map(|range| Limit { range, known })
            .ok_or(Gap::Evidence {
                need: wanted.need(service.lasts),
                unfit: Vec::new(),
            })
    }

    /// Everything that keeps one measurement from standing for a part, and its numbers. Nothing if it
    /// is of another kind
    fn weigh<'a>(
        &self,
        what: What,
        wanted: Wanted,
        m: &'a Measurement,
        service: &Service,
    ) -> Option<(Weighed<'a>, Option<Numbers>)> {
        let values = what.of(&m.property)?;
        let (worth, reason) = wanted.weigh(m)?;
        let mut w = Weighed::new(m);
        w.is(worth, reason);
        self.compare(&mut w, service);
        let numbers = numbers(&mut w, values);
        Some((w, numbers))
    }

    /// What bars take when they are pulled once
    fn pulls(&self, what: What, wanted: Wanted, service: &Service) -> Result<Pulls, Gap> {
        let mut all: Vec<(Weighed, Option<Numbers>)> = (self.measurements().iter())
            .filter_map(|m| self.weigh(what, wanted, m, service))
            .collect();
        admit_heat(&mut all);
        let gap = || Gap::Evidence {
            need: wanted.need(Lasts::Moment),
            unfit: all
                .iter()
                .filter(|w| !w.0.reasons.is_empty())
                .map(|w| w.0.unfit())
                .collect(),
        };
        let found = sum_up(&all, wanted);
        if wanted != Wanted::Crossed || found.as_ref().is_some_and(|f| f.known.gaps.is_empty()) {
            return found.ok_or_else(gap);
        }
        // bars with their lines along the pull, or in an unknown way, may be stronger than the part. No
        // way of the lines is weaker than the layers are, so the lower of both counts
        let mut any: Vec<(Weighed, Option<Numbers>)> = (self.measurements().iter())
            .filter_map(|m| self.weigh(what, Wanted::AnyLines, m, service))
            .map(|(mut w, numbers)| {
                if let Some(lines) = w.allow_lines() {
                    w.assumptions.push(Assumption::LinesNotLikeThePart(lines));
                }
                (w, numbers)
            })
            .collect();
        admit_heat(&mut any);
        let any = sum_up(&any, Wanted::AnyLines).filter(|f| f.known.gaps.is_empty());
        let across = self.pulls(what, Wanted::AcrossLayers, service);
        if let (Some(any), Ok(across)) = (any, across)
            && across.known.gaps.is_empty()
        {
            let mut known = any.known;
            known.add(across.known);
            return Ok(Pulls {
                careful: any.careful.min(across.careful),
                most: found.and_then(|f| f.most),
                known,
            });
        }
        found.ok_or_else(gap)
    }

    /// The most that bars are known to carry for as long as asked, divided by 1.5
    fn carried(&self, wanted: Wanted, service: &Service) -> Result<(f64, Basis), Gap> {
        let first = self.carried_by(wanted, service);
        if wanted != Wanted::Crossed || first.is_ok() {
            return first;
        }
        let any = self.carried_by(Wanted::AnyLines, service);
        let across = self.carried_by(Wanted::AcrossLayers, service);
        match (any, across) {
            (Ok((any, mut known)), Ok((across, more))) => {
                known.add(more);
                Ok((any.min(across), known))
            }
            _ => first,
        }
    }

    fn carried_by(&self, wanted: Wanted, service: &Service) -> Result<(f64, Basis), Gap> {
        let Lasts::For(asked) = service.lasts else {
            return Ok((f64::INFINITY, Basis::default()));
        };
        let mut known = Basis::default();
        let mut unfit = Vec::new();
        // each way of printing with its best test
        let mut ways: Vec<(Way, Option<(Endured, &Measurement)>)> = Vec::new();
        let mut broke: Option<f64> = None;
        for m in self.measurements() {
            let Property::Endured(_, test) = &m.property else {
                continue;
            };
            let Some((worth, reason)) = wanted.weigh(m) else {
                continue;
            };
            let mut w = Weighed::new(m);
            w.is(worth, reason);
            // first what tells whether it is about this product and this way of printing at all
            self.compare_product(&mut w);
            let is_product = w.worth.is_floor
                || wanted == Wanted::AnyLines && {
                    let lines = w.allow_lines();
                    let is_lines = lines.is_some() && w.worth.is_floor;
                    w.assumptions
                        .extend(lines.map(Assumption::LinesNotLikeThePart));
                    is_lines
                };
            self.compare_bars(&mut w, service);
            // bars that broke are as good against the part as bars that held are for it, so nothing in
            // which they differ sets them aside. It is only shown
            let broke_unlike = w.differences(service);
            self.compare_heat(&mut w, service);
            let settings = w.settings().clone();
            let is_way = settings.is_way(&service.way);
            if !is_way {
                w.is(Worth::UNKNOWN, Unfit::OtherWay(settings.clone()));
            }
            if test.outcome == Outcome::Broke {
                if test.time.get() > asked.get() {
                    continue;
                }
                let is_ours = !matches!(m.of, WhoseData::Another(_));
                let is_set_aside = is_found(m) && settings.is_other_way(&service.way);
                if is_ours && is_set_aside {
                    known.assume(Assumption::SetAside(m.source.clone()));
                } else if is_ours {
                    let stress = test.stress.get().in_mpa();
                    broke = Some(broke.map_or(stress, |least| least.min(stress)));
                    known.evidence.push(m.clone());
                    if !broke_unlike.is_empty() {
                        known.assume(Assumption::BrokeUnlikeThePart(UnfitData {
                            source: m.source.clone(),
                            reasons: broke_unlike,
                        }));
                    }
                }
                w.is(Worth::UNKNOWN, Unfit::Broke);
            } else if test.time.get() < asked.get() {
                w.is(Worth::UNKNOWN, Unfit::TooShort);
            }
            if is_product && is_way && is_state_open(m, service) {
                let own = Way::of(m);
                let at = ways.iter().position(|(way, _)| *way == own);
                let at = at.unwrap_or_else(|| {
                    ways.push((own, None));
                    ways.len() - 1
                });
                let is_better =
                    |best: &(Endured, &Measurement)| best.0.stress.get() < test.stress.get();
                if w.worth.is_floor && ways[at].1.as_ref().is_none_or(is_better) {
                    ways[at].1 = Some((*test, m));
                    for assumption in w.assumptions.drain(..) {
                        known.assume(assumption);
                    }
                }
            }
            if !w.reasons.is_empty() {
                unfit.push(w.unfit());
            }
        }
        // a way that is known and was never tested so long says that nobody knows
        let held: Option<Vec<(Endured, &Measurement)>> =
            ways.iter().map(|(_, best)| *best).collect();
        let Some(held) = held.filter(|held| !held.is_empty()) else {
            return Err(Gap::Evidence {
                need: wanted.need(service.lasts),
                unfit,
            });
        };
        // so does any other way that a source of the product names, whatever else keeps that source from
        // carrying an answer, unless it may be one of those which held so long
        for m in self.measurements() {
            let mut w = Weighed::new(m);
            self.compare_product(&mut w);
            let settings = w.settings();
            let is_open = w.worth.is_against && !settings.is_other_way(&service.way);
            let is_tested = |(_, held): &(Endured, &Measurement)| {
                !Weighed::new(held).settings().is_other_way(settings)
            };
            if is_open && !held.iter().any(is_tested) {
                unfit.push(UnfitData {
                    source: m.source.clone(),
                    reasons: vec![Unfit::NeverHeldSoLong(settings.clone())],
                });
                return Err(Gap::Evidence {
                    need: wanted.need(service.lasts),
                    unfit,
                });
            }
        }
        let mut least = broke.unwrap_or(f64::INFINITY);
        for (test, _) in &held {
            least = least.min(test.stress.get().in_mpa());
        }
        if service.way.is_silent() {
            let ways = ways.iter().map(|(way, _)| way.settings.clone()).collect();
            known.assume(Assumption::TestedWays(ways));
        }
        known
            .evidence
            .extend(held.into_iter().map(|(_, m)| m.clone()));
        Ok((two_thirds(least), known))
    }

    fn compare(&self, w: &mut Weighed, service: &Service) {
        self.compare_product(w);
        self.compare_bars(w, service);
        self.compare_heat(w, service);
    }

    /// Whether it is of the same product
    fn compare_product(&self, w: &mut Weighed) {
        let (variant, grade, revision) = match &w.of.of {
            WhoseData::Another(name) => {
                return w.is(Worth::NOTHING, Unfit::OtherProduct(name.clone()));
            }
            WhoseData::TheLine { grade, revision } => (None, grade, revision),
            WhoseData::ThisLine {
                variant,
                grade,
                revision,
            } => (Some(variant), grade, revision),
        };
        let product: &Product = match self.kind() {
            // a mixture has no variants, and says that it is one in every answer
            ProfileKind::Generic(_) => return,
            ProfileKind::Published(product) | ProfileKind::Users(product) => product,
        };
        // a grade that only one side names is another one, as nobody knows
        if !is_same_name(&product.grade, grade) {
            let reason = Unfit::OtherGrade {
                asked: product.grade.clone(),
                tested: grade.clone(),
            };
            w.is(Worth::UNKNOWN, reason);
        }
        if !is_same_name(&product.revision, revision) {
            let reason = Unfit::OtherRevision {
                asked: product.revision.clone(),
                tested: revision.clone(),
            };
            w.is(Worth::UNKNOWN, reason);
        }
        match variant {
            None if product.variant.said().is_some() => {
                w.assumptions.push(Assumption::MeasuredOnTheLine);
            }
            None => {}
            Some(tested) if tested.said().is_none() || !is_same_name(&product.variant, tested) => {
                let reason = Unfit::OtherVariant {
                    asked: product.variant.clone(),
                    tested: tested.clone(),
                };
                w.is(Worth::UNKNOWN, reason);
            }
            Some(_) => {}
        }
    }

    /// Whether the bars were made like the part
    fn compare_bars(&self, w: &mut Weighed, service: &Service) {
        // nobody confirmed what it says about the bars, so no word of it sets it aside
        if !is_found(w.of) {
            return;
        }
        match &w.of.specimen {
            Known::Is(Specimen::Printed(settings)) => {
                let worth = match settings.filled_percent {
                    Known::Is(100) => Worth::SAME,
                    _ => Worth::NOT_BETTER,
                };
                w.is(worth, None);
                if worth != Worth::SAME {
                    let filled = settings.filled_percent.clone();
                    w.assumptions.push(Assumption::BarsNotSolid(filled));
                }
            }
            Known::Is(Specimen::Molded | Specimen::Bulk) | Known::NotSaid => {
                w.is(Worth::UNKNOWN, Unfit::NotPrinted);
            }
        }
        if w.of.treated != Known::Is(service.treated.clone()) {
            let reason = Unfit::OtherTreatment {
                asked: service.treated.clone(),
                tested: w.of.treated.clone(),
            };
            w.is(Worth::UNKNOWN, reason);
        }
        // a plastic that takes water is damp in a part, unless somebody says that it stays dry
        let asked = (service.water.said().copied()).or(self.takes_water().map(|_| Water::Damp));
        if let Some(asked) = asked {
            let tested = w.of.water.clone();
            let worth = match (asked, tested.said()) {
                (Water::Damp, Some(Water::Damp)) | (Water::Dry, Some(Water::Dry)) => Worth::SAME,
                (Water::Damp, Some(Water::Dry)) => Worth::BETTER,
                (Water::Damp, None) => Worth::UNKNOWN,
                // water only makes a print weaker and softer
                (Water::Dry, Some(Water::Damp) | None) => Worth::NOT_BETTER,
            };
            w.is(
                worth,
                (!worth.is_floor).then_some(Unfit::OtherWater { asked, tested }),
            );
        } else if w.of.water == Known::Is(Water::Damp) {
            // nobody has shown that water makes this plastic any weaker
            w.is(Worth::NOT_BETTER, None);
        }
    }

    /// Whether the bars were as warm as the part gets
    fn compare_heat(&self, w: &mut Weighed, service: &Service) {
        if !is_found(w.of) {
            return;
        }
        let mut tested = w.of.temperature.clone();
        let standard = w.of.method.said().filter(|method| {
            SET_THE_HEAT.iter().any(|name| names(method, name))
                && !matches!(w.of.property, Property::Endured(..))
        });
        if let (Known::NotSaid, Some(standard)) = (&tested, standard) {
            tested = Known::Is(Temperature::ROOM);
            w.assumptions
                .push(Assumption::HeatByStandard(standard.clone()));
        }
        let asked = service.warmest;
        let too_cold = |tested| Unfit::TooCold { asked, tested };
        match tested {
            Known::NotSaid => w.is(Worth::UNKNOWN, too_cold(tested)),
            Known::Is(heat) if heat < asked => w.is(Worth::BETTER, too_cold(tested)),
            Known::Is(heat) if heat.in_celsius() > asked.in_celsius() + HEAT_OFF => {
                w.was_warmer(heat);
            }
            Known::Is(_) => {}
        }
    }
}

/// Whether a text names this standard, and not one whose number only begins with the same digits
fn names(text: &str, standard: &str) -> bool {
    let mut ends = (text.match_indices(standard)).map(|(at, _)| at + standard.len());
    ends.any(|at| !text[at..].starts_with(|c: char| c.is_ascii_alphanumeric()))
}

/// Without the case of letters and the spaces around
fn is_same_name(a: &Known<String>, b: &Known<String>) -> bool {
    let plain = |name: &Known<String>| name.said().map(|n| n.trim().to_lowercase());
    plain(a) == plain(b)
}

/// How a print came to be, as far as a source tells it. Tests with the same settings are of one way,
/// also if they stand in different sources
#[derive(PartialEq)]
struct Way {
    settings: PrintSettings,
    pulled: Pulled,
    treated: Known<Treated>,
    water: Known<Water>,
}

impl Way {
    fn of(m: &Measurement) -> Self {
        Self {
            settings: match &m.specimen {
                Known::Is(Specimen::Printed(settings)) => settings.clone(),
                _ => PrintSettings::NOT_SAID,
            },
            pulled: m.property.pulled().clone(),
            treated: m.treated.clone(),
            water: m.water.clone(),
        }
    }
}

/// Whether somebody saw it in its source
fn is_found(m: &Measurement) -> bool {
    match m.source.read {
        Reading::On(_) => true,
        Reading::NotFound(_) | Reading::NotCompared => false,
    }
}

/// How far the bars lie apart, with what is taken for granted for that. Nothing if the number after `±` is
/// known to tell something else
fn spread_of(spread: &Spread<Pressure>, bars: Option<u32>) -> Option<(f64, Option<Assumption>)> {
    let by = spread.by().in_mpa();
    match spread.means() {
        Known::Is(Meaning::StandardDeviation | Meaning::HalfRange) => Some((by, None)),
        Known::Is(Meaning::StandardError | Meaning::Confidence95) => None,
        Known::NotSaid => {
            let count = bars.unwrap_or(USUAL_BARS);
            let assumption = Assumption::SpreadNotExplained {
                bars: count,
                is_said: bars.is_some(),
            };
            // as the error of an average it hides more than as the spread itself
            Some((by.max(spread_behind(by, count)), Some(assumption)))
        }
    }
}

/// Whether a part may be in the state of these bars, as far as anybody says
fn is_state_open(m: &Measurement, service: &Service) -> bool {
    let is_printed = !matches!(m.specimen, Known::Is(Specimen::Molded | Specimen::Bulk));
    is_printed && m.treated.said().is_none_or(|t| *t == service.treated)
}

/// The numbers of some bars, as far as anybody says how they were found
fn numbers(w: &mut Weighed, values: &Values<Pressure>) -> Option<Numbers> {
    let mpa = |stress: &Positive<Pressure>| stress.get().in_mpa();
    match values {
        Values::Average {
            of,
            spread,
            weakest,
        } => {
            let average = mpa(of);
            let bars = w.of.bars.said().copied();
            let (deviation, assumption) = (spread.said())
                .and_then(|spread| spread_of(spread, bars))
                .map_or((None, None), |(by, assumption)| (Some(by), assumption));
            let weakest = weakest.said().map(mpa);
            let careful = careful_end(average, deviation, weakest);
            let is_few = bars.is_some_and(|n| (n as usize) < BARS);
            if careful <= 0.0 {
                w.is(Worth::BETTER, Unfit::NothingSure);
            }
            if is_few || deviation.is_none() && weakest.is_none() {
                w.is(Worth::BETTER, Unfit::NoSpread);
            } else {
                if bars.is_none() {
                    w.assumptions.push(Assumption::BarsNotCounted);
                }
                if weakest.is_none() {
                    w.assumptions.push(Assumption::WeakestBarNotKnown);
                }
                w.assumptions.extend(assumption);
            }
            let stiffest = (!is_few)
                .then_some(deviation)
                .flatten()
                .map(|by| stiffest_end(average, Some(by), None))
                .filter(|x| x.is_finite());
            Some(Numbers {
                careful: careful.max(f64::MIN_POSITIVE),
                average,
                stiffest,
            })
        }
        Values::Each(bars) => {
            let ([low, high], weakest, count) = averages(bars.iter().map(mpa))?;
            if count < BARS {
                w.is(Worth::BETTER, Unfit::NoSpread);
            }
            let strongest = bars.iter().map(mpa).fold(0.0_f64, f64::max);
            let stiffest = (count >= BARS)
                .then(|| stiffest_end(high, None, Some(strongest)))
                .filter(|x| x.is_finite());
            Some(Numbers {
                careful: careful_end(low, None, Some(weakest)),
                average: high,
                stiffest,
            })
        }
        Values::Unnamed(one) => {
            w.is(Worth::UNKNOWN, Unfit::NoStatistic);
            Some(Numbers {
                careful: two_thirds(mpa(one)),
                average: mpa(one),
                stiffest: None,
            })
        }
    }
}

/// Bars that were warmer than the part gets are set aside where they do not carry. But as soon as some
/// carry, all that were no warmer than those count against the part
fn admit_heat(all: &mut [(Weighed, Option<Numbers>)]) {
    let carry = all.iter().filter(|(w, n)| w.worth.is_floor && n.is_some());
    let warmest = carry.filter_map(|(w, _)| w.warmer).reduce(f64::max);
    for (w, _) in all {
        if w.warmer.is_some_and(|heat| Some(heat) <= warmest) {
            w.worth.is_against = w.in_any_heat.is_against;
        }
    }
}

/// The lowest careful end and the highest average of all pulls that say something. Nothing if no part
/// holds by any of them, except where only the spread of the bars is missing: that still tells what
/// breaks
fn sum_up(all: &[(Weighed, Option<Numbers>)], wanted: Wanted) -> Option<Pulls> {
    let all = || all.iter().filter_map(|(w, n)| Some((w, n.as_ref()?)));
    let is_of_spread = |r: &Unfit| matches!(r, Unfit::NoSpread | Unfit::NothingSure);
    let lacks_spread = |w: &Weighed| !w.reasons.is_empty() && w.reasons.iter().all(is_of_spread);
    let mut known = Basis::default();
    let has_floor = all().any(|(w, _)| w.worth.is_floor);
    let is_floor = |w: &Weighed| w.worth.is_floor || !has_floor && lacks_spread(w);
    let as_floor = |w: &Weighed| Worth {
        is_floor: is_floor(w),
        ..w.worth
    };
    let careful = lowest(all().map(|(w, n)| (n.careful, as_floor(w))))?;
    if !has_floor {
        known.gaps.push(Gap::Evidence {
            need: Need::Spread,
            unfit: all()
                .filter(|(w, _)| lacks_spread(w))
                .map(|(w, _)| w.unfit())
                .collect(),
        });
    }
    // nothing holds by a strength that may be none, whatever other bars took
    let is_nothing = |w: &Weighed, n: &Numbers| {
        has_floor && w.worth.is_against && n.careful <= f64::MIN_POSITIVE
    };
    let nothing: Vec<UnfitData> = (all().filter(|(w, n)| is_nothing(w, n)))
        .map(|(w, _)| w.unfit())
        .collect();
    if !nothing.is_empty() {
        known.gaps.push(Gap::Evidence {
            need: wanted.need(Lasts::Moment),
            unfit: nothing,
        });
    }
    // what lowers the end without being able to carry it, so that the reader sees what to settle
    let carried = all().filter(|(w, _)| is_floor(w)).map(|(_, n)| n.careful);
    let carried = carried.fold(f64::INFINITY, f64::min);
    let lowers =
        |w: &Weighed, n: &Numbers| !is_floor(w) && w.worth.is_against && n.careful < carried;
    let is_whole = |w: &Weighed| w.worth.is_same() || w.worth.is_ceiling && lacks_spread(w);
    let most = all().filter(|(w, _)| is_whole(w)).map(|(_, n)| n.average);
    let most = most.reduce(f64::max);
    // what lowers the end belongs to it as well as what carries it
    let counts = |w: &Weighed, n: &Numbers| is_floor(w) || is_whole(w) || lowers(w, n);
    let counted: Vec<_> = all().filter(|(w, n)| counts(w, n)).collect();
    for (w, n) in &counted {
        known.evidence.push(w.of.clone());
        if lowers(w, n) {
            let is_so_or_so = |r: &Unfit| matches!(r, Unfit::NoDirection | Unfit::InLayers);
            let is_settled = wanted == Wanted::AcrossLayers && w.reasons.iter().all(is_so_or_so);
            known.assume(if is_settled {
                Assumption::LoweredAcrossBy(w.unfit())
            } else {
                Assumption::LoweredBy(w.unfit())
            });
        }
        for assumption in &w.assumptions {
            known.assume(assumption.clone());
        }
    }
    if let Some((first, _)) = counted.first()
        && let Some((lowest, _)) = counted.iter().find(|(_, n)| n.careful <= careful)
        && counted
            .iter()
            .any(|(w, _)| w.settings() != first.settings())
    {
        known.assume(Assumption::LowestOfSeveral(lowest.settings().clone()));
    }
    Some(Pulls {
        careful,
        most,
        known,
    })
}
