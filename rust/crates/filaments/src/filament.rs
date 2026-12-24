//! One chosen filament with everything that is known about it, for the reader and for the strength solver
//!
//! A [`Fact`] is a value with its source. Where the types of the solver can hold it, it carries a [`Measurement`] too.
//! Nothing is judged here: a measurement says what it is of and what its source leaves out, and the solver decides
//! whether that is enough

use std::fmt;

use bloodcad_strength::{
    Date, Endured, Known, Measurement, PrintSettings, Product as Named, Profile, ProfileError,
    ProfileKind, Property, Pulled, Source, Specimen as Tried, Temperature, Values, WhoseData,
};
use bloodcad_units::{Length, Positive, Pressure};

use crate::catalog::{Catalog, Choice, DataError, DatasetVersion, NoProduct};
use crate::confirmed::Confirmed;
use crate::contents::Contents;
use crate::digest::sha256;
use crate::outlook::fits_untreated;
use crate::published::{Condition, Direction, Kind, Process, Published, SourceType, Specimen};
use crate::state::{TakesWater, Treated, Water, is_polyamide, of_words};
use crate::supplement::{
    CatalogBars, Color, Document, Made, Meaning, Measured, Reading, Record, Settings, SourceFile,
    SourceKind, Supplement, Tested, Whose, date, in_words,
};

/// Which stuff a fact is of, seen from the chosen filament
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Of {
    /// The product line, in the words of its maker, who names no color
    TheLine,
    /// The chosen color or variant itself
    ThisColor,
    /// Another color of the line, by its id
    OtherColor(String),
    /// A color of the line that the source does not name, or not clearly enough
    SomeColor(Known<String>),
    /// The line, which does not have what the chosen variant has in it
    WithoutThese(Vec<String>),
}

impl fmt::Display for Of {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TheLine => f.write_str("measured on the line, not on one color"),
            Self::ThisColor => f.write_str("measured on this color"),
            Self::OtherColor(id) => write!(f, "measured on another color, {id}"),
            Self::SomeColor(Known::Is(words)) => {
                write!(f, "measured on a color that is only called \"{words}\"")
            }
            Self::SomeColor(Known::NotSaid) => {
                f.write_str("measured on one color, and the source does not say on which")
            }
            Self::WithoutThese(more) => write!(
                f,
                "measured on the line, which does not have what is in this variant: {}",
                more.join(", ")
            ),
        }
    }
}

/// What a fact is about
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum What {
    /// The largest stress in a pull
    Strength,
    /// The stiffness in a pull
    Stiffness,
    /// The largest stress in a bend
    BendingStrength,
    /// The stiffness in a bend
    BendingStiffness,
    /// The largest force on bars with hollows
    Load,
    /// A load that stayed until the end of the test or of the bar
    Endured,
    /// How far bars gave way under a load that stayed
    CreepStrain,
    /// Loads that came and went
    Fatigue,
    /// How far a printer misses a size
    Calibration,
    /// Something else from the catalog, which no limit is made of
    Sheet(Kind),
}

impl fmt::Display for What {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Strength => "strength in a pull",
            Self::Stiffness => "stiffness in a pull",
            Self::BendingStrength => "strength in a bend",
            Self::BendingStiffness => "stiffness in a bend",
            Self::Load => "load on bars with hollows",
            Self::Endured => "load that stays",
            Self::CreepStrain => "strain under a load that stays",
            Self::Fatigue => "loads that come and go",
            Self::Calibration => "size of prints",
            Self::Sheet(kind) => kind.name(),
        })
    }
}

/// How the bars came to be, as far as it is told
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Bars {
    /// Printed
    Printed,
    /// Molded, or the plastic as it comes
    NotPrinted,
    /// The source does not say
    NotSaid,
}

/// One value about the chosen filament, with its source
#[derive(Clone, Debug, PartialEq)]
pub struct Fact {
    /// Where it stands in the datasets, such as `polylite/PLA/pla_pro#3` or `petg-creep-2025/x-37`
    pub id: String,
    /// Who answers for it
    pub whose: Whose,
    /// What it is about
    pub what: What,
    /// Which stuff was tested
    pub of: Of,
    /// How the bars were pulled or bent
    pub pulled: Known<Pulled>,
    /// How they were made
    pub bars: Bars,
    /// How they were printed, with what the types of the solver have no place for
    pub settings: Known<Box<Settings>>,
    /// What was done to them before the test
    pub conditioning: Known<String>,
    /// Whether that was a treatment that changes the plastic, so that it tells nothing about a part without it
    pub treated: Known<Treated>,
    /// How much water they held
    pub water: Known<Water>,
    /// Whether the number stands in its source. One that nobody found there comes without a measurement
    pub confirmed: Confirmed,
    /// The numbers and the unit of the source
    pub printed: String,
    /// The same as stresses, for every strength and stiffness, also where nothing else is known about the test
    pub stress: Option<Values<Pressure>>,
    /// The number behind `±` as a stress, and what the source means by it
    pub spread: Option<(Pressure, Known<Meaning>)>,
    /// Where it can be read
    pub source: Source,
    /// What a reader has to know before relying on it
    pub note: Known<String>,
    /// The same for the solver. Nothing if its types have no place for it, as for a value without a direction
    pub measurement: Option<Measurement>,
}

impl Fact {
    /// How the bars were pulled, in words
    pub fn direction(&self) -> &'static str {
        match &self.pulled {
            Known::Is(pulled) => in_words(pulled),
            Known::NotSaid => "direction not said",
        }
    }
}

/// What was chosen, and from which data. Whoever answers a question puts this into the answer and into the digest of
/// what was asked, so that an answer gets stale when the data change
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Selection {
    /// The path of the product, or the maker and the line of one that is only in files of the user
    pub product: String,
    /// The color or variant, if one was chosen
    pub variant: Known<String>,
    /// The two datasets, and then each file of the user that was used
    pub data: Vec<DatasetVersion>,
}

impl Selection {
    /// The digest of all of it
    pub fn sha256(&self) -> String {
        sha256(self.to_string().as_bytes())
    }
}

impl fmt::Display for Selection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}, variant {}", self.product, self.variant)?;
        for data in &self.data {
            write!(f, "\n{data}")?;
        }
        Ok(())
    }
}

/// A file of measurements that a user keeps. It has the form of a source of the supplement
#[derive(Clone, Debug)]
pub struct UsersFile {
    source: SourceFile,
    version: DatasetVersion,
}

impl UsersFile {
    /// Reads it. Everything in it is marked as of the user, and products of the catalog in it have to exist
    pub fn read(name: &str, text: &str) -> Result<Self, DataError> {
        let source = SourceFile::read(name, text, &Whose::User(name.into()))?;
        source.check_products(Catalog::bundled()?)?;
        Ok(Self {
            source,
            version: DatasetVersion {
                name: format!("file of the user {name}"),
                version: "own".into(),
                sha256: sha256(text.as_bytes()),
            },
        })
    }

    /// The document and its records
    pub fn source(&self) -> &SourceFile {
        &self.source
    }
}

/// Why no filament came of a choice
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum FilamentError {
    /// The datasets cannot be read
    #[error(transparent)]
    Data(#[from] DataError),
    /// It is no exact id
    #[error(transparent)]
    Choice(#[from] NoProduct),
    /// No file of the user has this product
    #[error("no file of the user has a measurement of {0}")]
    NotInFiles(String),
    /// The solver refuses it
    #[error("{0}")]
    Profile(#[from] ProfileError),
}

/// A filament that somebody chose, with everything that both datasets and the files of the user know about it
#[derive(Clone, Debug)]
pub struct Filament {
    selection: Selection,
    profile: Profile,
    for_untreated: Profile,
    contents: Contents,
    takes_water: Option<TakesWater>,
    facts: Vec<Fact>,
}

impl Filament {
    /// The product of the catalog with exactly this id, and the variant if one is named
    pub fn choose(
        id: &str,
        variant: Option<&str>,
        files: &[UsersFile],
    ) -> Result<Self, FilamentError> {
        let choice = Catalog::bundled()?.choose(id, variant)?;
        let supplement = Supplement::bundled()?;
        let product = choice.product();
        let mut facts: Vec<Fact> = (product.mechanical.iter().zip(1..))
            .map(|(value, number)| of_sheet(choice, value, number, supplement))
            .collect();
        for file in supplement.sources() {
            let tested = |r: &&Record| matches!(&r.tested, Tested::Catalog { product: p, .. } if *p == product.path);
            let own = file.records.iter().filter(tested);
            facts.extend(own.map(|r| of_record(Some(choice), &file.document, r)));
        }
        let mut data = vec![Catalog::bundled()?.version(), supplement.version().clone()];
        let mut has_own = false;
        for file in files {
            let tested = |r: &&Record| matches!(&r.tested, Tested::Catalog { product: p, .. } if *p == product.path);
            let own: Vec<&Record> = file.source.records.iter().filter(tested).collect();
            if !own.is_empty() {
                has_own = true;
                data.push(file.version.clone());
                let own = own.into_iter();
                facts.extend(own.map(|r| of_record(Some(choice), &file.source.document, r)));
            }
        }
        let variant = match choice.variant() {
            Some(variant) => Known::Is(variant.id.clone()),
            None => Known::NotSaid,
        };
        let named = Named {
            maker: product.maker.to_string(),
            line: product.line.clone(),
            grade: Known::NotSaid,
            variant: variant.clone(),
            sku: Known::NotSaid,
            revision: Known::NotSaid,
        };
        let kind = match has_own {
            true => ProfileKind::Users(named),
            false => ProfileKind::Published(named),
        };
        let selection = Selection {
            product: product.path.clone(),
            variant,
            data,
        };
        Self::with(
            &profile_id(choice),
            selection,
            kind,
            choice.contents(),
            [&product.material, &product.line],
            facts,
        )
    }

    /// A product that is not in the catalog, from the files of the user, by exactly the maker, line and color of those
    pub fn from_files(
        maker: &str,
        line: &str,
        color: Option<&str>,
        files: &[UsersFile],
    ) -> Result<Self, FilamentError> {
        let is_it = |r: &&Record| match &r.tested {
            Tested::Named {
                maker: m,
                line: Known::Is(l),
                color: c,
            } => m == maker && l == line && c.said().map(String::as_str) == color,
            _ => false,
        };
        let mut facts = Vec::new();
        let mut data = vec![
            Catalog::bundled()?.version(),
            Supplement::bundled()?.version().clone(),
        ];
        for file in files {
            let own: Vec<&Record> = file.source.records.iter().filter(is_it).collect();
            if !own.is_empty() {
                data.push(file.version.clone());
                let own = own.into_iter();
                facts.extend(own.map(|r| of_record(None, &file.source.document, r)));
            }
        }
        let product = format!("{maker} {line}");
        if facts.is_empty() {
            return Err(FilamentError::NotInFiles(product));
        }
        let variant = match color {
            Some(color) => Known::Is(color.to_string()),
            None => Known::NotSaid,
        };
        let kind = ProfileKind::Users(Named {
            maker: maker.into(),
            line: line.into(),
            grade: Known::NotSaid,
            variant: variant.clone(),
            sku: Known::NotSaid,
            revision: Known::NotSaid,
        });
        let selection = Selection {
            product,
            variant,
            data,
        };
        // a digest of all three names, since a profile may have only small letters, digits and - in its id
        let names = format!("{maker}\n{line}\n{color:?}");
        let id = format!("own-{}", &sha256(names.as_bytes())[..16]);
        Self::with(
            &id,
            selection,
            kind,
            Contents::AsLine,
            [&line.into()],
            facts,
        )
    }

    fn with<const N: usize>(
        id: &str,
        selection: Selection,
        kind: ProfileKind,
        contents: Contents,
        names: [&String; N],
        facts: Vec<Fact>,
    ) -> Result<Self, FilamentError> {
        let measurements = facts.iter().filter_map(|f| f.measurement.clone()).collect();
        let polyamide = names.into_iter().find(|name| is_polyamide(name));
        let takes_water = match polyamide {
            Some(name) => Some(TakesWater::Polyamide(name.clone())),
            None => weaker_when_damp(&facts),
        };
        let fits = |f: &&Fact| fits_untreated(f, takes_water.is_some());
        let fitting = facts.iter().filter(fits);
        let fitting = fitting.filter_map(|f| f.measurement.clone()).collect();
        Ok(Self {
            selection,
            for_untreated: Profile::new(id, kind.clone(), fitting)?,
            profile: Profile::new(id, kind, measurements)?,
            contents,
            takes_water,
            facts,
        })
    }

    /// Only the measurements that may carry an answer for a part that was not treated. The types of the solver do not
    /// tell them apart from the others
    pub(crate) fn for_untreated(&self) -> &Profile {
        &self.for_untreated
    }

    /// What was chosen, and from which data
    pub fn selection(&self) -> &Selection {
        &self.selection
    }

    /// What the strength solver takes
    pub fn profile(&self) -> &Profile {
        &self.profile
    }

    /// Whether the chosen variant is the same stuff as the line
    pub fn contents(&self) -> &Contents {
        &self.contents
    }

    /// Why a part of it has to count as damp, unless its user says that it stays dry. Without a reason nobody has
    /// tested it, which is no proof that water does it no harm
    pub fn takes_water(&self) -> Option<&TakesWater> {
        self.takes_water.as_ref()
    }

    /// Every value, also those that are evidence for nothing
    pub fn facts(&self) -> &[Fact] {
        &self.facts
    }
}

/// A pair of tests in the same direction, of which the damp one was the weaker
fn weaker_when_damp(facts: &[Fact]) -> Option<TakesWater> {
    let of = |water: Water| {
        let own = facts.iter().filter(move |f| f.water == Known::Is(water));
        own.filter_map(|f| Some((f, average(f.stress.as_ref()?))))
    };
    // otherwise something else than water may have made the difference
    let is_pair = |a: &Fact, b: &Fact| {
        a.what == b.what
            && a.pulled == b.pulled
            && a.of == b.of
            && a.bars == b.bars
            && a.treated == b.treated
            && a.confirmed.is_found()
            && b.confirmed.is_found()
    };
    of(Water::Dry).find_map(|(dry, strong)| {
        let mut weaker =
            of(Water::Damp).filter(|(damp, weak)| is_pair(dry, damp) && *weak < strong);
        weaker.next().map(|(damp, _)| TakesWater::Tested {
            dry: dry.id.clone(),
            damp: damp.id.clone(),
        })
    })
}

/// The average in MPa, or the one number that there is
pub(crate) fn average(values: &Values<Pressure>) -> f64 {
    match values {
        Values::Average { of, .. } | Values::Unnamed(of) => of.get().in_mpa(),
        Values::Each(bars) => {
            bars.iter().map(|b| b.get().in_mpa()).sum::<f64>() / bars.len() as f64
        }
    }
}

/// An id in the letters that a profile may have. The start of the uuid keeps apart what only differs in other letters
fn profile_id(choice: Choice<'_>) -> String {
    let plain = |text: &str| {
        let letter = |c: char| match c.is_ascii_alphanumeric() {
            true => c.to_ascii_lowercase(),
            false => '-',
        };
        text.chars().map(letter).collect::<String>()
    };
    let product = choice.product();
    let mut id = format!(
        "ofd-{}-{}",
        plain(&product.path),
        &plain(&product.uuid)[..8]
    );
    if let Some(variant) = choice.variant() {
        id += &format!("-{}-{}", plain(&variant.id), &plain(&variant.uuid)[..8]);
    }
    id
}

/// A value of the catalog, which is always one of the line
fn of_sheet(choice: Choice<'_>, value: &Published, number: usize, supplement: &Supplement) -> Fact {
    let product = choice.product();
    let about = |document: &&SourceFile| document.document.address == value.source_url;
    let told = supplement.sources().iter().filter(about).find_map(|file| {
        let mut bars = file.catalog_bars.iter();
        let bars = bars.find(|b| b.products.contains(&product.path))?;
        Some((&file.document, bars))
    });
    let lines = told.map_or(Known::NotSaid, |(_, bars)| bars.lines.clone());
    let pulled = match value.direction {
        Direction::Flat | Direction::OnEdge => Known::Is(Pulled::InLayers(lines)),
        Direction::Upright => Known::Is(Pulled::AcrossLayers),
        Direction::NotSaid => Known::NotSaid,
    };
    let bars = match (value.process(), told) {
        (Process::Moulded, _) => Bars::NotPrinted,
        (Process::Printed, _) | (Process::Unknown, Some(_)) => Bars::Printed,
        (Process::Unknown, None) => Bars::NotSaid,
    };
    let source = Source {
        document: match (told, value.source_type) {
            (Some((document, _)), _) => format!("{}, {}", document.by, document.title),
            (None, SourceType::Primary) => format!("data sheet of {product}"),
            (None, SourceType::Secondary) => format!("copy of a data sheet of {product}"),
        },
        place: value.source_url.clone(),
        revision: told.map_or(Known::NotSaid, |(document, _)| document.revision.clone()),
        read_on: read_on(value),
    };
    let bars_told = told.map(|(_, bars)| bars);
    let conditioning = conditioning(value, bars_told);
    let (treated, water) = state(value, bars_told);
    let confirmed = supplement.confirmed(product, value);
    let standard = match (&value.standard, bars_told) {
        (Some(own), _) => Known::Is(own.clone()),
        (None, Some(bars)) => bars.standards.of(value.property).clone(),
        (None, None) => Known::NotSaid,
    };
    let of = match choice.contents() {
        Contents::AsLine => Of::TheLine,
        Contents::More(more) => Of::WithoutThese(more),
    };
    let what = match value.property {
        Kind::TensileStrength => What::Strength,
        Kind::TensileModulus => What::Stiffness,
        Kind::FlexuralStrength => What::BendingStrength,
        Kind::FlexuralModulus => What::BendingStiffness,
        other => What::Sheet(other),
    };
    let property = match (&pulled, &confirmed) {
        (Known::Is(pulled), Confirmed::WordForWord(_) | Confirmed::ByEye(_)) => {
            values(value).and_then(|v| property(what, pulled, v))
        }
        _ => None,
    };
    let settings = match told {
        Some((_, bars)) => Known::Is(bars.settings.clone()),
        None => known(value.specimen.as_ref().map(|s| Box::new(of_specimen(s)))),
    };
    let measurement = property.map(|property| Measurement {
        property,
        source: source.clone(),
        of: whose(
            &of,
            &product.to_string(),
            choice.variant().map(|v| v.id.as_str()),
        ),
        specimen: match bars {
            Bars::Printed => Known::Is(Tried::Printed(
                settings
                    .said()
                    .map_or(PrintSettings::NOT_SAID, |s| for_solver(s)),
            )),
            Bars::NotPrinted => Known::Is(Tried::Molded),
            Bars::NotSaid => Known::NotSaid,
        },
        method: standard,
        conditioning: state_in_words(&conditioning, &treated, &water),
        temperature: told.map_or(Known::NotSaid, |(_, bars)| bars.temperature.clone()),
        bars: Known::NotSaid,
    });
    Fact {
        id: format!("{}#{number}", product.path),
        whose: Whose::Dataset,
        what,
        of,
        pulled,
        bars,
        settings,
        conditioning,
        treated,
        water,
        confirmed,
        printed: value.as_printed(),
        stress: values(value),
        spread: (value.plus_minus)
            .and_then(|spread| Some((value.unit.stress(spread)?, Known::NotSaid))),
        source,
        note: join(&[
            told.and_then(|(_, bars)| bars.note.said()),
            told.and_then(|(document, _)| document.note.said()),
            value.notes.as_ref(),
        ]),
        measurement,
    }
}

/// The day of a value. The catalog was read with a check of it
fn read_on(value: &Published) -> Date {
    #[expect(
        clippy::expect_used,
        reason = "the reader of the catalog refuses other texts"
    )]
    date(&value.retrieved).expect("the catalog has only days")
}

fn known<T>(value: Option<T>) -> Known<T> {
    value.map_or(Known::NotSaid, Known::Is)
}

fn conditioning(value: &Published, bars: Option<&CatalogBars>) -> Known<String> {
    let state = value.condition.map(|c| match c {
        Condition::Dry => "dry",
        Condition::Conditioned => "conditioned",
    });
    let specimen = value.specimen.as_ref();
    let words = bars
        .and_then(|b| b.conditioning.said())
        .or_else(|| specimen.and_then(|s| s.conditioning.as_ref()));
    match (state, words) {
        (Some(state), Some(words)) => Known::Is(format!("{state}: {words}")),
        (Some(state), None) => Known::Is(state.into()),
        (None, Some(words)) => Known::Is(words.clone()),
        (None, None) => Known::NotSaid,
    }
}

/// All that is known about the state of the bars, for the solver, whose types have one text for it
fn state_in_words(
    conditioning: &Known<String>,
    treated: &Known<Treated>,
    water: &Known<Water>,
) -> Known<String> {
    let mut words: Vec<String> = conditioning.said().cloned().into_iter().collect();
    if let Known::Is(Treated::Was(how)) = treated
        && !words.contains(how)
    {
        words.push(how.clone());
    }
    if let Known::Is(water) = water {
        words.push(format!("{water} in the test"));
    }
    match words.is_empty() {
        true => Known::NotSaid,
        false => Known::Is(words.join(". ")),
    }
}

/// What the bars of a value were like in the test. The words of our own reading of the sheet go first
fn state(value: &Published, bars: Option<&CatalogBars>) -> (Known<Treated>, Known<Water>) {
    let words = (value.specimen.as_ref()).and_then(|s| s.conditioning.as_deref());
    let (treated, water) = match (bars, words) {
        (Some(bars), _) => (bars.treated.clone(), bars.water.clone()),
        (None, Some(words)) => of_words(words),
        (None, None) => (Known::NotSaid, Known::NotSaid),
    };
    let water = match value.condition {
        Some(Condition::Dry) => Known::Is(Water::Dry),
        Some(Condition::Conditioned) => Known::Is(Water::Damp),
        None => water,
    };
    (treated, water)
}

/// The value as a stress. A number without `±` may be an average, the best bar or a promise, so it is one that
/// nobody has named
fn values(value: &Published) -> Option<Values<Pressure>> {
    let of = Positive::new(value.unit.stress(value.value)?).ok()?;
    Some(match value.plus_minus {
        Some(spread) => Values::Average {
            of,
            deviation: known(value.unit.stress(spread)),
            weakest: Known::NotSaid,
        },
        None => Values::Unnamed(of),
    })
}

fn property(what: What, pulled: &Pulled, values: Values<Pressure>) -> Option<Property> {
    let pulled = pulled.clone();
    Some(match what {
        What::Strength => Property::Strength(pulled, values),
        What::Stiffness => Property::Stiffness(pulled, values),
        What::BendingStrength => Property::BendingStrength(pulled, values),
        What::BendingStiffness => Property::BendingStiffness(pulled, values),
        _ => return None,
    })
}

/// How the solver reads whose the bars were. Only the words of a maker about a line leave the variant open
fn whose(of: &Of, line: &str, variant: Option<&str>) -> WhoseData {
    let variant = match of {
        Of::TheLine => Known::NotSaid,
        Of::ThisColor => known(variant.map(str::to_string)),
        Of::OtherColor(id) => Known::Is(id.clone()),
        Of::SomeColor(_) => Known::Is("one that the source does not say".into()),
        Of::WithoutThese(more) => {
            return WhoseData::Another(format!("{line} without {}", more.join(", ")));
        }
    };
    WhoseData::ThisLine { variant }
}

/// What the catalog says about how bars were printed. The reader of the catalog refused numbers that cannot be
fn of_specimen(s: &Specimen) -> Settings {
    let mm = |number: Option<f64>| known(number.and_then(|n| Positive::new(Length::mm(n)).ok()));
    let heat = |number: Option<f64>| known(number.and_then(Temperature::celsius));
    Settings {
        printer: known(s.printer.clone()),
        nozzle: mm(s.nozzle_diameter),
        layer: mm(s.layer_height),
        walls: known(s.perimeters.map(u64::from)),
        infill_percent: known(s.infill_percent),
        pattern: Known::NotSaid,
        raster: known(s.raster_angle.clone()),
        nozzle_heat: heat(s.print_temperature),
        bed_heat: heat(s.bed_temperature),
        speed: known(s.print_speed),
    }
}

fn for_solver(s: &Settings) -> PrintSettings {
    fn text<T>(known: &Known<T>, write: impl Fn(&T) -> String) -> Known<String> {
        match known {
            Known::Is(value) => Known::Is(write(value)),
            Known::NotSaid => Known::NotSaid,
        }
    }
    PrintSettings {
        filled_percent: known(s.infill_percent.said().map(|p| filled(*p))),
        nozzle: text(&s.nozzle_heat, Temperature::to_string),
        bed: text(&s.bed_heat, Temperature::to_string),
        speed: text(&s.speed, |speed| format!("{speed} mm/s")),
        layer: text(&s.layer, |layer| format!("{} mm", layer.get().in_mm())),
        fan: Known::NotSaid,
        walls: text(&s.walls, u64::to_string),
    }
}

/// Whole percent, rounded down, so that nearly full never becomes full
fn filled(percent: f64) -> u8 {
    percent.clamp(0.0, 100.0).floor() as u8
}

/// A record of the supplement or of a user. Without a choice the product is only in the files of the user, which were
/// searched by its full name already
pub(crate) fn of_record(choice: Option<Choice<'_>>, document: &Document, record: &Record) -> Fact {
    let of = match (&record.tested, choice) {
        (Tested::Catalog { color, .. }, Some(choice)) => of_color(color, document.kind, choice),
        (Tested::Named { color, .. }, _) => match (color, document.kind) {
            (Known::Is(_), _) => Of::ThisColor,
            (Known::NotSaid, SourceKind::DataSheet) => Of::TheLine,
            (Known::NotSaid, _) => Of::SomeColor(Known::NotSaid),
        },
        // the callers look for the product first, so nothing else comes here
        (other, _) => Of::SomeColor(Known::Is(other.to_string())),
    };
    let (what, property) = what_was_measured(record);
    let bars = match &record.made {
        Known::Is(Made::Printed(_)) => Bars::Printed,
        Known::Is(Made::Molded | Made::Strand) => Bars::NotPrinted,
        Known::NotSaid => Bars::NotSaid,
    };
    let user = match &record.whose {
        Whose::Dataset => String::new(),
        Whose::User(file) => format!(", in the file {file} of the user"),
    };
    let source = Source {
        document: format!("{}, {}{user}", document.by, document.title),
        place: format!("{}, {}", document.address, record.found),
        revision: match (&document.revision, &document.published) {
            (Known::Is(revision), _) => Known::Is(revision.clone()),
            (Known::NotSaid, published) => published.clone(),
        },
        read_on: document.read_on,
    };
    // the note goes under the source in a report, so it names its record
    let reading = match record.reading {
        Reading::Printed => None,
        Reading::OffAGraph { .. } => Some(format!("{}: {}", record.id, record.reading)),
    };
    let measurement = property.map(|property| Measurement {
        property,
        source: source.clone(),
        of: match (choice, &record.tested) {
            (Some(choice), _) => {
                let variant = choice.variant().map(|v| v.id.as_str());
                whose(&of, &choice.product().to_string(), variant)
            }
            (None, Tested::Named { line, color, .. }) => {
                whose(&of, &line.to_string(), color.said().map(String::as_str))
            }
            (None, other) => WhoseData::Another(other.to_string()),
        },
        specimen: match &record.made {
            Known::Is(Made::Printed(s)) => Known::Is(Tried::Printed(for_solver(s))),
            Known::Is(Made::Molded) => Known::Is(Tried::Molded),
            Known::Is(Made::Strand) => Known::Is(Tried::Bulk),
            Known::NotSaid => Known::NotSaid,
        },
        method: record.standard.clone(),
        conditioning: state_in_words(&record.conditioning, &record.treated, &record.water),
        temperature: record.temperature.clone(),
        bars: known(record.bars.said().and_then(|b| u32::try_from(*b).ok())),
    });
    let results = match &record.measured {
        Measured::Strength(r)
        | Measured::Stiffness(r)
        | Measured::BendingStrength(r)
        | Measured::BendingStiffness(r) => Some(r),
        _ => None,
    };
    Fact {
        id: record.id.clone(),
        whose: record.whose.clone(),
        what,
        of,
        pulled: record.pulled.clone(),
        bars,
        settings: match &record.made {
            Known::Is(Made::Printed(s)) => Known::Is(s.clone()),
            Known::Is(Made::Molded | Made::Strand) | Known::NotSaid => Known::NotSaid,
        },
        conditioning: record.conditioning.clone(),
        treated: record.treated.clone(),
        water: record.water.clone(),
        confirmed: match record.reading {
            Reading::Printed => Confirmed::WordForWord(document.read_on),
            Reading::OffAGraph { .. } => Confirmed::ByEye(document.read_on),
        },
        printed: record.measured.as_printed().into(),
        stress: results.map(|r| r.values.clone()),
        spread: results.and_then(|r| r.spread.clone()),
        source,
        note: join(&[reading.as_ref(), record.note.said(), document.note.said()]),
        measurement,
    }
}

/// A sheet that names no color speaks of the line. Whoever tested a spool had one color, named or not
fn of_color(color: &Color, kind: SourceKind, choice: Choice<'_>) -> Of {
    match (color, kind) {
        (Color::Is(id), _) => match choice.variant() {
            Some(variant) if variant.id == *id => Of::ThisColor,
            _ => Of::OtherColor(id.clone()),
        },
        (Color::Unclear(words), _) => Of::SomeColor(Known::Is(words.clone())),
        (Color::NotSaid, SourceKind::DataSheet) => match choice.contents() {
            Contents::AsLine => Of::TheLine,
            Contents::More(more) => Of::WithoutThese(more),
        },
        (Color::NotSaid, _) => Of::SomeColor(Known::NotSaid),
    }
}

fn what_was_measured(record: &Record) -> (What, Option<Property>) {
    let stress = |what: What, values: &Values<Pressure>| {
        let pulled = record.pulled.said();
        (what, pulled.and_then(|p| property(what, p, values.clone())))
    };
    match &record.measured {
        Measured::Strength(r) => stress(What::Strength, &r.values),
        Measured::Stiffness(r) => stress(What::Stiffness, &r.values),
        Measured::BendingStrength(r) => stress(What::BendingStrength, &r.values),
        Measured::BendingStiffness(r) => stress(What::BendingStiffness, &r.values),
        Measured::Load(_) => (What::Load, None),
        Measured::Endured {
            stress,
            time,
            outcome,
            ..
        } => {
            let test = Endured {
                stress: *stress,
                time: *time,
                outcome: *outcome,
            };
            let pulled = record.pulled.said();
            let property = pulled.map(|p| Property::Endured(p.clone(), test));
            (What::Endured, property)
        }
        Measured::CreepStrain { .. } => (What::CreepStrain, None),
        Measured::Fatigue { .. } => (What::Fatigue, None),
        Measured::Calibration { .. } => (What::Calibration, None),
    }
}

fn join(notes: &[Option<&String>]) -> Known<String> {
    let notes: Vec<&str> = notes.iter().flatten().map(|note| note.as_str()).collect();
    match notes.is_empty() {
        true => Known::NotSaid,
        false => Known::Is(notes.join(". ")),
    }
}
