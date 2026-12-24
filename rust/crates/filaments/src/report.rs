//! What is known about a chosen filament, what is missing, and where its sources disagree

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use bloodcad_strength::{
    Gap, Known, Lasts, Limit, LineWay, Lines, Profile, Pulled, Service, Source, Stiffness,
    Temperature, Unfit, Values,
};
use bloodcad_units::Pressure;

use crate::catalog::Catalog;
use crate::contents::Contents;
use crate::filament::{Bars, Fact, Filament, FilamentError, Of, What, average};
use crate::layers::{Layers, layers};
use crate::outlook::{Lacks, Outlook, Question, is_own_print, outlook};
use crate::published::Kind;
use crate::state::{Treated, Water};

/// How bars were pulled, as far as limits tell it apart
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Way {
    /// In the plane of the layers, with all lines along the pull
    AlongLines,
    /// In the plane of the layers, with crossed lines
    CrossedLines,
    /// In the plane of the layers, with all lines square to the pull
    SquareToLines,
    /// In the plane of the layers, and the source does not say how the lines ran
    InLayers,
    /// Layer from layer
    AcrossLayers,
    /// The source does not say. This is evidence for nothing
    NotSaid,
}

impl Way {
    pub(crate) fn of(pulled: &Known<Pulled>) -> Self {
        match pulled {
            Known::Is(Pulled::InLayers(Known::Is(LineWay::Along))) => Self::AlongLines,
            Known::Is(Pulled::InLayers(Known::Is(LineWay::Crossed))) => Self::CrossedLines,
            Known::Is(Pulled::InLayers(Known::Is(LineWay::Square))) => Self::SquareToLines,
            Known::Is(Pulled::InLayers(Known::NotSaid)) => Self::InLayers,
            Known::Is(Pulled::AcrossLayers) => Self::AcrossLayers,
            Known::NotSaid => Self::NotSaid,
        }
    }

    fn is_in_layers(self) -> bool {
        !matches!(self, Self::AcrossLayers | Self::NotSaid)
    }
}

impl fmt::Display for Way {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::AlongLines => "along the layers, all lines along the pull",
            Self::CrossedLines => "along the layers, crossed lines",
            Self::SquareToLines => "along the layers, all lines square to the pull",
            Self::InLayers => "along the layers, way of the lines not said",
            Self::AcrossLayers => "across the layers",
            Self::NotSaid => "direction not said",
        })
    }
}

/// Something that no printed bar of this filament has been tested for, as far as the datasets know
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Missing {
    /// A test along the layers
    InLayers(What),
    /// A test across the layers
    AcrossLayers(What),
    /// How far a printer misses a size with it
    Calibration,
}

impl fmt::Display for Missing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InLayers(what) => write!(f, "{what}, along the layers"),
            Self::AcrossLayers(what) => write!(f, "{what}, across the layers"),
            Self::Calibration => write!(f, "{}", What::Calibration),
        }
    }
}

/// Two sources, or two places of one, that do not go together. Both stay, and neither is preferred
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Conflict {
    /// Two values of the same thing that lie further apart than what stands behind their `±`
    Values {
        /// What was measured
        what: What,
        /// In which direction
        way: Way,
        /// The two, by their ids and as printed
        two: [(String, String); 2],
        /// What the sources say to be different between the tests. If it is empty, nothing explains the gap
        differs: Vec<&'static str>,
    },
    /// A plastic that yields at more than it can take
    YieldAboveStrength {
        /// The yield strength, by its id and as printed
        yields: (String, String),
        /// The strength
        breaks: (String, String),
    },
}

impl fmt::Display for Conflict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Values {
                what,
                way,
                two: [(one, a), (other, b)],
                differs,
            } => {
                write!(f, "{what}, {way}: {a} ({one}) and {b} ({other})")?;
                match differs.is_empty() {
                    true => f.write_str(". No setting that both sources tell explains it"),
                    false => write!(f, ". The tests differ in: {}", differs.join(", ")),
                }
            }
            Self::YieldAboveStrength {
                yields: (one, a),
                breaks: (other, b),
            } => write!(
                f,
                "it yields at {a} ({one}), which is more than its strength of {b} ({other})"
            ),
        }
    }
}

/// Why there is no limit
#[derive(Clone, Debug, PartialEq)]
pub enum NotEnough {
    /// The solver finds none
    Gap(Gap),
    /// The solver of this version would take what is there, and the rules of `rust/docs/filaments.md` do not, for a part
    /// that was not treated: bars that were treated, or dry ones of a plastic that takes water, or fewer than three
    /// without a `±`
    ByTheRules(Lacks),
    /// Other values of the filament are lower than what the good bars give at their careful end. Too little is said about
    /// these for a limit, but they count against a part. Their ids
    OthersAreLower(Vec<String>),
}

/// What the filament is enough for, for a load that comes and goes at once, in a room, on a part that was not treated
#[derive(Clone, Debug, PartialEq)]
pub struct Enough {
    /// For pulls along the layers, with crossed lines as slicers print them
    pub in_layers: Result<Limit, NotEnough>,
    /// For pulls across the layers
    pub across_layers: Result<Limit, NotEnough>,
    /// For how far a part bends
    pub stiffness: Result<Stiffness, NotEnough>,
}

/// Everything that is known about a filament, and everything that is not
#[derive(Clone, Debug)]
pub struct Report<'a> {
    filament: &'a Filament,
    /// Kinds of tests that nobody made with printed bars of this filament
    pub missing: Vec<Missing>,
    /// Values that do not go together
    pub conflicts: Vec<Conflict>,
    /// Strengths that the types of the solver have no place for yet, by their ids: those without a direction, and those
    /// that nobody found in their source. An answer has to stay below them in every direction and never rests on them
    pub dropped: Vec<String>,
    /// What it is enough for
    pub enough: Enough,
}

impl Filament {
    /// What is known, what is missing, and what does not go together
    pub fn report(&self) -> Report<'_> {
        let service = Service {
            lasts: Lasts::Moment,
            warmest: Temperature::ROOM,
        };
        Report {
            filament: self,
            missing: missing(self.facts()),
            conflicts: conflicts(self.facts()),
            dropped: self.dropped().map(|f| f.id.clone()).collect(),
            enough: Enough {
                in_layers: self
                    .by_the_rules(Question::Along, |p| {
                        p.strength_in_layers(Lines::Crossed, service)
                    })
                    .and_then(|limit| self.unless_others_are_lower(limit, false)),
                across_layers: self
                    .by_the_rules(Question::Across, |p| p.strength_across_layers(service))
                    .and_then(|limit| self.unless_others_are_lower(limit, true)),
                stiffness: self.by_the_rules(Question::Bends, |p| p.stiffness(service)),
            },
        }
    }

    /// The solver of this version knows nothing of treatment and water, so it gets only the bars that fit. Its reasons
    /// against all bars go first, since they say more
    fn by_the_rules<T>(
        &self,
        question: Question,
        find: impl Fn(&Profile) -> Result<T, Gap>,
    ) -> Result<T, NotEnough> {
        find(self.profile()).map_err(NotEnough::Gap)?;
        match self.lacks(question) {
            Lacks::Nothing => find(self.for_untreated()).map_err(NotEnough::Gap),
            lacks => Err(NotEnough::ByTheRules(lacks)),
        }
    }

    /// Strengths of the filament that may be of any direction, or that may not be right
    fn dropped(&self) -> impl Iterator<Item = &Fact> {
        self.facts().iter().filter(|f| {
            f.what == What::Strength
                && matches!(f.of, Of::TheLine | Of::ThisColor)
                && (f.pulled == Known::NotSaid || !f.confirmed.is_found())
        })
    }

    fn unless_others_are_lower(&self, limit: Limit, across: bool) -> Result<Limit, NotEnough> {
        let careful = limit.range().careful();
        let is_right = |f: &&Fact| match f.pulled.said() {
            Some(Pulled::AcrossLayers) => across,
            Some(Pulled::InLayers(_)) => !across,
            None => false,
        };
        // bars that were treated or dry are of another state, and hollow ones or warm ones take less for that reason
        let is_against = |f: &&Fact| {
            let is_full = f.settings.said().and_then(|s| s.infill_percent.said());
            let heat = f.measurement.as_ref().and_then(|m| m.temperature.said());
            f.what == What::Strength
                && is_own_print(f)
                && !matches!(f.treated, Known::Is(Treated::Was(_)))
                && !(self.takes_water().is_some() && f.water == Known::Is(Water::Dry))
                && is_full.is_some_and(|percent| *percent >= 100.0)
                && heat.is_none_or(|heat| *heat <= Temperature::ROOM)
        };
        let least = |f: &Fact| f.stress.as_ref().map(least);
        let own = self.facts().iter().filter(is_right).filter(is_against);
        let less = own.filter(|f| least(f).is_some_and(|least| least < careful));
        let caps = |f: &&Fact| f.stress.as_ref().is_some_and(|s| careful_end(s) < careful);
        let lower = less.chain(self.dropped().filter(caps));
        let lower: Vec<String> = lower.map(|f| f.id.clone()).collect();
        match lower.is_empty() {
            true => Ok(limit),
            false => Err(NotEnough::OthersAreLower(lower)),
        }
    }
}

/// Whether a fact is about printed bars of the chosen filament. Values of the line count for a color of it here
fn is_own(fact: &Fact) -> bool {
    fact.bars == Bars::Printed && matches!(fact.of, Of::TheLine | Of::ThisColor)
}

fn missing(facts: &[Fact]) -> Vec<Missing> {
    let has = |what: What, is_right: fn(Way) -> bool| {
        let is_known = |f: &&Fact| f.what == what && is_own(f) && f.confirmed.is_found();
        let mut own = facts.iter().filter(is_known);
        own.any(|f| is_right(Way::of(&f.pulled)))
    };
    let mut missing = Vec::new();
    for what in [
        What::Strength,
        What::Stiffness,
        What::Endured,
        What::CreepStrain,
        What::Fatigue,
    ] {
        if !has(what, Way::is_in_layers) {
            missing.push(Missing::InLayers(what));
        }
        if !has(what, |way| way == Way::AcrossLayers) {
            missing.push(Missing::AcrossLayers(what));
        }
    }
    if !facts.iter().any(|f| f.what == What::Calibration) {
        missing.push(Missing::Calibration);
    }
    missing
}

/// The least that a bar is known to have taken, or else the average, in MPa
fn least(values: &Values<Pressure>) -> f64 {
    match values {
        Values::Average {
            weakest: Known::Is(weakest),
            ..
        } => weakest.get().in_mpa(),
        Values::Each(bars) => bars
            .iter()
            .map(|b| b.get().in_mpa())
            .fold(f64::INFINITY, f64::min),
        Values::Average { of, .. } | Values::Unnamed(of) => of.get().in_mpa(),
    }
}

/// What is left of a value by the rule for all of them, in MPa: the average divided by 1.5, or less if the bars lie far
/// apart
fn careful_end(values: &Values<Pressure>) -> f64 {
    let average = average(values);
    let spread = match values {
        Values::Average {
            deviation: Known::Is(deviation),
            ..
        } => deviation.in_mpa(),
        _ => 0.0,
    };
    (average / 1.5)
        .min(average - 3.0 * spread)
        .min(least(values))
}

/// The value and what stands behind its `±`, whatever the source means by it, in MPa
fn spread(fact: &Fact) -> Option<(f64, f64)> {
    let behind = fact.spread.as_ref().map_or(0.0, |(s, _)| s.in_mpa());
    Some(match fact.stress.as_ref()? {
        Values::Average { of, .. } => (of.get().in_mpa(), behind),
        Values::Each(bars) => {
            let bars: Vec<f64> = bars.iter().map(|b| b.get().in_mpa()).collect();
            let average = bars.iter().sum::<f64>() / bars.len() as f64;
            let furthest = bars.iter().map(|b| (b - average).abs());
            (average, furthest.fold(0.0, f64::max))
        }
        Values::Unnamed(of) => (of.get().in_mpa(), 0.0),
    })
}

/// A value that nobody found in its document is compared too, since a gap to another one may show that it is wrong
fn conflicts(facts: &[Fact]) -> Vec<Conflict> {
    let named = |f: &Fact| (f.id.clone(), f.printed.clone());
    let own: Vec<&Fact> = facts.iter().filter(|f| is_own(f)).collect();
    let mut conflicts = Vec::new();
    for (i, a) in own.iter().enumerate() {
        for b in &own[i + 1..] {
            let way = Way::of(&a.pulled);
            if a.what != b.what || way != Way::of(&b.pulled) {
                continue;
            }
            let (Some((x, dx)), Some((y, dy))) = (spread(a), spread(b)) else {
                continue;
            };
            // sheets round to about three digits
            if (x - y).abs() > dx + dy + 0.005 * x.max(y) {
                conflicts.push(Conflict::Values {
                    what: a.what,
                    way,
                    two: [named(a), named(b)],
                    differs: differences(a, b),
                });
            }
        }
    }
    // the catalog has no words on the bars of some of these, so all of them are compared
    let yields = facts
        .iter()
        .filter(|f| f.what == What::Sheet(Kind::YieldStrength));
    for y in yields {
        let same = |f: &&Fact| f.what == What::Strength && f.pulled == y.pulled && f.of == y.of;
        for s in facts.iter().filter(same) {
            let is_above = |((y, _), (s, _))| y > 1.005 * s;
            if spread(y).zip(spread(s)).is_some_and(is_above) {
                conflicts.push(Conflict::YieldAboveStrength {
                    yields: named(y),
                    breaks: named(s),
                });
            }
        }
    }
    conflicts
}

/// What both sources say, and say differently
fn differences(a: &Fact, b: &Fact) -> Vec<&'static str> {
    let mut differs = Vec::new();
    fn is_other<T: PartialEq>(a: &Known<T>, b: &Known<T>) -> bool {
        match (a, b) {
            (Known::Is(a), Known::Is(b)) => a != b,
            _ => false,
        }
    }
    let is_other_state = is_other(&a.conditioning, &b.conditioning)
        || is_other(&a.treated, &b.treated)
        || is_other(&a.water, &b.water);
    if is_other_state {
        differs.push("treatment before the test");
    }
    if a.of != b.of {
        differs.push("color");
    }
    let degrees = |f: &Fact| {
        let heat = f.measurement.as_ref().map(|m| &m.temperature);
        heat.and_then(|t| t.said()).map(|t| t.in_celsius())
    };
    if degrees(a).zip(degrees(b)).is_some_and(|(a, b)| a != b) {
        differs.push("heat in the test");
    }
    let (Known::Is(p), Known::Is(q)) = (&a.settings, &b.settings) else {
        return differs;
    };
    let settings = [
        ("filling", is_other(&p.infill_percent, &q.infill_percent)),
        ("printer", is_other(&p.printer, &q.printer)),
        ("width of the nozzle", is_other(&p.nozzle, &q.nozzle)),
        (
            "heat of the nozzle",
            is_other(&p.nozzle_heat, &q.nozzle_heat),
        ),
        ("heat of the bed", is_other(&p.bed_heat, &q.bed_heat)),
        ("speed", is_other(&p.speed, &q.speed)),
        ("height of the layers", is_other(&p.layer, &q.layer)),
        ("walls", is_other(&p.walls, &q.walls)),
        ("pattern of the filling", is_other(&p.pattern, &q.pattern)),
        ("angles of the lines", is_other(&p.raster, &q.raster)),
    ];
    let is_changed = settings.into_iter().filter(|(_, is_other)| *is_other);
    differs.extend(is_changed.map(|(name, _)| name));
    differs
}

impl fmt::Display for Report<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            filament,
            missing,
            conflicts,
            dropped,
            enough,
        } = self;
        writeln!(f, "{}", filament.selection())?;
        if let Contents::More(more) = filament.contents() {
            let more = more.join(", ");
            writeln!(
                f,
                "This variant has something in it that the line does not have ({more}), so no value of the line is one of it"
            )?;
        }
        if let Some(reason) = filament.takes_water() {
            writeln!(
                f,
                "A part of it counts as damp unless you say that it stays dry, since {reason}"
            )?;
        }
        writeln!(f, "\nKnown")?;
        let mut cited = Cited::default();
        let mut groups: BTreeMap<(What, Way), Vec<&Fact>> = BTreeMap::new();
        for fact in filament.facts() {
            let group = groups.entry((fact.what, Way::of(&fact.pulled)));
            group.or_default().push(fact);
        }
        if groups.is_empty() {
            writeln!(f, "  nothing")?;
        }
        for ((what, way), facts) in &groups {
            writeln!(f, "  {what}, {way}")?;
            for fact in facts {
                write_fact(f, fact, cited.number(fact))?;
            }
        }
        writeln!(f, "\nMissing, from printed bars of this filament")?;
        for one in missing {
            writeln!(f, "  {one}")?;
        }
        if !conflicts.is_empty() {
            writeln!(f, "\nValues that do not go together")?;
        }
        for one in conflicts {
            writeln!(f, "  {one}")?;
        }
        if !dropped.is_empty() {
            writeln!(
                f,
                "\nNot handed to the solver yet, as the direction is not said or nobody found it in its source. An answer has to stay below these in every direction"
            )?;
        }
        for fact in filament.dropped() {
            writeln!(f, "  {} ({})", fact.printed, fact.id)?;
        }
        writeln!(f, "\nFor a load of a moment at up to {}", Temperature::ROOM)?;
        let limit = |limit: &Limit| {
            let range = limit.range();
            format!(
                "{:.1} MPa at the careful end, {:.1} on average",
                range.careful(),
                range.average()
            )
        };
        for (name, found) in [
            ("along the layers", &enough.in_layers),
            ("across the layers", &enough.across_layers),
        ] {
            match found {
                Ok(found) => writeln!(f, "  {name}: {}", limit(found))?,
                Err(gap) => writeln!(f, "  {name}: {}", brief(gap))?,
            }
        }
        match &enough.stiffness {
            Ok(found) => writeln!(
                f,
                "  stiffness: {:.0} to {:.0} MPa",
                found.least(),
                found.most()
            )?,
            Err(gap) => writeln!(f, "  stiffness: {}", brief(gap))?,
        }
        writeln!(f, "\nSources")?;
        for ((source, notes), number) in cited.0.iter().zip(1..) {
            writeln!(f, "  {number}. {source}")?;
            for note in notes {
                writeln!(f, "     {note}")?;
            }
        }
        Ok(())
    }
}

/// Documents in the order in which a report names them, each once with its notes
#[derive(Default)]
struct Cited<'a>(Vec<(&'a Source, BTreeSet<&'a str>)>);

impl<'a> Cited<'a> {
    /// The number of the source of this fact, from 1
    fn number(&mut self, fact: &'a Fact) -> usize {
        let is_it = |(s, _): &(&Source, _)| **s == fact.source;
        let at = self.0.iter().position(is_it).unwrap_or_else(|| {
            self.0.push((&fact.source, BTreeSet::new()));
            self.0.len() - 1
        });
        self.0[at].1.extend(fact.note.said().map(String::as_str));
        at + 1
    }
}

fn write_fact(f: &mut fmt::Formatter<'_>, fact: &Fact, source: usize) -> fmt::Result {
    let made = match fact.bars {
        Bars::Printed => "printed bars",
        Bars::NotPrinted => "bars that were not printed",
        Bars::NotSaid => "bars of an unknown kind",
    };
    write!(f, "    {}", fact.printed)?;
    match &fact.spread {
        Some((_, Known::Is(means))) => write!(f, " (± is the {means})")?,
        Some((_, Known::NotSaid)) => f.write_str(" (the source does not say what ± means)")?,
        None => {}
    }
    write!(f, ", {made}")?;
    if let Known::Is(conditioning) = &fact.conditioning {
        write!(f, ", before the test {conditioning}")?;
    }
    if let Known::Is(Treated::Was(_)) = &fact.treated {
        f.write_str(", which only tells about a part that is treated in the same way")?;
    }
    write!(f, ", {}", fact.of)?;
    if !fact.confirmed.is_found() {
        write!(f, ", {}", fact.confirmed)?;
    }
    writeln!(f, " [{source}: {}]", fact.id)
}

/// Why a measurement is not enough, in a few words
fn short(reason: &Unfit) -> &'static str {
    match reason {
        Unfit::OtherProduct(_) => "it is of another product",
        Unfit::OtherVariant { .. } => "it is not of this color",
        Unfit::NotPrinted => "bars not printed, or not said to be",
        Unfit::NotSolid(Known::Is(_)) => "bars with hollows",
        Unfit::NotSolid(Known::NotSaid) => "filling not said",
        Unfit::OtherLines(Known::Is(_)) => "lines ran another way",
        Unfit::OtherLines(Known::NotSaid) => "way of the lines not said",
        Unfit::TooCold {
            tested: Known::Is(_),
            ..
        } => "test too cold",
        Unfit::TooCold {
            tested: Known::NotSaid,
            ..
        } => "heat in the test not said",
        Unfit::NoStatistic => "not said to be an average",
        Unfit::TooShort => "test too short",
        Unfit::Broke => "bars broke",
    }
}

/// The reasons against the measurement that comes closest, or nothing if there is none of this kind
fn closest(gap: &NotEnough) -> Option<Vec<&'static str>> {
    let unfit = match gap {
        NotEnough::Gap(Gap::Evidence { unfit, .. }) => unfit,
        NotEnough::Gap(_) => return None,
        NotEnough::ByTheRules(_) => return Some(vec![NOT_BY_THE_RULES]),
        NotEnough::OthersAreLower(_) => return Some(vec!["other values of it are lower"]),
    };
    let reasons = unfit.iter().map(|data| {
        let mut reasons: Vec<_> = data.reasons.iter().map(short).collect();
        reasons.sort_unstable();
        reasons
    });
    reasons.min_by_key(Vec::len)
}

const NOT_BY_THE_RULES: &str =
    "bars treated, dry though the plastic takes water, too few, or nothing said about it";

/// Why there is no limit, with the reasons against what comes closest
fn brief(gap: &NotEnough) -> String {
    let short = closest(gap).map(|reasons| {
        let reasons = reasons.join(", ");
        format!(". What comes closest falls short: {reasons}")
    });
    let short = short.unwrap_or_default();
    match gap {
        NotEnough::Gap(Gap::Evidence { need, .. }) if !short.is_empty() => {
            format!("missing: {need}{short}")
        }
        NotEnough::Gap(gap) => gap.to_string(),
        NotEnough::ByTheRules(lacks) => format!("missing: {lacks}{short}"),
        NotEnough::OthersAreLower(ids) => format!(
            "no limit, since other values are lower than what the good bars give: {}",
            ids.join(", ")
        ),
    }
}

/// For how many products something is known well enough for an answer
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Standing {
    /// Products of which the solver takes it
    pub enough: Vec<String>,
    /// Products that have values of this kind, by all that is wrong with the closest one
    pub short_of: BTreeMap<Vec<&'static str>, usize>,
}

impl Standing {
    fn add<T>(&mut self, product: &str, found: &Result<T, NotEnough>) {
        match found {
            Ok(_) => self.enough.push(product.into()),
            Err(gap) => {
                if let Some(reasons) = closest(gap) {
                    *self.short_of.entry(reasons).or_default() += 1;
                }
            }
        }
    }
}

/// How many products have what, over the whole catalog without files of a user
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Totals {
    /// Products in the catalog
    pub products: usize,
    /// Those with a value of any kind, in one of the two datasets
    pub with_a_value: usize,
    /// Products by what was measured on them, how the bars were pulled and whether they were printed. Tests on
    /// single colors count here too, and values that nobody found in their documents do not
    pub by_kind: BTreeMap<(What, Way, bool), usize>,
    /// Strength along the layers, with crossed lines, for a load of a moment in a room
    pub in_layers: Standing,
    /// Strength across the layers, for the same
    pub across_layers: Standing,
    /// Products with values that do not go together, with what does not
    pub conflicts: Vec<(String, Conflict)>,
    /// Values of products that nobody has found in their documents, with why
    pub unconfirmed: Vec<String>,
    /// Products with a strength that the solver does not get yet, as in [`Report::dropped`]
    pub dropped: Vec<String>,
    /// Products that count as damp unless somebody says that they stay dry
    pub take_water: usize,
    /// For how many products each kind of question can be answered, and what the others lack
    pub outlook: BTreeMap<Question, Outlook>,
    /// Strength along the layers and across them, wherever somebody tested both on the same plastic
    pub layers: Vec<Layers>,
}

impl Totals {
    /// Counts all products, each without a variant
    pub fn count() -> Result<Self, FilamentError> {
        let catalog = Catalog::bundled()?;
        let mut totals = Self {
            products: catalog.products().len(),
            outlook: outlook()?,
            layers: layers()?,
            ..Self::default()
        };
        for product in catalog.products() {
            let filament = Filament::choose(&product.path, None, &[])?;
            totals.take_water += usize::from(filament.takes_water().is_some());
            if filament.facts().is_empty() {
                continue;
            }
            totals.with_a_value += 1;
            for fact in filament.facts() {
                if !fact.confirmed.is_found() {
                    let Fact {
                        id, what, printed, ..
                    } = fact;
                    let line = format!("{id}: {what} {printed}, {}", fact.confirmed);
                    totals.unconfirmed.push(line);
                }
            }
            let kind = |f: &Fact| (f.what, Way::of(&f.pulled), f.bars == Bars::Printed);
            let found = filament.facts().iter().filter(|f| f.confirmed.is_found());
            let kinds: BTreeSet<_> = found.map(kind).collect();
            for kind in kinds {
                *totals.by_kind.entry(kind).or_default() += 1;
            }
            let Report {
                enough,
                conflicts,
                dropped,
                ..
            } = filament.report();
            if !dropped.is_empty() {
                totals.dropped.push(product.path.clone());
            }
            totals.in_layers.add(&product.path, &enough.in_layers);
            totals
                .across_layers
                .add(&product.path, &enough.across_layers);
            let own = conflicts.into_iter().map(|c| (product.path.clone(), c));
            totals.conflicts.extend(own);
        }
        Ok(totals)
    }
}

impl fmt::Display for Totals {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            products,
            with_a_value,
            by_kind,
            in_layers,
            across_layers,
            conflicts,
            unconfirmed,
            dropped,
            take_water,
            layers,
            outlook,
        } = self;
        writeln!(
            f,
            "{products} products, {with_a_value} of them with a value"
        )?;
        for ((what, way, is_printed), count) in by_kind {
            let bars = match is_printed {
                true => "printed bars",
                false => "bars not printed, or not said to be",
            };
            writeln!(f, "  {what}, {way}, {bars}: {count}")?;
        }
        for (name, standing) in [("along", in_layers), ("across", across_layers)] {
            let enough = standing.enough.len();
            writeln!(
                f,
                "strength {name} the layers is known well enough for an answer: {enough}"
            )?;
            for product in &standing.enough {
                writeln!(f, "  {product}")?;
            }
            for (reasons, count) in &standing.short_of {
                writeln!(f, "  not for {count}: {}", reasons.join(", "))?;
            }
        }
        for (question, one) in outlook {
            writeln!(
                f,
                "{question}, for a part that was not treated: {} products with an answer of the solver today, {} by the rules",
                one.today,
                one.lacking(Lacks::Nothing).len()
            )?;
            for (lacks, products) in &one.products {
                if *lacks != Lacks::Nothing {
                    writeln!(f, "  {} lack {lacks}", products.len())?;
                }
                // nearly the whole catalog lacks these
                if !matches!(
                    lacks,
                    Lacks::PullAlong | Lacks::PullAcross | Lacks::TwoTests
                ) {
                    for product in products {
                        writeln!(f, "    {product}")?;
                    }
                }
            }
        }
        writeln!(f, "values that do not go together: {}", conflicts.len())?;
        for (product, conflict) in conflicts {
            writeln!(f, "  {product}: {conflict}")?;
        }
        writeln!(
            f,
            "products with a strength that the solver does not get yet, as the direction is not said or nobody found it in its source: {}",
            dropped.len()
        )?;
        writeln!(
            f,
            "values that nobody has found in their sources: {}",
            unconfirmed.len()
        )?;
        for line in unconfirmed {
            writeln!(f, "  {line}")?;
        }
        writeln!(
            f,
            "products that count as damp unless somebody says that they stay dry: {take_water}"
        )?;
        let others: Vec<&Layers> = layers.iter().filter(|l| !l.is_weakest_across()).collect();
        writeln!(
            f,
            "tests along and across the layers of the same plastic: {}, stronger across them in {}",
            layers.len(),
            others.len()
        )?;
        for layers in others {
            writeln!(f, "  {layers}")?;
        }
        Ok(())
    }
}
