//! For which questions the data are enough by the rules of `rust/docs/filaments.md`, and which test would make them so
//!
//! This decides nothing about a part. It counts what a solver with all of these rules can find, so that whoever has time
//! for one test knows which one helps

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use bloodcad_strength::{
    Known, Lasts, LineWay, Lines, Outcome, Pulled, Service, Temperature, Values,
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
            (Fit::Whole, true) => Lacks::Nothing,
            (Fit::Whole, false) => test,
            (_, true) => match across {
                true => Lacks::PullAcross,
                false => Lacks::PullAlong,
            },
            (_, false) => Lacks::TwoTests,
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
            .map(|f| self.fit(f, part, true))
            .min()
            .unwrap_or(Fit::No)
    }

    /// Whether bars held a load for an hour
    fn stays(&self, across: bool) -> bool {
        self.facts().iter().any(|f| {
            let Some(bloodcad_strength::Property::Endured(pulled, test)) =
                f.measurement.as_ref().map(|m| &m.property)
            else {
                return false;
            };
            let is_right = match pulled {
                Pulled::AcrossLayers => across,
                Pulled::InLayers(Known::Is(LineWay::Crossed | LineWay::Square)) => !across,
                Pulled::InLayers(_) => false,
            };
            is_right
                && test.outcome == Outcome::Held
                && test.time.get() >= Time::minutes(60.0)
                && self.fit(f, &Treated::No, false) == Fit::Whole
        })
    }

    fn fit(&self, fact: &Fact, part: &Treated, needs_spread: bool) -> Fit {
        let has_heat = fact.measurement.as_ref().is_some_and(|m| {
            let is_set = |method: &String| SET_THE_HEAT.iter().any(|name| method.contains(name));
            match m.temperature {
                Known::Is(heat) => heat >= Temperature::ROOM,
                Known::NotSaid => needs_spread && m.method.said().is_some_and(is_set),
            }
        });
        let is_right_water = self.takes_water().is_none() || fact.water == Known::Is(Water::Damp);
        let fits = fact.bars == Bars::Printed
            && matches!(fact.of, Of::TheLine | Of::ThisColor)
            && fact.confirmed.is_found()
            && (!needs_spread || fact.stress.as_ref().is_some_and(has_careful_end))
            && has_heat
            && is_right_water;
        match (&fact.treated, fits) {
            (Known::Is(state), true) if state == part => Fit::Whole,
            (Known::NotSaid, true) if *part == Treated::No => Fit::TreatmentNotSaid,
            _ => Fit::No,
        }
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

/// Three bars or more, or an average with a `±` that leaves something of it
fn has_careful_end(values: &Values<Pressure>) -> bool {
    match values {
        Values::Each(bars) => bars.len() >= 3,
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
