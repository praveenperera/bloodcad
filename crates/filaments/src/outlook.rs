//! For which questions the data are enough for the solver, and which test would make them so
//!
//! This decides nothing about a part and judges no measurement. It asks the solver, so that whoever has time for one test
//! knows which one helps

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use feruscad_strength::{
    Date, Endured, Gap, Known, Lasts, LineWay, Lines, Measurement, Outcome, PrintSettings, Profile,
    ProfileKind, Property, Pulled, Reading, Service, Source, Specimen, Temperature, Treated, Unfit,
    Values, Water, WhoseData,
};
use feruscad_units::{Positive, Pressure, Time};

use crate::catalog::{Catalog, Product};
use crate::filament::{Filament, FilamentError, Of};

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
    /// Only the word which edition of the data sheet belongs to the spool. Editions give other averages, and one of them has
    /// enough
    AWordOnTheEdition,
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
    /// More than one test is needed (such as a pull and a load that stays, or a load that stays in each known way of printing)
    TwoTests,
    /// Something that tells how far bars of it lie apart. By what is published some may have carried nothing, and no other
    /// test outweighs that
    AWordOnTheSpread,
}

impl fmt::Display for Lacks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Nothing => "nothing",
            Self::AWordOnTreatment => {
                "only the word whether the bars were treated, which one question to the maker would settle"
            }
            Self::AWordOnTheEdition => {
                "only the edition of the data sheet that belongs to the spool, since editions give other averages"
            }
            Self::UntreatedBars => {
                "a pull of bars that were not treated, and have enough for a part that is treated as their bars were"
            }
            Self::PullAlong => "a pull of bars with crossed lines",
            Self::PullAcross => "a pull of bars that printed standing up",
            Self::StayAlong => "a load that stays, on bars with crossed lines",
            Self::StayAcross => "a load that stays, on bars that printed standing up",
            Self::TwoTests => "more than one test",
            Self::AWordOnTheSpread => {
                "a word on how far its published bars lie apart, since some may have carried nothing and no other test outweighs that"
            }
        })
    }
}

impl Question {
    fn service(self, treated: &Treated) -> Service {
        let lasts = match self {
            Self::Along | Self::Across | Self::Bends => Lasts::Moment,
            Self::AlongForAnHour | Self::AcrossForAnHour => Lasts::For(hour()),
        };
        Service {
            treated: treated.clone(),
            ..Service::new(lasts, Temperature::ROOM)
        }
    }

    /// Whether the solver has a limit that a part may hold by
    fn is_answered(self, profile: &Profile, treated: &Treated) -> bool {
        let service = self.service(treated);
        match self {
            Self::Along | Self::AlongForAnHour => {
                let limit = profile.strength_in_layers(Lines::Crossed, &service);
                limit.is_ok_and(|limit| limit.carries())
            }
            Self::Across | Self::AcrossForAnHour => {
                let limit = profile.strength_across_layers(&service);
                limit.is_ok_and(|limit| limit.carries())
            }
            Self::Bends => {
                let stiffness = profile.stiffness(Lines::Crossed, &service);
                stiffness.is_ok_and(|stiffness| stiffness.carries())
            }
        }
    }

    /// Whether the solver refuses an answer because published bars leave no sure strength
    fn has_nothing_sure(self, profile: &Profile, treated: &Treated) -> bool {
        let has_it = |gaps: &[Gap]| {
            gaps.iter().any(|gap| match gap {
                Gap::Evidence { unfit, .. } => unfit
                    .iter()
                    .flat_map(|u| &u.reasons)
                    .any(|r| *r == Unfit::NothingSure),
                Gap::Model(_) => false,
            })
        };
        let service = self.service(treated);
        match self {
            Self::Along | Self::AlongForAnHour => {
                match profile.strength_in_layers(Lines::Crossed, &service) {
                    Ok(limit) => !limit.carries() && has_it(limit.gaps()),
                    Err(gap) => has_it(&[gap]),
                }
            }
            Self::Across | Self::AcrossForAnHour => {
                match profile.strength_across_layers(&service) {
                    Ok(limit) => !limit.carries() && has_it(limit.gaps()),
                    Err(gap) => has_it(&[gap]),
                }
            }
            Self::Bends => match profile.stiffness(Lines::Crossed, &service) {
                Ok(stiffness) => !stiffness.carries() && has_it(stiffness.gaps()),
                Err(gap) => has_it(&[gap]),
            },
        }
    }

    /// How the bars have to be pulled, and what helps if nobody did it
    fn pull(self) -> (Pulled, Lacks) {
        match self {
            Self::Along | Self::Bends | Self::AlongForAnHour => {
                let crossed = Known::Is(LineWay::Crossed);
                (Pulled::InLayers(crossed), Lacks::PullAlong)
            }
            Self::Across | Self::AcrossForAnHour => (Pulled::AcrossLayers, Lacks::PullAcross),
        }
    }

    /// The same for a load that stays, if that is asked
    fn stay(self) -> Option<Lacks> {
        match self {
            Self::Along | Self::Across | Self::Bends => None,
            Self::AlongForAnHour => Some(Lacks::StayAlong),
            Self::AcrossForAnHour => Some(Lacks::StayAcross),
        }
    }
}

#[expect(clippy::expect_used, reason = "sixty is above zero")]
fn hour() -> Positive<Time> {
    Positive::new(Time::minutes(60.0)).expect("an hour is some time")
}

/// How much the bars of a test take that nobody has made. It is more than any plastic does, so that it lowers no limit
#[expect(clippy::expect_used, reason = "the number is above zero")]
fn plenty() -> Positive<Pressure> {
    Positive::new(Pressure::mpa(1e4)).expect("it is some stress")
}

/// A test with nothing wrong with it, on bars of the line that were printed in this way, from a spool of this edition of
/// the sheet
#[expect(clippy::expect_used, reason = "January has a first day")]
fn good_test(property: Property, way: PrintSettings, edition: Known<String>) -> Measurement {
    let day = Date::new(2026, 1, 1).expect("it is a day");
    Measurement {
        property,
        source: Source {
            document: "a test that nobody has made".into(),
            place: "nowhere".into(),
            revision: Known::NotSaid,
            read: Reading::On(day),
        },
        of: WhoseData::TheLine {
            grade: Known::NotSaid,
            revision: edition,
        },
        specimen: Known::Is(Specimen::Printed(PrintSettings {
            filled_percent: Known::Is(100),
            ..way
        })),
        method: Known::NotSaid,
        conditioning: Known::NotSaid,
        treated: Known::Is(Treated::No),
        water: Known::Is(Water::Damp),
        temperature: Known::Is(Temperature::ROOM),
        bars: Known::Is(3),
    }
}

/// One concrete way of printing that agrees with every named setting, or nothing when two sources contradict each other
fn merge_ways(ways: &[PrintSettings]) -> Option<PrintSettings> {
    fn field<'a>(values: impl Iterator<Item = &'a Known<String>>) -> Option<Known<String>> {
        let mut found: Option<&String> = None;
        for value in values {
            let Some(said) = value.said() else {
                continue;
            };
            match found {
                Some(prev) if prev != said => return None,
                Some(_) => {}
                None => found = Some(said),
            }
        }
        Some(match found {
            Some(said) => Known::Is(said.clone()),
            None => Known::NotSaid,
        })
    }
    Some(PrintSettings {
        filled_percent: Known::Is(100),
        nozzle: field(ways.iter().map(|w| &w.nozzle))?,
        bed: field(ways.iter().map(|w| &w.bed))?,
        speed: field(ways.iter().map(|w| &w.speed))?,
        layer: field(ways.iter().map(|w| &w.layer))?,
        fan: field(ways.iter().map(|w| &w.fan))?,
        walls: field(ways.iter().map(|w| &w.walls))?,
    })
}

/// Fills any setting left unsaid on a candidate way with the first named value of that setting among `ways`, so a single
/// synthetic test cannot leave a contradicting setting unsaid to cover two incompatible ways at once
fn concretize(way: &PrintSettings, ways: &[PrintSettings]) -> PrintSettings {
    fn fill<'a>(
        own: &Known<String>,
        mut all: impl Iterator<Item = &'a Known<String>>,
    ) -> Known<String> {
        if own.said().is_some() {
            return own.clone();
        }
        all.find_map(|v| v.said().cloned())
            .map_or(Known::NotSaid, Known::Is)
    }
    PrintSettings {
        filled_percent: Known::Is(100),
        nozzle: fill(&way.nozzle, ways.iter().map(|w| &w.nozzle)),
        bed: fill(&way.bed, ways.iter().map(|w| &w.bed)),
        speed: fill(&way.speed, ways.iter().map(|w| &w.speed)),
        layer: fill(&way.layer, ways.iter().map(|w| &w.layer)),
        fan: fill(&way.fan, ways.iter().map(|w| &w.fan)),
        walls: fill(&way.walls, ways.iter().map(|w| &w.walls)),
    }
}

impl Filament {
    /// What is missing for an answer to this question, for the variant that was chosen
    ///
    /// Only the solver judges. It is asked again as if the missing word were said or the missing test made, so this can
    /// never tell something else than an answer does
    pub fn lacks(&self, question: Question) -> Lacks {
        let own = self.profile();
        let untreated = &Treated::No;
        let is_enough = |all: Vec<Measurement>| {
            self.asked_again(all)
                .is_some_and(|profile| question.is_answered(&profile, untreated))
        };
        let with = |tests: Vec<Measurement>| is_enough([own.measurements(), &tests].concat());
        if question.is_answered(own, untreated) {
            return Lacks::Nothing;
        }
        let said = own.measurements().iter().cloned().map(|m| match m.treated {
            Known::Is(_) => m,
            Known::NotSaid => Measurement {
                treated: Known::Is(Treated::No),
                ..m
            },
        });
        if is_enough(said.collect()) {
            return Lacks::AWordOnTreatment;
        }
        let mut spools = self.spools().into_iter();
        if spools.any(|profile| question.is_answered(&profile, untreated)) {
            return Lacks::AWordOnTheEdition;
        }

        let edition = &self.selection().edition;
        let (pulled, lacks_pull) = question.pull();
        let mut stays = Vec::new();
        if let Some(lacks_stay) = question.stay() {
            // every way of printing named by any source of this product has to hold for so long
            let takes_water = self.takes_water().is_some();
            let mut printed_ways = Vec::new();
            let mut raw_candidates: Vec<(PrintSettings, Known<Water>)> = Vec::new();
            for m in own.measurements() {
                if matches!(m.of, WhoseData::Another(_)) {
                    continue;
                }
                let Known::Is(Specimen::Printed(way)) = &m.specimen else {
                    continue;
                };
                printed_ways.push(way.clone());
                let water = if takes_water {
                    Known::Is(Water::Damp)
                } else if matches!(m.property, Property::Endured(..)) {
                    m.water.clone()
                } else {
                    Known::Is(Water::Damp)
                };
                raw_candidates.push((way.clone(), water));
            }
            let mut candidates: Vec<(PrintSettings, Known<Water>)> = Vec::new();
            let merged = merge_ways(&printed_ways);
            for (way, water) in raw_candidates {
                let way = if merged.is_some() {
                    way
                } else {
                    concretize(&way, &printed_ways)
                };
                let pair = (way, water);
                if !candidates.contains(&pair) {
                    candidates.push(pair);
                }
            }
            if let Some(merged) = merged {
                let pair = (merged, Known::Is(Water::Damp));
                if !candidates.contains(&pair) {
                    candidates.push(pair);
                }
            }
            let test = Endured {
                stress: plenty(),
                time: hour(),
                outcome: Outcome::Held,
            };
            let stay = Property::Endured(pulled.clone(), test);
            stays.extend(candidates.into_iter().map(|(way, water)| {
                let test = good_test(stay.clone(), way, edition.clone());
                Measurement { water, ..test }
            }));
            if stays.iter().any(|stay| with(vec![stay.clone()])) {
                return lacks_stay;
            }
        } else {
            let states = own.measurements().iter().filter_map(|m| m.treated.said());
            let mut others = states.filter(|state| *state != untreated);
            if others.any(|state| question.is_answered(own, state)) {
                return Lacks::UntreatedBars;
            }
        }
        // one pull gives both
        let values = Values::Each(vec![plenty(); 3]);
        let pull = [
            Property::Strength(pulled.clone(), values.clone()),
            Property::Stiffness(pulled, values),
        ];
        let test = |p| good_test(p, PrintSettings::NOT_SAID, edition.clone());
        let pull = pull.map(test).to_vec();
        if with(pull.clone()) {
            return lacks_pull;
        }
        let combined = [own.measurements(), &pull, &stays].concat();
        if !stays.is_empty() && is_enough(combined.clone()) {
            return Lacks::TwoTests;
        }
        // only blame the spread when the solver itself reports bars that may have carried nothing
        if self
            .asked_again(combined)
            .is_some_and(|profile| question.has_nothing_sure(&profile, untreated))
        {
            return Lacks::AWordOnTheSpread;
        }
        Lacks::TwoTests
    }

    /// The same filament for a spool of each edition of the sheet, if they give other averages
    fn spools(&self) -> Vec<Profile> {
        let own = self.profile();
        if self.selection().edition.said().is_some() {
            return Vec::new();
        }
        let of = |edition: &str| {
            let mut kind = own.kind().clone();
            if let ProfileKind::Published(product) | ProfileKind::Users(product) = &mut kind {
                product.revision = Known::Is(edition.into());
            }
            let facts = self.facts().iter();
            let facts = facts.filter(|f| f.edition.said().is_none_or(|own| own == edition));
            let all = facts.filter_map(|f| f.measurement.clone()).collect();
            Some(self.as_damp(Profile::new(own.id(), kind, all).ok()?))
        };
        self.editions().into_iter().filter_map(of).collect()
    }

    /// The same filament with other measurements
    fn asked_again(&self, all: Vec<Measurement>) -> Option<Profile> {
        let own = self.profile();
        Some(self.as_damp(Profile::new(own.id(), own.kind().clone(), all).ok()?))
    }

    /// With what is known here about water
    fn as_damp(&self, other: Profile) -> Profile {
        match self.takes_water() {
            Some(why) => other.that_takes_water(why),
            None => other,
        }
    }
}

/// For how many products of the catalog a question can be answered
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outlook {
    /// All products by the least that is missing, for the line or for at least one color
    pub products: BTreeMap<Lacks, Vec<String>>,
}

impl Outlook {
    /// Those that lack exactly this. The ones that lack nothing have a limit
    pub fn lacking(&self, lacks: Lacks) -> &[String] {
        self.products.get(&lacks).map_or(&[], Vec::as_slice)
    }
}

/// The products of the catalog that can be used today, for a part that was not treated, in a room, under a load of a
/// moment. A part is pulled in all directions, so a limit in one of them is no answer
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Today {
    /// Those with a strength along and across the layers that a part may hold by
    pub strong_both_ways: Vec<String>,
    /// Those of them with a stiffness too. The solver needs it for every part, so only these get an answer
    pub answered: Vec<String>,
}

/// Finds the products that can be used today. A test of one color counts for its product here
pub fn today() -> Result<Today, FilamentError> {
    let mut today = Today::default();
    for product in Catalog::bundled()?.products() {
        let choices = choices(product)?;
        let mut strong = choices.iter().filter(|f| {
            let limits = [Question::Along, Question::Across];
            limits.iter().all(|q| f.lacks(*q) == Lacks::Nothing)
        });
        let Some(first) = strong.next() else {
            continue;
        };
        today.strong_both_ways.push(product.path.clone());
        let is_stiff = |f: &Filament| f.lacks(Question::Bends) == Lacks::Nothing;
        if is_stiff(first) || strong.any(is_stiff) {
            today.answered.push(product.path.clone());
        }
    }
    Ok(today)
}

/// The colors that somebody tested, and the line itself
fn choices(product: &Product) -> Result<Vec<Filament>, FilamentError> {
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
    Ok(choices)
}

/// Counts every product for every question. A test of one color counts for its product here
pub fn outlook() -> Result<BTreeMap<Question, Outlook>, FilamentError> {
    let mut all: BTreeMap<Question, Outlook> = BTreeMap::new();
    for product in Catalog::bundled()?.products() {
        let choices = choices(product)?;
        for question in Question::ALL {
            let one = all.entry(question).or_default();
            let least = choices.iter().map(|f| f.lacks(question)).min();
            let least = least.unwrap_or(Lacks::TwoTests);
            let same = one.products.entry(least).or_default();
            same.push(product.path.clone());
        }
    }
    Ok(all)
}
