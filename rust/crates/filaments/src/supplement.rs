//! Engineering data that the catalog does not have: creep, fatigue, walls and filling, layers, calibration, own tests
//!
//! One JSON file per source, in `data/supplement/sources`. `rust/docs/filaments.md` describes the fields. A file of a
//! user has the same form, and everything in it is marked as theirs

mod editions;
mod read;

pub use editions::{
    About, Age, BendBar, Edition, EditionBars, EditionResult, KeptCopy, LargerSpread, MeltIndex,
    OtherSetting, PullBar, SameSeries, Shapes, Together,
};
pub(crate) use read::date;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::OnceLock;

use feruscad_strength::{
    Date, Known, LineWay, Outcome, Pulled, Temperature, Treated, Values, Water,
};
use feruscad_units::{Force, Length, Positive, Pressure, Time};
use serde::{Deserialize, Serialize};

use crate::catalog::{Catalog, DataError, DatasetVersion, Product};
use crate::confirmed::{self, Comparisons, Confirmed, Current};
use crate::digest::sha256;
use crate::published::{Kind, Process, Published, Specimen};
use editions::Present;

const INDEX: &str = include_str!("../data/supplement/index.json");

/// Every file of the dataset, by name
const FILES: &[(&str, &str)] = &include!("../data/supplement/files.in");

/// Which values of the catalog were compared with their documents
const CONFIRMED: &str = include_str!("../data/supplement/confirmed.json");

/// Who answers for a number
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Whose {
    /// The dataset in this program
    Dataset,
    /// A user, in a file of theirs with this name
    User(String),
}

/// What a source is
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SourceKind {
    /// A paper that others have read before it was printed
    Paper,
    /// A document of the maker
    DataSheet,
    /// A body that writes standards or tests for them
    StandardsBody,
    /// Bars that somebody printed and broke, who tells of it here
    OwnTest,
}

/// The document that a file of records was read from
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Document {
    /// The name of its file, such as `petg-creep-2025`
    pub id: String,
    /// What it is
    pub kind: SourceKind,
    /// Its title
    pub title: String,
    /// Who wrote it
    pub by: String,
    /// Where it can be read, or where the notes of an own test are
    pub address: String,
    /// When it came out, as written
    pub published: Known<String>,
    /// Its version
    pub revision: Known<String>,
    /// Under which licence it can be passed on. Only numbers are taken from it, whatever this says
    pub licence: Known<String>,
    /// When it was read for these records
    pub read_on: Date,
    /// What a reader has to know before relying on it
    pub note: Known<String>,
}

/// In one line with what decides about its values: whether they are of a line or of one spool, which values of the
/// catalog came from there, and for which version of the product they are
impl fmt::Display for Document {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            id: _,
            kind,
            title: _,
            by: _,
            address,
            published,
            revision,
            licence: _,
            read_on: _,
            note: _,
        } = self;
        let kind = match kind {
            SourceKind::Paper => "paper",
            SourceKind::DataSheet => "data sheet",
            SourceKind::StandardsBody => "standards body",
            SourceKind::OwnTest => "own test",
        };
        write!(
            f,
            "{kind}, {address}, published: {published}, revision: {revision}"
        )
    }
}

/// The color or variant of a catalog product that was tested
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Color {
    /// This one. It is an id of the catalog
    Is(String),
    /// The words of the source, which fit no variant, or more than one
    Unclear(String),
    /// The source says nothing
    NotSaid,
}

/// Which filament was tested
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Tested {
    /// A product of the catalog
    Catalog {
        /// Its path, such as `devil_design/PETG/petg`
        product: String,
        /// Its color
        color: Color,
    },
    /// A product that the source names and the catalog does not have
    Named {
        /// Who sells it
        maker: String,
        /// The product line
        line: Known<String>,
        /// Its color
        color: Known<String>,
    },
    /// The source names no product. The words that it has instead, such as `PLA`
    NotNamed(String),
}

impl fmt::Display for Tested {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Catalog { product, color } => match color {
                Color::Is(id) => write!(f, "{product}, {id}"),
                Color::Unclear(words) => write!(f, "{product}, color \"{words}\""),
                Color::NotSaid => write!(f, "{product}, color not said"),
            },
            Self::Named { maker, line, color } => {
                write!(f, "{maker}, line {line}, color {color}")
            }
            Self::NotNamed(words) => write!(f, "{words}, product not named"),
        }
    }
}

/// Values of several bars, as the source gives them
#[derive(Clone, Debug, PartialEq)]
pub struct Results<Q> {
    /// In the form that an answer reads them in
    pub values: Values<Q>,
    /// The numbers and the unit of the source
    pub printed: String,
}

/// Where the count of creep starts
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Counted {
    /// It is all of the strain, with what the load does at once
    AllStrain,
    /// It is only what came after the first moment
    AfterTheFirstMoment,
}

/// What a printer was asked to print
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Size {
    /// An outer size in the plane of the bed
    Flat,
    /// A height
    Height,
    /// The width of a hole
    Hole,
}

/// How a load came and went
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Loading {
    /// Along the bar
    Pull,
    /// Across the bar, so that only its skin has the highest stress
    Bend,
}

/// What was measured
#[derive(Clone, Debug, PartialEq)]
pub enum Measured {
    /// The largest stress in a pull
    Strength(Results<Pressure>),
    /// The stiffness in a pull
    Stiffness(Results<Pressure>),
    /// The largest stress in a bend
    BendingStrength(Results<Pressure>),
    /// The stiffness in a bend
    BendingStiffness(Results<Pressure>),
    /// The largest force on a bar whose hollows give it no clear section
    Load(Results<Force>),
    /// A load that stayed, up to the end of the test or of the bar
    Endured {
        /// In the bar at the start
        stress: Positive<Pressure>,
        /// How long
        time: Positive<Time>,
        /// How it ended
        outcome: Outcome,
        /// The numbers and units of the source
        printed: String,
    },
    /// How far a bar gave way under a load that stayed
    CreepStrain {
        /// In the bar at the start
        stress: Positive<Pressure>,
        /// After how long
        time: Positive<Time>,
        /// The strain
        percent: f64,
        /// Where the count starts
        counted: Counted,
        /// The numbers and units of the source
        printed: String,
    },
    /// A load that came and went, in a pull or in a bend that turns
    Fatigue {
        /// How the bar was loaded
        loading: Loading,
        /// The highest stress of a cycle
        highest: Positive<Pressure>,
        /// The lowest stress over the highest, below zero if it changes its sign
        ratio: f64,
        /// Cycles in a second
        hertz: Known<f64>,
        /// How many
        cycles: u64,
        /// How it ended
        outcome: Outcome,
        /// The numbers and units of the source
        printed: String,
    },
    /// How far a printer misses a size
    Calibration {
        /// The size in the model
        asked: Positive<Length>,
        /// The size of the print
        got: Positive<Length>,
        /// Of what
        size: Size,
        /// The numbers and units of the source
        printed: String,
    },
}

impl Measured {
    /// In words
    pub fn name(&self) -> &'static str {
        match self {
            Self::Strength(_) => "strength",
            Self::Stiffness(_) => "stiffness",
            Self::BendingStrength(_) => "bending strength",
            Self::BendingStiffness(_) => "bending stiffness",
            Self::Load(_) => "load",
            Self::Endured { .. } => "endured",
            Self::CreepStrain { .. } => "creep strain",
            Self::Fatigue { .. } => "fatigue",
            Self::Calibration { .. } => "calibration",
        }
    }

    /// The numbers and units of the source
    pub fn as_printed(&self) -> &str {
        match self {
            Self::Strength(r)
            | Self::Stiffness(r)
            | Self::BendingStrength(r)
            | Self::BendingStiffness(r) => &r.printed,
            Self::Load(r) => &r.printed,
            Self::Endured { printed, .. }
            | Self::CreepStrain { printed, .. }
            | Self::Fatigue { printed, .. }
            | Self::Calibration { printed, .. } => printed,
        }
    }

    /// What the numbers alone do not tell, and an answer depends on
    fn beside_the_numbers(&self) -> Option<String> {
        fn meaning<Q>(results: &Results<Q>) -> Option<String> {
            match &results.values {
                Values::Average {
                    spread: Known::Is(spread),
                    ..
                } => Some(format!("meaning of the ±: {}", spread.means())),
                _ => None,
            }
        }
        match self {
            Self::Strength(r)
            | Self::Stiffness(r)
            | Self::BendingStrength(r)
            | Self::BendingStiffness(r) => meaning(r),
            Self::Load(r) => meaning(r),
            Self::CreepStrain { counted, .. } => Some(match counted {
                Counted::AllStrain => "all strain".into(),
                Counted::AfterTheFirstMoment => "strain after the first moment".into(),
            }),
            Self::Fatigue { loading, hertz, .. } => {
                let loading = match loading {
                    Loading::Pull => "pulled",
                    Loading::Bend => "bent",
                };
                Some(format!("{loading} at {hertz} Hz"))
            }
            Self::Endured { .. } | Self::Calibration { .. } => None,
        }
    }
}

/// How the bars were made
#[derive(Clone, Debug, PartialEq)]
pub enum Made {
    /// By a printer that melts lines of plastic
    Printed(Box<Settings>),
    /// In a mold, so without lines and layers
    Molded,
    /// It is the filament as it comes from the spool
    Strand,
}

/// How a bar was printed
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// The printer
    pub printer: Known<String>,
    /// Width of the nozzle
    pub nozzle: Known<Positive<Length>>,
    /// Height of a layer
    pub layer: Known<Positive<Length>>,
    /// Number of walls
    pub walls: Known<u64>,
    /// How much of the inside is plastic, as it was set
    pub infill_percent: Known<f64>,
    /// The pattern of the filling, as written
    pub pattern: Known<String>,
    /// The angles of the lines, as written, such as `±45°`
    pub raster: Known<String>,
    /// Heat of the nozzle
    pub nozzle_heat: Known<Temperature>,
    /// Heat of the bed
    pub bed_heat: Known<Temperature>,
    /// In mm/s
    pub speed: Known<f64>,
}

impl fmt::Display for Settings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            printer,
            nozzle,
            layer,
            walls,
            infill_percent,
            pattern,
            raster,
            nozzle_heat,
            bed_heat,
            speed,
        } = self;
        let mm = |length: &Known<Positive<Length>>| match length {
            Known::Is(length) => format!("{} mm", length.get().in_mm()),
            Known::NotSaid => Known::<String>::NotSaid.to_string(),
        };
        write!(
            f,
            "{infill_percent} % filled, printer: {printer}, nozzle: {} at {nozzle_heat}, bed: {bed_heat}, layers: {}, speed in mm/s: {speed}, walls: {walls}, pattern: {pattern}, raster: {raster}",
            mm(nozzle),
            mm(layer)
        )
    }
}

/// How a number came out of the source
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reading {
    /// It is printed there
    Printed,
    /// It was read off a graph, this close, in the unit of the record
    OffAGraph {
        /// How far it may be off to either side
        within: f64,
        /// What somebody read who did not know the first reading
        again: f64,
    },
}

impl fmt::Display for Reading {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Printed => f.write_str("printed in the source"),
            Self::OffAGraph { within, again } => write!(
                f,
                "read off a graph, by a second reader as {again}, and may be off by {within}"
            ),
        }
    }
}

/// One thing that was measured, with everything that its source says about it
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    /// The names of the file and the record, such as `petg-creep-2025/x-37`
    pub id: String,
    /// Who answers for it
    pub whose: Whose,
    /// Which filament
    pub tested: Tested,
    /// What was measured
    pub measured: Measured,
    /// How many bars
    pub bars: Known<u64>,
    /// The rules of the test
    pub standard: Known<String>,
    /// How the bars were made
    pub made: Known<Made>,
    /// How they were pulled, for printed bars
    pub pulled: Pulled,
    /// What was done to them before the test, as written
    pub conditioning: Known<String>,
    /// Whether that was a treatment that changes the plastic
    pub treated: Known<Treated>,
    /// How much water they held
    pub water: Known<Water>,
    /// How warm they were in the test
    pub temperature: Known<Temperature>,
    /// Of the air in the test
    pub humidity_percent: Known<f64>,
    /// The table, the figure or the section
    pub found: String,
    /// How the number was read
    pub reading: Reading,
    /// What a reader has to know before relying on it
    pub note: Known<String>,
}

/// In one line with everything that a limit depends on, so that two of them differ if an answer could. A new field does
/// not compile until somebody has decided whether it belongs here
impl fmt::Display for Record {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            id: _,
            whose: _,
            tested,
            measured,
            bars,
            standard,
            made,
            pulled,
            conditioning,
            treated,
            water,
            temperature,
            humidity_percent,
            found: _,
            reading,
            note: _,
        } = self;
        let (kind, printed) = (measured.name(), measured.as_printed());
        write!(f, "{tested}: {kind} {printed}")?;
        if let Some(more) = measured.beside_the_numbers() {
            write!(f, ", {more}")?;
        }
        write!(f, ", {}", in_words(pulled))?;
        let treatment = treatment(treated);
        match made {
            Known::Is(Made::Printed(settings)) => write!(f, ", printed, {settings}")?,
            Known::Is(Made::Molded) => f.write_str(", molded")?,
            Known::Is(Made::Strand) => f.write_str(", strand")?,
            Known::NotSaid => f.write_str(", how it was made not said")?,
        }
        write!(
            f,
            ", bars {bars}, at {temperature}, humidity in %: {humidity_percent}, before the test: {conditioning}, treatment: {treatment}, water: {water}, by {standard}"
        )?;
        if let Reading::OffAGraph { .. } = reading {
            write!(f, ", {reading}")?;
        }
        Ok(())
    }
}

pub(crate) fn in_words(pulled: &Pulled) -> &'static str {
    match pulled {
        Pulled::InLayers(Known::Is(LineWay::Along)) => "along the lines",
        Pulled::InLayers(Known::Is(LineWay::Crossed)) => "crossed lines",
        Pulled::InLayers(Known::Is(LineWay::Square)) => "square to the lines",
        Pulled::InLayers(Known::NotSaid) => "in the layers",
        Pulled::AcrossLayers => "across the layers",
        Pulled::NotSaid => "direction not said",
    }
}

/// The treatment in the words of the index, which have to stay the same as long as the data do
fn treatment(treated: &Known<Treated>) -> &str {
    match treated {
        Known::Is(Treated::No) => "none",
        Known::Is(Treated::Was(how)) => how,
        Known::NotSaid => "not said",
    }
}

/// The rules of the tests that a sheet names for a whole kind of test, so for bars in each direction
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Standards {
    /// Of pulls
    pub pull: Known<String>,
    /// Of bends
    pub bend: Known<String>,
}

impl Standards {
    /// The one for a value of this kind
    pub fn of(&self, kind: Kind) -> &Known<String> {
        match kind {
            Kind::TensileModulus
            | Kind::TensileStrength
            | Kind::YieldStrength
            | Kind::ElongationAtBreak => &self.pull,
            Kind::FlexuralModulus | Kind::FlexuralStrength => &self.bend,
            Kind::ImpactStrength
            | Kind::ImpactStrengthNotched
            | Kind::HeatDeflection045
            | Kind::HeatDeflection18
            | Kind::VicatSoftening => &Known::NotSaid,
        }
    }
}

/// How bars were printed whose values the catalog took from the same data sheet without telling it
///
/// It holds for every printed value that the catalog has of these products from the address of the document
#[derive(Clone, Debug, PartialEq)]
pub struct CatalogBars {
    /// The names of the file and the entry, such as `polymaker-polylite-pla/bars`
    pub id: String,
    /// Paths of the products
    pub products: Vec<String>,
    /// How the bars were printed
    pub settings: Box<Settings>,
    /// How the lines ran in bars that were pulled in the plane of their layers
    pub lines: Known<LineWay>,
    /// What was done to the bars before the test, as written
    pub conditioning: Known<String>,
    /// Whether that was a treatment that changes the plastic
    pub treated: Known<Treated>,
    /// How much water they held
    pub water: Known<Water>,
    /// The rules of the tests, for values that the catalog has without any
    pub standards: Standards,
    /// How warm they were in the test
    pub temperature: Known<Temperature>,
    /// Where the sheet says it
    pub found: String,
    /// What a reader has to know before relying on it
    pub note: Known<String>,
}

impl fmt::Display for CatalogBars {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            id: _,
            products,
            settings,
            lines,
            conditioning,
            treated,
            water,
            standards: Standards { pull, bend },
            temperature,
            found: _,
            note: _,
        } = self;
        let lines = match lines {
            Known::Is(_) => in_words(&Pulled::InLayers(lines.clone())),
            Known::NotSaid => "way of the lines not said",
        };
        let treatment = treatment(treated);
        write!(
            f,
            "bars of the catalog values of {}: {settings}, {lines}, at {temperature}, before the test: {conditioning}, treatment: {treatment}, water: {water}, pulls by {pull}, bends by {bend}",
            products.join(", "),
        )
    }
}

/// That a maker sells another recipe in the place of a product
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replaced {
    /// The path of the old one in the catalog
    pub old: String,
    /// The path of the one that is sold now
    pub new: String,
    /// Where the maker says it
    pub address: String,
    /// When it was read
    pub read_on: Date,
    /// What stands there
    pub found: String,
}

/// One document and what was read from it
#[derive(Clone, Debug, PartialEq)]
pub struct SourceFile {
    /// The document
    pub document: Document,
    /// What was read. It is empty only if there are `catalog_bars`
    pub records: Vec<Record>,
    /// What the document says about the bars behind values of the catalog
    pub catalog_bars: Vec<CatalogBars>,
    /// The bars that the document draws. Only read where other editions are compared with it
    pub shapes: Option<Shapes>,
    /// Other editions of the document that tell about the same bars. None without `shapes`
    pub editions: Vec<Edition>,
    /// Which products the one of this document replaces
    pub replaces: Vec<Replaced>,
}

impl SourceFile {
    /// Reads a file. One wrong record refuses all of it
    pub fn read(name: &str, text: &str, whose: &Whose) -> Result<Self, DataError> {
        read::source_file(name, text, whose)
    }

    /// Refuses a product or a variant that the catalog does not have, so that no record hangs in the air
    pub fn check_products(&self, catalog: &Catalog) -> Result<(), DataError> {
        for record in &self.records {
            let Tested::Catalog { product, color } = &record.tested else {
                continue;
            };
            let variant = match color {
                Color::Is(id) => Some(id.as_str()),
                Color::Unclear(_) | Color::NotSaid => None,
            };
            chosen(catalog, &record.id, product, variant)?;
        }
        for bars in &self.catalog_bars {
            for path in &bars.products {
                let product = chosen(catalog, &bars.id, path, None)?;
                self.check_bars(bars, product)?;
            }
        }
        for Replaced { old, new, .. } in &self.replaces {
            for path in [old, new] {
                chosen(
                    catalog,
                    &format!("{}, replaces", self.document.id),
                    path,
                    None,
                )?;
            }
        }
        Ok(())
    }

    /// What all editions of the document say together, by the ids of the records and of the `catalog_bars`
    ///
    /// Every average, standard and shape of an edition is compared with the present one, and an edition that was not read
    /// to the end is refused. One other standard or shape anywhere in it, and it tells nothing about any of the bars. One
    /// other average, and nobody knows which of the two a spool is
    pub fn together(&self, catalog: &Catalog) -> Result<BTreeMap<String, Together>, DataError> {
        let mut present: Vec<(String, About, Present<'_>)> = Vec::new();
        for bars in &self.catalog_bars {
            let about = About::CatalogBars(bars.id.clone());
            if !self.has_edition_about(&about) {
                continue;
            }
            let mut all = bars.products.iter().map(|path| {
                let product = chosen(catalog, &bars.id, path, None)?;
                Ok(EditionResult::of_catalog(product, &self.document.address))
            });
            let results = all.next().transpose()?.unwrap_or_default();
            for other in all {
                if other? != results {
                    let what = "an edition can only be compared for products with the same values";
                    return Err(DataError::at(format!("{}, products", bars.id), &what));
                }
            }
            present.push((bars.id.clone(), about, Present::of_bars(bars, results)));
        }
        if self.has_edition_about(&About::Records) {
            let mut results = Vec::with_capacity(self.records.len());
            for record in &self.records {
                let place = format!("{}, measured", record.id);
                let what = "an edition cannot be compared with this";
                let result = EditionResult::of_record(record);
                results.push(result.ok_or_else(|| DataError::at(place, &what))?);
            }
            for record in &self.records {
                if let Some(own) = Present::of_record(record, results.clone()) {
                    present.push((record.id.clone(), About::Records, own));
                }
            }
        }
        let mut averages: BTreeMap<(&str, &About), String> = BTreeMap::new();
        let mut tests: BTreeMap<(&str, &About), String> = BTreeMap::new();
        for edition in &self.editions {
            for bars in &edition.bars {
                let Some((.., own)) = present.iter().find(|(_, about, _)| *about == bars.about)
                else {
                    let what = "it is about bars that the file does not have";
                    return Err(DataError::at(edition.id.clone(), &what));
                };
                let key = (edition.id.as_str(), &bars.about);
                let found = own.other_average(bars);
                if let Some(average) = found.map_err(|e| DataError::at(edition.id.clone(), &e))? {
                    // a filament takes other averages for the values of the catalog only, so these would be lost
                    if bars.about == About::Records {
                        let what = "an edition with other averages cannot be about records yet";
                        return Err(DataError::at(edition.id.clone(), &what));
                    }
                    let why = format!("{} gives {average}", edition.name());
                    averages.entry(key).or_insert(why);
                }
                let all = present.iter().filter(|(_, about, _)| *about == bars.about);
                let standard = all.filter_map(|(.., own)| own.other_standard(&edition.standards));
                let shape = self
                    .shapes
                    .as_ref()
                    .and_then(|own| own.other(&edition.shapes));
                let lacked = bars
                    .lacks
                    .first()
                    .map(|(kind, direction)| format!("lacks {kind} {direction}"));
                if let Some(test) = standard.chain(shape).chain(lacked).next() {
                    let why = format!("{} gives {test}", edition.name());
                    tests.entry(key).or_insert(why);
                }
            }
        }
        let revision_key = |text: &str| text.trim().to_ascii_lowercase();
        let mut together = BTreeMap::new();
        for (id, about, own) in &present {
            let others: Vec<(&Edition, &EditionBars)> = (self.editions.iter())
                .flat_map(|e| e.bars.iter().map(move |bars| (e, bars)))
                .filter(|(_, bars)| bars.about == *about)
                .collect();
            let mut rivals = Vec::new();
            let mut same_series = Vec::new();
            let mut other_tests = Vec::new();
            for pair @ (edition, _) in others {
                let key = (edition.id.as_str(), about);
                if averages.contains_key(&key) {
                    rivals.push(pair);
                } else if tests.contains_key(&key) {
                    other_tests.push(pair);
                } else {
                    same_series.push(pair);
                }
            }
            let all = if let Some((first, _)) = rivals.first() {
                let Known::Is(present_revision) = &self.document.revision else {
                    let what =
                        "the present edition needs a version too, so that somebody can name it";
                    return Err(DataError::at(first.id.clone(), &what));
                };
                let mut seen = BTreeSet::from([revision_key(present_revision)]);
                for (edition, _) in &rivals {
                    if !seen.insert(revision_key(&edition.revision)) {
                        let what = format!(
                            "another edition already uses version \"{}\"",
                            edition.revision
                        );
                        return Err(DataError::at(edition.id.clone(), &what));
                    }
                }
                let why = averages[&(first.id.as_str(), about)].clone();
                let editions = rivals.iter().map(|(e, _)| e.id.clone()).collect();
                let same_series = (!same_series.is_empty()).then(|| own.merge_series(&same_series));
                Together::OtherAverages {
                    why,
                    editions,
                    same_series,
                }
            } else if let Some((first, _)) = other_tests.first() {
                Together::OtherTests {
                    why: tests[&(first.id.as_str(), about)].clone(),
                }
            } else {
                own.with(&same_series)
            };
            together.insert(id.clone(), all);
        }
        Ok(together)
    }

    fn has_edition_about(&self, about: &About) -> bool {
        let mut bars = self.editions.iter().flat_map(|e| &e.bars);
        bars.any(|b| b.about == *about)
    }

    /// That the catalog has values from this document, and says nothing about their bars that this could contradict
    fn check_bars(&self, bars: &CatalogBars, product: &Product) -> Result<(), DataError> {
        let bad = |what: &str| {
            let place = format!("{}, products", bars.id);
            Err(DataError::at(place, &format!("{}: {what}", product.path)))
        };
        let mut values = (product.mechanical.iter())
            .filter(|v| v.source_url == self.document.address)
            .peekable();
        if values.peek().is_none() {
            return bad("the catalog has no value of it from this address");
        }
        for value in values {
            if value.process() == Process::Moulded {
                return bad("the catalog says that its bars were molded");
            }
            if value.specimen.as_ref().is_some_and(Specimen::has_settings) {
                return bad("the catalog itself says how its bars were printed");
            }
            let named = bars.standards.of(value.property).said();
            if let (Some(sheet), Some(own)) = (named, &value.standard)
                && sheet != own
            {
                return bad(&format!(
                    "the catalog names {own} for a value, and not {sheet}"
                ));
            }
        }
        Ok(())
    }
}

/// The product with this path, and this variant in it
fn chosen<'a>(
    catalog: &'a Catalog,
    record: &str,
    path: &str,
    variant: Option<&str>,
) -> Result<&'a Product, DataError> {
    let place = || format!("{record}, product");
    let choice = catalog
        .choose(path, variant)
        .map_err(|e| DataError::at(place(), &e))?;
    let is_path = choice.product().path == path;
    let is_id = choice.variant().map(|v| v.id.as_str()) == variant;
    match is_path && is_id {
        true => Ok(choice.product()),
        false => Err(DataError::at(
            place(),
            &"a product and its variant are named by their path and id, not by a uuid",
        )),
    }
}

/// The version of the supplement and the digests of its files. What does not fit it is refused
///
/// It has every document and every record in one line too, so that a change shows which of them it changes
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Index {
    /// Such as `1.0.0`
    pub version: String,
    /// The digest of each file
    pub files: BTreeMap<String, String>,
    /// What each document and each record says, by their ids
    pub records: BTreeMap<String, String>,
}

impl Index {
    /// The index of these files
    pub fn of(version: &str, files: &[(&str, &str)], confirmed: &str) -> Result<Self, DataError> {
        let mut index = Self {
            version: version.into(),
            files: BTreeMap::new(),
            records: BTreeMap::new(),
        };
        for (name, text) in files {
            let digest = sha256(text.as_bytes());
            if index.files.insert((*name).into(), digest).is_some() {
                return Err(DataError::at(*name, &"the file is there twice"));
            }
            let file = SourceFile::read(name, text, &Whose::Dataset)?;
            let says = file.document.to_string();
            index.records.insert(file.document.id, says);
            for record in file.records {
                let says = record.to_string();
                index.records.insert(record.id, says);
            }
            for bars in file.catalog_bars {
                let says = bars.to_string();
                index.records.insert(bars.id, says);
            }
            if let Some(shapes) = file.shapes {
                index
                    .records
                    .insert(format!("{name}/shapes"), shapes.to_string());
            }
            for edition in file.editions {
                let says = edition.to_string();
                index.records.insert(edition.id, says);
            }
            for Replaced {
                old, new, address, ..
            } in file.replaces
            {
                let id = format!("{name}/replaces {old}");
                let says = format!("{new} is sold in the place of {old}, by {address}");
                if index.records.insert(id.clone(), says).is_some() {
                    return Err(DataError::at(id, &"it is there twice"));
                }
            }
        }
        let digest = sha256(confirmed.as_bytes());
        index.files.insert(confirmed::FILE.into(), digest);
        index.records.extend(Comparisons::read(confirmed)?.lines());
        Ok(index)
    }

    /// Reads an index
    pub fn read(text: &str) -> Result<Self, DataError> {
        serde_json::from_str(text).map_err(|e| DataError::at("index.json", &e))
    }

    /// As it is written to a file
    pub fn to_text(&self) -> String {
        #[expect(clippy::expect_used, reason = "maps of texts always make JSON")]
        let text = serde_json::to_string_pretty(self).expect("an index makes JSON");
        text + "\n"
    }
}

/// Everything that was read beside the catalog
#[derive(Clone, Debug)]
pub struct Supplement {
    sources: Vec<SourceFile>,
    together: BTreeMap<String, Together>,
    confirmed: Current,
    version: DatasetVersion,
}

impl Supplement {
    /// The dataset in this program. It is read once, and compared with its index and the products of the catalog
    pub fn bundled() -> Result<&'static Self, DataError> {
        static SUPPLEMENT: OnceLock<Result<Supplement, DataError>> = OnceLock::new();
        let read = || Self::read(INDEX, FILES, CONFIRMED, Catalog::bundled()?);
        SUPPLEMENT.get_or_init(read).as_ref().map_err(Clone::clone)
    }

    /// Reads a dataset. A file that is not the one of the index is refused
    pub fn read(
        index: &str,
        files: &[(&str, &str)],
        confirmed: &str,
        catalog: &Catalog,
    ) -> Result<Self, DataError> {
        let pinned = Index::read(index)?;
        let found = Index::of(&pinned.version, files, confirmed)?;
        if pinned != found {
            let digest = |index: &Index| sha256(index.to_text().as_bytes());
            return Err(DataError::Changed {
                pinned: digest(&pinned),
                found: digest(&found),
            });
        }
        let read = |(name, text): &(&str, &str)| SourceFile::read(name, text, &Whose::Dataset);
        let sources: Vec<SourceFile> = files.iter().map(read).collect::<Result<_, DataError>>()?;
        let mut together = BTreeMap::new();
        for source in &sources {
            source.check_products(catalog)?;
            together.extend(source.together(catalog)?);
        }
        Ok(Self {
            sources,
            together,
            confirmed: Comparisons::read(confirmed)?.current(catalog),
            version: DatasetVersion {
                name: "FerusCAD engineering supplement".into(),
                version: pinned.version,
                sha256: sha256(index.as_bytes()),
            },
        })
    }

    /// Its version, with the digest of its index, which holds those of all of its files
    pub fn version(&self) -> &DatasetVersion {
        &self.version
    }

    /// Whether somebody found a value of the catalog in the document that it comes from
    pub fn confirmed(&self, product: &Product, value: &Published) -> Confirmed {
        self.confirmed.of(&product.path, value)
    }

    /// Every document with its records
    pub fn sources(&self) -> &[SourceFile] {
        &self.sources
    }

    /// What all editions of the sheet say together about the bars of this record or of these `catalog_bars`. Nothing if
    /// only one edition was read
    pub fn together(&self, id: &str) -> Option<&Together> {
        self.together.get(id)
    }

    /// The editions of the sheet that give other averages for these `catalog_bars`, each with what it says about them
    pub(crate) fn other_averages<'a>(
        &self,
        file: &'a SourceFile,
        bars: &CatalogBars,
    ) -> Vec<(&'a Edition, &'a EditionBars)> {
        let Some(Together::OtherAverages { editions, .. }) = self.together(&bars.id) else {
            return Vec::new();
        };
        let about = About::CatalogBars(bars.id.clone());
        (file.editions.iter())
            .filter(|edition| editions.contains(&edition.id))
            .flat_map(|edition| edition.bars.iter().map(move |own| (edition, own)))
            .filter(|(_, own)| own.about == about)
            .collect()
    }

    /// The products of the catalog that something was read about
    pub fn products(&self) -> BTreeSet<&str> {
        let records = self.sources.iter().flat_map(|s| &s.records);
        let bars = self.sources.iter().flat_map(|s| &s.catalog_bars);
        records
            .filter_map(|r| match &r.tested {
                Tested::Catalog { product, .. } => Some(product.as_str()),
                Tested::Named { .. } | Tested::NotNamed(_) => None,
            })
            .chain(bars.flat_map(|b| &b.products).map(String::as_str))
            .collect()
    }
}
