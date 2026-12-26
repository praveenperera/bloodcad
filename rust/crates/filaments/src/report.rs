//! What is known about a chosen filament, what is missing, and where its sources disagree

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::slice::from_ref;

use feruscad_strength::{
    Assumption, Gap, Known, Lasts, Limit, LineWay, Lines, Pulled, Service, Source, Stiffness,
    Temperature, Treated, Unfit, Values,
};

use crate::catalog::Catalog;
use crate::contents::Contents;
use crate::filament::{Bars, Fact, Filament, FilamentError, Of, What};
use crate::layers::{Layers, layers};
use crate::outlook::{Lacks, Outlook, Question, Today, outlook, today};
use crate::published::Kind;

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
    pub(crate) fn of(pulled: &Pulled) -> Self {
        match pulled {
            Pulled::InLayers(Known::Is(LineWay::Along)) => Self::AlongLines,
            Pulled::InLayers(Known::Is(LineWay::Crossed)) => Self::CrossedLines,
            Pulled::InLayers(Known::Is(LineWay::Square)) => Self::SquareToLines,
            Pulled::InLayers(Known::NotSaid) => Self::InLayers,
            Pulled::AcrossLayers => Self::AcrossLayers,
            Pulled::NotSaid => Self::NotSaid,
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

/// What the solver knows about a load that comes and goes at once, in a room, on a part that was not treated. A limit that
/// does not [carry](Limit::carries) an answer only tells what breaks
#[derive(Clone, Debug, PartialEq)]
pub struct Enough {
    /// For pulls along the layers, with crossed lines as slicers print them
    pub in_layers: Result<Limit, Gap>,
    /// For pulls across the layers
    pub across_layers: Result<Limit, Gap>,
    /// For how far a part bends
    pub stiffness: Result<Stiffness, Gap>,
}

/// Everything that is known about a filament, and everything that is not
#[derive(Clone, Debug)]
pub struct Report<'a> {
    filament: &'a Filament,
    /// Kinds of tests that nobody made with printed bars of this filament
    pub missing: Vec<Missing>,
    /// Values that do not go together
    pub conflicts: Vec<Conflict>,
    /// What it is enough for
    pub enough: Enough,
}

impl Filament {
    /// What is known, what is missing, and what does not go together
    pub fn report(&self) -> Report<'_> {
        let service = Service::new(Lasts::Moment, Temperature::ROOM);
        let profile = self.profile();
        let edition = &self.selection().edition;
        Report {
            filament: self,
            missing: missing(self.facts(), edition),
            conflicts: conflicts(self.facts(), edition),
            enough: Enough {
                in_layers: profile.strength_in_layers(Lines::Crossed, &service),
                across_layers: profile.strength_across_layers(&service),
                stiffness: profile.stiffness(Lines::Crossed, &service),
            },
        }
    }
}

/// Whether a fact belongs to the chosen edition of the sheet, or none was chosen
fn is_selected_edition(fact: &Fact, edition: &Known<String>) -> bool {
    match (edition, &fact.edition) {
        (Known::Is(chosen), Known::Is(own)) => own == chosen,
        _ => true,
    }
}

/// Whether a fact is about printed bars of the chosen filament. Values of the line count for a color of it here
fn is_own(fact: &Fact) -> bool {
    fact.bars == Bars::Printed && matches!(fact.of, Of::TheLine | Of::ThisColor)
}

fn missing(facts: &[Fact], edition: &Known<String>) -> Vec<Missing> {
    let has = |what: What, is_right: fn(Way) -> bool| {
        let is_known = |f: &&Fact| {
            f.what == what && is_own(f) && is_selected_edition(f, edition) && f.confirmed.is_found()
        };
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
    if !facts
        .iter()
        .any(|f| f.what == What::Calibration && is_selected_edition(f, edition))
    {
        missing.push(Missing::Calibration);
    }
    missing
}

/// The value and what stands behind its `±`, whatever the source means by it, in MPa
fn spread(fact: &Fact) -> Option<(f64, f64)> {
    Some(match fact.stress.as_ref()? {
        Values::Average { of, spread, .. } => {
            let behind = spread.said().map_or(0.0, |s| s.by().in_mpa());
            (of.get().in_mpa(), behind)
        }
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
fn conflicts(facts: &[Fact], edition: &Known<String>) -> Vec<Conflict> {
    let named = |f: &Fact| (f.id.clone(), f.printed.clone());
    let own: Vec<&Fact> = facts
        .iter()
        .filter(|f| is_own(f) && is_selected_edition(f, edition))
        .collect();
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
        .filter(|f| f.what == What::Sheet(Kind::YieldStrength) && is_selected_edition(f, edition));
    for y in yields {
        let same = |f: &&Fact| {
            f.what == What::Strength
                && f.pulled == y.pulled
                && f.of == y.of
                && is_selected_edition(f, edition)
        };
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
    if is_other(&a.edition, &b.edition) {
        differs.push("edition of the data sheet");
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
            enough,
        } = self;
        writeln!(f, "{}", filament.selection())?;
        for warning in filament.profile().warnings() {
            writeln!(f, "Warning: {warning}")?;
        }
        let editions = filament.editions();
        if !editions.is_empty() && filament.selection().edition == Known::NotSaid {
            writeln!(
                f,
                "Editions of its data sheet give other averages, so a part of it only holds once somebody says which one belongs to the spool: {}",
                editions.join(", ")
            )?;
        }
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
                write_fact(f, fact, cited.number(fact), &filament.selection().edition)?;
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
        writeln!(f, "\nFor a load of a moment at up to {}", Temperature::ROOM)?;
        let mut assumptions: Vec<&Assumption> = Vec::new();
        for (name, question, found) in [
            ("along the layers", Question::Along, &enough.in_layers),
            ("across the layers", Question::Across, &enough.across_layers),
        ] {
            write!(f, "  {name}: ")?;
            match found {
                Ok(limit) => {
                    let range = limit.range();
                    match limit.carries() {
                        true => write!(f, "{:.1} MPa at the careful end", range.careful())?,
                        false => f.write_str(&brief(limit.gaps()))?,
                    }
                    // without bars like the part the other end is no number that anybody measured
                    if range.average() < f64::MAX {
                        write!(f, ", {:.1} on average", range.average())?;
                    }
                    assumptions.extend(limit.assumptions());
                }
                Err(gap) => f.write_str(&brief(from_ref(gap)))?,
            }
            write_lacks(f, filament.lacks(question))?;
        }
        f.write_str("  stiffness: ")?;
        match &enough.stiffness {
            Ok(found) => {
                match found.carries() {
                    true => write!(f, "{:.0} MPa at least", found.least())?,
                    false => f.write_str(&brief(found.gaps()))?,
                }
                if let Some(most) = found.most() {
                    write!(f, ", {most:.0} at most")?;
                }
                assumptions.extend(found.assumptions());
            }
            Err(gap) => f.write_str(&brief(from_ref(gap)))?,
        }
        write_lacks(f, filament.lacks(Question::Bends))?;
        let mut told: Vec<String> = Vec::new();
        for assumption in assumptions {
            let assumption = assumption.to_string();
            if !told.contains(&assumption) {
                writeln!(f, "  taken for granted: {assumption}")?;
                told.push(assumption);
            }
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

fn write_lacks(f: &mut fmt::Formatter<'_>, lacks: Lacks) -> fmt::Result {
    match lacks {
        Lacks::Nothing => writeln!(f),
        lacks => writeln!(f, ". For an answer it lacks {lacks}"),
    }
}

fn write_fact(
    f: &mut fmt::Formatter<'_>,
    fact: &Fact,
    source: usize,
    chosen_edition: &Known<String>,
) -> fmt::Result {
    let made = match fact.bars {
        Bars::Printed => "printed bars",
        Bars::NotPrinted => "bars that were not printed",
        Bars::NotSaid => "bars of an unknown kind",
    };
    write!(f, "    {}", fact.printed)?;
    if let Some(Values::Average {
        spread: Known::Is(spread),
        ..
    }) = &fact.stress
    {
        match spread.means() {
            Known::Is(means) => write!(f, " (± is the {means})")?,
            Known::NotSaid => f.write_str(" (the source does not say what ± means)")?,
        }
    }
    if let Some(larger) = &fact.larger {
        write!(
            f,
            ", and {} in its {}, of which the larger ± counts",
            larger.result.numbers(),
            larger.edition
        )?;
    }
    write!(f, ", {made}")?;
    if let Known::Is(conditioning) = &fact.conditioning {
        write!(f, ", before the test {conditioning}")?;
    }
    if let Known::Is(Treated::Was(_)) = &fact.treated {
        f.write_str(", which only tells about a part that is treated in the same way")?;
    }
    write!(f, ", {}", fact.of)?;
    if let Known::Is(edition) = &fact.edition {
        write!(f, ", data sheet {edition}")?;
    }
    if !is_selected_edition(fact, chosen_edition) {
        f.write_str(", not of the chosen edition")?;
    }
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
        Unfit::OtherGrade { .. } => "it is not of this grade",
        Unfit::OtherRevision {
            asked: Known::NotSaid,
            ..
        } => {
            "another edition of the sheet gives other averages, and nobody named the one of the spool"
        }
        Unfit::OtherRevision {
            tested: Known::NotSaid,
            ..
        } => "it does not say to which edition of the sheet its plastic belongs",
        Unfit::OtherRevision { .. } => "it is not of this edition of the sheet",
        Unfit::NotPrinted => "bars not printed, or not said to be",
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
        Unfit::OtherHeat { .. } => "bars not as warm as the part",
        Unfit::NotSolid(_) => "bars not full",
        Unfit::OtherTreatment {
            tested: Known::Is(_),
            ..
        } => "bars treated in another way",
        Unfit::OtherTreatment {
            tested: Known::NotSaid,
            ..
        } => "treatment not said",
        Unfit::OtherWater {
            tested: Known::Is(_),
            ..
        } => "dry bars of a plastic that takes water",
        Unfit::OtherWater {
            tested: Known::NotSaid,
            ..
        } => "water in the bars not said",
        Unfit::OtherWay(_) => "printed in another way",
        Unfit::NeverHeldSoLong(_) => "printed in a way in which no bar held so long",
        Unfit::NoDirection => "direction not said",
        Unfit::InLayers => "pulled in the layers",
        Unfit::NotFound => "nobody found it in its source",
        Unfit::NoSpread => "nothing says how far the bars lie apart",
        Unfit::NothingSure => "bars too far apart for any sure strength",
        Unfit::NoStatistic => "not said to be an average",
        Unfit::TooShort => "test too short",
        Unfit::Broke => "bars broke",
    }
}

/// The reasons against the measurement that comes closest, or nothing if there is none of this kind
fn closest(gaps: &[Gap]) -> Option<Vec<&'static str>> {
    let unfit = gaps.iter().flat_map(|gap| match gap {
        Gap::Evidence { unfit, .. } => unfit.as_slice(),
        Gap::Model(_) => &[],
    });
    let reasons = unfit.map(|data| {
        let mut reasons: Vec<_> = data.reasons.iter().map(short).collect();
        reasons.sort_unstable();
        reasons
    });
    reasons.min_by_key(Vec::len)
}

/// Why no part holds by it, with the reasons against what comes closest
fn brief(gaps: &[Gap]) -> String {
    let needs = gaps.iter().map(|gap| match gap {
        Gap::Evidence { need, .. } => need.to_string(),
        Gap::Model(beyond) => beyond.to_string(),
    });
    let needs: Vec<String> = needs.collect();
    let short = closest(gaps).map(|reasons| {
        let reasons = reasons.join(", ");
        format!(". What comes closest falls short: {reasons}")
    });
    format!("missing: {}{}", needs.join(", "), short.unwrap_or_default())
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
    fn add(&mut self, product: &str, found: &Result<Limit, Gap>) {
        let gaps = match found {
            Ok(limit) if limit.carries() => return self.enough.push(product.into()),
            Ok(limit) => limit.gaps(),
            Err(gap) => from_ref(gap),
        };
        if let Some(reasons) = closest(gaps) {
            *self.short_of.entry(reasons).or_default() += 1;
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
    /// Products that count as damp unless somebody says that they stay dry
    pub take_water: usize,
    /// For how many products each kind of question can be answered, and what the others lack
    pub outlook: BTreeMap<Question, Outlook>,
    /// Which products get an answer today, and which only have the strengths
    pub today: Today,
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
            today: today()?,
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
                enough, conflicts, ..
            } = filament.report();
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
            take_water,
            layers,
            outlook,
            today,
        } = self;
        writeln!(
            f,
            "{products} products, {with_a_value} of them with a value"
        )?;
        for (what, own) in [
            ("with strengths in both directions", &today.strong_both_ways),
            (
                "that answer a question today, as they have a stiffness too",
                &today.answered,
            ),
        ] {
            writeln!(
                f,
                "products {what}, for a load of a moment on a part that was not treated: {}",
                own.len()
            )?;
            for product in own {
                writeln!(f, "  {product}")?;
            }
        }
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
                "{question}, for a part that was not treated: {} products with a limit",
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
