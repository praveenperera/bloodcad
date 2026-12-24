//! For which questions the data are enough by the rules of `rust/docs/filaments.md`, and which test would make them so
//!
//! This decides nothing about a part. It counts what a solver with all of these rules can find, so that whoever has time
//! for one test knows which one helps

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use bloodcad_strength::{
    Endured, Known, Lasts, LineWay, Lines, Outcome, Property, Pulled, Service, Temperature, Values,
};
use bloodcad_units::{Positive, Pressure, Time};

use crate::catalog::Catalog;
use crate::filament::{Bars, Fact, Filament, FilamentError, Of, What};
use crate::state::{Treated, Water};

/// The standards for pulls and bends that also set the heat of the laboratory
const SET_THE_HEAT: [&str; 4] = ["ISO 527", "ISO 178", "D638", "D790"];

/// A kind of question about a part that was not treated after the print, in a room
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Question {
    /// Whether it holds a load of a moment that pulls along its layers, printed with crossed lines
    Along,
    /// The same across its layers
    Across,
    /// How far it bends
    Bends,
    /// Whether it holds a load that stays for an hour, along its layers
    AlongForAnHour,
    /// The same across its layers
    AcrossForAnHour,
}

impl Question {
    /// All of them
    pub const ALL: [Self; 5] = [
        Self::Along,
        Self::Across,
        Self::Bends,
        Self::AlongForAnHour,
        Self::AcrossForAnHour,
    ];
}

impl fmt::Display for Question {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Along => "a load of a moment along the layers",
            Self::Across => "a load of a moment across the layers",
            Self::Bends => "how far a part bends",
            Self::AlongForAnHour => "a load that stays for an hour along the layers",
            Self::AcrossForAnHour => "a load that stays for an hour across the layers",
        })
    }
}

/// The least that is missing for an answer. A test here is one with at least three printed bars of which everything is
/// told: heat, settings, way of the lines, treatment and water
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Lacks {
    /// Nothing
    Nothing,
    /// Only the word of the maker on whether the bars were treated after the print
    AWordOnTreatment,
    /// A pull of bars that were not treated. The ones that there are were, so they are enough only for a part that is
    /// treated in the same way
    UntreatedBars,
    /// A pull of bars with crossed lines
    PullAlong,
    /// A pull of bars that printed standing up
    PullAcross,
    /// A load that stays for as long as asked, on bars with crossed lines
    StayAlong,
    /// A load that stays, on bars that printed standing up
    StayAcross,
    /// A pull and then a load that stays. No single test is enough
    TwoTests,
}

impl fmt::Display for Lacks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Nothing => "nothing",
            Self::AWordOnTreatment => {
                "only the word whether the bars were treated, which one question to the maker would settle"
            }
            Self::UntreatedBars => {
                "a pull of bars that were not treated, and have enough for a part that is treated as their bars were"
            }
            Self::PullAlong => "a pull of bars with crossed lines",
            Self::PullAcross => "a pull of bars that printed standing up",
            Self::StayAlong => "a load that stays, on bars with crossed lines",
            Self::StayAcross => "a load that stays, on bars that printed standing up",
            Self::TwoTests => "a pull and a load that stays, so no single test",
        })
    }
}

/// How well a value fits a part in one state
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Fit {
    Whole,
    TreatmentNotSaid,
    No,
}

impl Filament {
    /// What is missing for an answer to this question by the rules, for the variant that was chosen
    pub fn lacks(&self, question: Question) -> Lacks {
        let untreated = &Treated::No;
        let is_for_treated = |fit: &dyn Fn(&Treated) -> Fit| {
            let states = self.facts().iter().filter_map(|f| f.treated.said());
            let mut other = states.filter(|state| *state != untreated);
            other.any(|state| fit(state) == Fit::Whole)
        };
        let pull = |fit: &dyn Fn(&Treated) -> Fit, test: Lacks| match fit(untreated) {
            Fit::Whole => Lacks::Nothing,
            Fit::TreatmentNotSaid => Lacks::AWordOnTreatment,
            Fit::No if is_for_treated(fit) => Lacks::UntreatedBars,
            Fit::No => test,
        };
        let stay = |pull: Fit, across: bool, test: Lacks| match (pull, self.stays(across)) {
            (Fit::Whole, Fit::Whole) => Lacks::Nothing,
            (Fit::Whole | Fit::TreatmentNotSaid, Fit::Whole | Fit::TreatmentNotSaid) => {
                Lacks::AWordOnTreatment
            }
            (Fit::Whole, Fit::No) => test,
            (Fit::No, Fit::Whole) if across => Lacks::PullAcross,
            (Fit::No, Fit::Whole) => Lacks::PullAlong,
            (Fit::No, Fit::TreatmentNotSaid) | (Fit::TreatmentNotSaid | Fit::No, Fit::No) => {
                Lacks::TwoTests
            }
        };
        match question {
            Question::Along => pull(&|part| self.along(part), Lacks::PullAlong),
            Question::Across => pull(&|part| self.across(part), Lacks::PullAcross),
            Question::Bends => {
                let is_right = |p: &Pulled| matches!(p, Pulled::InLayers(_));
                let bends = |part: &Treated| self.best(What::Stiffness, part, is_right);
                pull(&bends, Lacks::PullAlong)
            }
            Question::AlongForAnHour => stay(self.along(untreated), false, Lacks::StayAlong),
            Question::AcrossForAnHour => stay(self.across(untreated), true, Lacks::StayAcross),
        }
    }

    fn across(&self, part: &Treated) -> Fit {
        self.best(What::Strength, part, |p| *p == Pulled::AcrossLayers)
    }

    /// Bars whose lines ran in an unknown way, or all along the pull, count only together with bars across the layers
    fn along(&self, part: &Treated) -> Fit {
        let is_crossed = |p: &Pulled| {
            matches!(
                p,
                Pulled::InLayers(Known::Is(LineWay::Crossed | LineWay::Square))
            )
        };
        let any = self.best(What::Strength, part, |p| matches!(p, Pulled::InLayers(_)));
        self.best(What::Strength, part, is_crossed)
            .min(any.max(self.across(part)))
    }

    fn best(&self, what: What, part: &Treated, is_right: impl Fn(&Pulled) -> bool) -> Fit {
        let facts = self.facts().iter().filter(|f| f.what == what);
        let right = facts.filter(|f| f.pulled.said().is_some_and(&is_right));
        right
            .map(|f| fit(f, part, self.takes_water().is_some()))
            .min()
            .unwrap_or(Fit::No)
    }

    /// Whether bars held a load for an hour, in every way of printing that somebody tested. One that nobody tested for
    /// so long may be weaker
    fn stays(&self, across: bool) -> Fit {
        let is_right = |f: &&Fact| match f.pulled.said() {
            Some(Pulled::AcrossLayers) => across,
            Some(Pulled::InLayers(_)) => !across,
            None => false,
        };
        let is_plain =
            |f: &&Fact| is_own_print(f) && !matches!(f.treated.said(), Some(Treated::Was(_)));
        let own = self.facts().iter().filter(is_right).filter(is_plain);
        let own: Vec<&Fact> = own.collect();
        // bars with all lines along the pull are the strongest, so they tell when others break and never how long they
        // hold
        let is_like_a_part =
            |f: &&&Fact| f.pulled != Known::Is(Pulled::InLayers(Known::Is(LineWay::Along)));
        let takes_water = self.takes_water().is_some();
        let held = |way: &Fact| {
            let long = own.iter().filter(is_like_a_part).filter(|f| {
                endured(f).is_some_and(|test| {
                    let is_long = test.time.get() >= Time::minutes(60.0);
                    let is_known = way_of_lines_is_known(f);
                    let broke = |other: &&Fact| broke_within_an_hour(other, test.stress.get());
                    test.outcome == Outcome::Held && is_long && is_known && !own.iter().any(broke)
                }) && !is_other_way(f, way)
            });
            let fits = long.map(|f| fit(f, &Treated::No, takes_water));
            fits.min().unwrap_or(Fit::No)
        };
        let ways = own
            .iter()
            .filter(is_like_a_part)
            .filter(|f| matches!(f.what, What::Strength | What::Endured));
        ways.map(|way| held(way)).max().unwrap_or(Fit::No)
    }

    /// Whether the solver of this version answers it
    fn has_answer_today(&self, question: Question) -> bool {
        let service = |lasts| Service {
            lasts,
            warmest: Temperature::ROOM,
        };
        let moment = service(Lasts::Moment);
        let hour = Positive::new(Time::minutes(60.0)).map(|hour| service(Lasts::For(hour)));
        let profile = self.profile();
        match (question, hour) {
            (Question::Along, _) => profile.strength_in_layers(Lines::Crossed, moment).is_ok(),
            (Question::Across, _) => profile.strength_across_layers(moment).is_ok(),
            (Question::Bends, _) => profile.stiffness(moment).is_ok(),
            (Question::AlongForAnHour, Ok(hour)) => {
                profile.strength_in_layers(Lines::Crossed, hour).is_ok()
            }
            (Question::AcrossForAnHour, Ok(hour)) => profile.strength_across_layers(hour).is_ok(),
            (_, Err(_)) => false,
        }
    }
}

/// Whether a value may carry an answer for a part that was not treated
pub(crate) fn fits_untreated(fact: &Fact, takes_water: bool) -> bool {
    fit(fact, &Treated::No, takes_water) == Fit::Whole
}

fn fit(fact: &Fact, part: &Treated, takes_water: bool) -> Fit {
    let stays = fact.what == What::Endured;
    let has_heat = fact.measurement.as_ref().is_some_and(|m| {
        let is_set = |method: &String| SET_THE_HEAT.iter().any(|name| method.contains(name));
        match m.temperature {
            Known::Is(heat) => heat >= Temperature::ROOM,
            Known::NotSaid => !stays && m.method.said().is_some_and(is_set),
        }
    });
    let fits = is_own_print(fact)
        && (stays || has_careful_end(fact))
        && has_heat
        && (!takes_water || fact.water == Known::Is(Water::Damp));
    match (&fact.treated, fits) {
        (Known::Is(state), true) if state == part => Fit::Whole,
        (Known::NotSaid, true) if *part == Treated::No => Fit::TreatmentNotSaid,
        _ => Fit::No,
    }
}

/// Printed bars of the chosen filament or of its line, with a value that stands in its source
pub(crate) fn is_own_print(fact: &Fact) -> bool {
    fact.bars == Bars::Printed
        && matches!(fact.of, Of::TheLine | Of::ThisColor)
        && fact.confirmed.is_found()
}

fn endured(fact: &Fact) -> Option<&Endured> {
    match &fact.measurement.as_ref()?.property {
        Property::Endured(_, test) => Some(test),
        _ => None,
    }
}

fn way_of_lines_is_known(fact: &Fact) -> bool {
    fact.pulled.said() != Some(&Pulled::InLayers(Known::NotSaid))
}

/// Whether bars broke in an hour or less under no more than this. Only a test that was warmer than a room says nothing
fn broke_within_an_hour(fact: &Fact, stress: Pressure) -> bool {
    let is_warmer = (fact.measurement.as_ref())
        .and_then(|m| m.temperature.said())
        .is_some_and(|heat| *heat > Temperature::ROOM);
    endured(fact).is_some_and(|test| {
        test.outcome == Outcome::Broke
            && test.stress.get() <= stress
            && test.time.get() <= Time::minutes(60.0)
            && !is_warmer
    })
}

/// Whether both were printed in ways that are known to differ, in what changes how long a print holds
fn is_other_way(a: &Fact, b: &Fact) -> bool {
    fn differs<T: PartialEq>(a: &Known<T>, b: &Known<T>) -> bool {
        a.said().zip(b.said()).is_some_and(|(a, b)| a != b)
    }
    a.settings
        .said()
        .zip(b.settings.said())
        .is_some_and(|(a, b)| {
            differs(&a.speed, &b.speed)
                || differs(&a.layer, &b.layer)
                || differs(&a.nozzle, &b.nozzle)
                || differs(&a.nozzle_heat, &b.nozzle_heat)
                || differs(&a.raster, &b.raster)
        })
}

/// Three bars or more, or an average with its weakest bar or with a `±` that leaves something of it. Fewer than three
/// bars tell nothing about how far others are from them
fn has_careful_end(fact: &Fact) -> bool {
    let bars = fact.measurement.as_ref().and_then(|m| m.bars.said());
    if bars.is_some_and(|bars| *bars < 3) {
        return false;
    }
    let Some(values) = &fact.stress else {
        return false;
    };
    match values {
        Values::Each(bars) => bars.len() >= 3,
        Values::Average {
            weakest: Known::Is(_),
            ..
        } if bars.is_some() => true,
        Values::Average {
            of,
            deviation: Known::Is(deviation),
            ..
        } => of.get().in_mpa() > 3.0 * deviation.in_mpa(),
        Values::Average {
            deviation: Known::NotSaid,
            ..
        }
        | Values::Unnamed(_) => false,
    }
}

/// For how many products of the catalog a question can be answered
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outlook {
    /// By the solver of this version
    pub today: usize,
    /// All products by the least that is missing for a solver with all rules, for the line or for at least one color
    pub products: BTreeMap<Lacks, Vec<String>>,
}

impl Outlook {
    /// Those that lack exactly this. The ones that lack nothing have an answer by the rules
    pub fn lacking(&self, lacks: Lacks) -> &[String] {
        self.products.get(&lacks).map_or(&[], Vec::as_slice)
    }
}

/// Counts every product for every question. A test of one color counts for its product here
pub fn outlook() -> Result<BTreeMap<Question, Outlook>, FilamentError> {
    let mut all: BTreeMap<Question, Outlook> = BTreeMap::new();
    for product in Catalog::bundled()?.products() {
        let line = Filament::choose(&product.path, None, &[])?;
        let colors: BTreeSet<&String> = (line.facts().iter())
            .filter_map(|f| match &f.of {
                Of::OtherColor(id) => Some(id),
                _ => None,
            })
            .collect();
        let mut choices = Vec::with_capacity(1 + colors.len());
        for color in colors {
            choices.push(Filament::choose(&product.path, Some(color), &[])?);
        }
        choices.push(line);
        for question in Question::ALL {
            let one = all.entry(question).or_default();
            let least = choices.iter().map(|f| f.lacks(question)).min();
            let least = least.unwrap_or(Lacks::TwoTests);
            let same = one.products.entry(least).or_default();
            same.push(product.path.clone());
            one.today += usize::from(choices.iter().any(|f| f.has_answer_today(question)));
        }
    }
    Ok(all)
}
