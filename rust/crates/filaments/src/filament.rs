//! One chosen filament with everything that is known about it, for the reader and for the strength solver
//!
//! A [`Fact`] is a value with its source. Where the types of the solver can hold it, it carries a [`Measurement`] too.
//! Nothing is judged here: a measurement says what it is of and what its source leaves out, and the solver decides
//! whether that is enough

use std::fmt;

use feruscad_strength::{
    EditionsDiffer, Endured, Known, LineWay, Measurement, OldAndNew, PrintSettings,
    Product as Named, Profile, ProfileError, ProfileKind, Property, Pulled, Source,
    Specimen as Tried, Spread, Temperature, Treated, Values, Warning, Water, WhoseData,
};
use feruscad_units::{Length, Positive, Pressure};

use crate::catalog::{Catalog, Choice, DataError, DatasetVersion, NoProduct, Product};
use crate::confirmed::Confirmed;
use crate::contents::Contents;
use crate::digest::sha256;
use crate::published::{
    Condition, Direction, Kind, Process, Published, SourceType, Specimen, Unit,
};
use crate::state::{is_polyamide, of_words};
use crate::supplement::{
    About, CatalogBars, Color, Document, Edition, EditionBars, EditionResult, LargerSpread, Made,
    Measured, MeltIndex, Reading, Record, Settings, SourceFile, SourceKind, Supplement, Tested,
    Together, Whose, in_words,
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
    pub pulled: Pulled,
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
    /// Which edition of its sheet says it, where another one gives other averages for a product of the same name
    pub edition: Known<String>,
    /// Whether the number stands in its source
    pub confirmed: Confirmed,
    /// The numbers and the unit of the source
    pub printed: String,
    /// The `±` of another edition of the sheet for the same average, if it is larger. Then it is the one that counts
    pub larger: Option<LargerSpread>,
    /// The same as stresses, for every strength and stiffness, also where nothing else is known about the test
    pub stress: Option<Values<Pressure>>,
    /// Where it can be read
    pub source: Source,
    /// What a reader has to know before relying on it
    pub note: Known<String>,
    /// The same for the solver. Nothing if its types have no place for it, as for an elongation
    pub measurement: Option<Measurement>,
}

impl Fact {
    /// How the bars were pulled, in words
    pub fn direction(&self) -> &'static str {
        in_words(&self.pulled)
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
    /// The edition of the data sheet that belongs to the spool, if one was named
    pub edition: Known<String>,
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
        if let Known::Is(edition) = &self.edition {
            write!(f, ", spool of the data sheet {edition}")?;
        }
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
    /// Somebody named an edition of the data sheet, and there is none to choose
    #[error("{product} has no edition \"{asked}\" to choose. {}", choices(.there))]
    NoEdition {
        /// The path of the product
        product: String,
        /// What was named
        asked: String,
        /// The editions that give other averages than each other
        there: Vec<String>,
    },
    /// No file of the user has this product
    #[error("no file of the user has a measurement of {0}")]
    NotInFiles(String),
    /// The solver refuses it
    #[error("{0}")]
    Profile(#[from] ProfileError),
}

fn choices(editions: &[String]) -> String {
    match editions.is_empty() {
        true => "No edition of its sheet is known to give other averages".into(),
        false => format!("These give other averages: {}", editions.join(", ")),
    }
}

/// A filament that somebody chose, with everything that both datasets and the files of the user know about it
#[derive(Clone, Debug)]
pub struct Filament {
    selection: Selection,
    profile: Profile,
    contents: Contents,
    facts: Vec<Fact>,
}

impl Filament {
    /// The product of the catalog with exactly this id, and the variant if one is named
    ///
    /// Where [editions](Self::editions) of its sheet give other averages, no part holds by any of them
    pub fn choose(
        id: &str,
        variant: Option<&str>,
        files: &[UsersFile],
    ) -> Result<Self, FilamentError> {
        Self::chosen(id, variant, None, files)
    }

    /// The same, for a spool that belongs to this edition of the data sheet, by one of the names in
    /// [`editions`](Self::editions)
    ///
    /// Then no other edition says anything about it. That is the word of the user, who has the spool. Own bars can only
    /// carry a part of it if their file gives the same edition as its `revision`
    pub fn choose_edition(
        id: &str,
        variant: Option<&str>,
        edition: &str,
        files: &[UsersFile],
    ) -> Result<Self, FilamentError> {
        Self::chosen(id, variant, Some(edition), files)
    }

    fn chosen(
        id: &str,
        variant: Option<&str>,
        edition: Option<&str>,
        files: &[UsersFile],
    ) -> Result<Self, FilamentError> {
        let supplement = Supplement::bundled()?;
        let choice = Catalog::bundled()?.choose(id, variant)?;
        let product = choice.product();
        let mut facts = of_dataset(choice, supplement);
        let mut data = vec![Catalog::bundled()?.version(), supplement.version().clone()];
        let mut has_own = false;
        let there: Vec<String> = editions(&facts).into_iter().map(str::to_string).collect();
        for file in files {
            let tested = |r: &&Record| matches!(&r.tested, Tested::Catalog { product: p, .. } if *p == product.path);
            let own: Vec<&Record> = file.source.records.iter().filter(tested).collect();
            if !own.is_empty() {
                has_own = true;
                data.push(file.version.clone());
                // only the user knows of which edition these bars were
                let edition = (!there.is_empty())
                    .then(|| file.source.document.revision.said())
                    .flatten()
                    .map(|own| {
                        find_edition(&there, own)
                            .cloned()
                            .unwrap_or_else(|| own.trim().to_string())
                    });
                facts.extend(own.into_iter().map(|r| {
                    let mut fact = of_record(Some(choice), &file.source.document, r, None);
                    if let Some(edition) = &edition {
                        fact.edition = Known::Is(edition.clone());
                        if let Some(measurement) = &mut fact.measurement {
                            is_of_edition(measurement, edition);
                        }
                    }
                    fact
                }));
            }
        }
        let variant = match choice.variant() {
            Some(variant) => Known::Is(variant.id.clone()),
            None => Known::NotSaid,
        };
        let edition = match edition {
            Some(asked) => Known::Is(only_edition(&mut facts, product, there, asked)?),
            None => Known::NotSaid,
        };
        let named = Named {
            maker: product.maker.to_string(),
            line: product.line.clone(),
            grade: Known::NotSaid,
            variant: variant.clone(),
            sku: Known::NotSaid,
            revision: edition.clone(),
        };
        let kind = match has_own {
            true => ProfileKind::Users(named),
            false => ProfileKind::Published(named),
        };
        let selection = Selection {
            product: product.path.clone(),
            variant,
            edition: edition.clone(),
            data,
        };
        let warnings = warnings(product, &facts, supplement)?;
        let mut filament = Self::with(
            &profile_id(choice, &edition),
            selection,
            kind,
            choice.contents(),
            Some(&product.material),
            facts,
        )?;
        filament.profile = filament.profile.with_warnings(warnings);
        Ok(filament)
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
                facts.extend(own.map(|r| of_record(None, &file.source.document, r, None)));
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
            edition: Known::NotSaid,
            data,
        };
        // a digest of all three names, since a profile may have only small letters, digits and - in its id
        let names = format!("{maker}\n{line}\n{color:?}");
        let id = format!("own-{}", &sha256(names.as_bytes())[..16]);
        Self::with(&id, selection, kind, Contents::AsLine, None, facts)
    }

    fn with(
        id: &str,
        selection: Selection,
        kind: ProfileKind,
        contents: Contents,
        plastic: Option<&str>,
        facts: Vec<Fact>,
    ) -> Result<Self, FilamentError> {
        let measurements = facts.iter().filter_map(|f| f.measurement.clone()).collect();
        let mut profile = Profile::new(id, kind, measurements)?;
        // the solver looks at the name of the line, and the catalog knows the plastic too
        if let Some(name) = plastic.filter(|name| is_polyamide(name)) {
            profile = profile.that_takes_water(&format!("{name} is a polyamide or has one in it"));
        }
        Ok(Self {
            selection,
            profile,
            contents,
            facts,
        })
    }

    /// What was chosen, and from which data
    pub fn selection(&self) -> &Selection {
        &self.selection
    }

    /// What the strength solver takes
    pub fn profile(&self) -> &Profile {
        &self.profile
    }

    /// The editions of its data sheet that give other averages than each other, by their versions. A spool may be the
    /// plastic of any of them, and only who has it can tell. Empty for a product without such editions
    pub fn editions(&self) -> Vec<&str> {
        editions(&self.facts)
    }

    /// Whether the chosen variant is the same stuff as the line
    pub fn contents(&self) -> &Contents {
        &self.contents
    }

    /// Why a part of it has to count as damp, unless its user says that it stays dry. Without a reason nobody has
    /// tested it, which is no proof that water does it no harm
    pub fn takes_water(&self) -> Option<&str> {
        self.profile.takes_water()
    }

    /// Every value, also those that are evidence for nothing
    pub fn facts(&self) -> &[Fact] {
        &self.facts
    }
}

/// Everything that both datasets have about a choice
fn of_dataset(choice: Choice<'_>, supplement: &Supplement) -> Vec<Fact> {
    let product = choice.product();
    let mut facts: Vec<Fact> = (product.mechanical.iter().zip(1..))
        .map(|(value, number)| of_sheet(choice, value, number, supplement))
        .collect();
    let count = facts.len();
    for file in supplement.sources() {
        let rivals = Rivals::of(product, file, supplement);
        if let Some(rivals) = &rivals {
            let sheet = facts[..count].iter_mut().zip(&product.mechanical);
            for (fact, value) in sheet.filter(|(_, v)| v.source_url == file.document.address) {
                rivals.name(fact, Some(&EditionResult::of_value(value)));
            }
        }
        let own = file.records.iter().filter(|r| is_of(r, product));
        facts.extend(own.map(|r| {
            let together = supplement.together(&r.id);
            let mut fact = of_record(Some(choice), &file.document, r, together);
            // the other editions speak of the line, and not of one variant that the present one tells apart
            let is_of_line = matches!(
                &r.tested,
                Tested::Catalog {
                    color: Color::NotSaid,
                    ..
                }
            );
            if let (Some(rivals), true) = (&rivals, is_of_line) {
                rivals.name(&mut fact, EditionResult::of_record(r).as_ref());
            }
            fact
        }));
        if let Some(rivals) = rivals {
            facts.extend(rivals.facts(choice, &file.document));
        }
    }
    facts
}

/// The editions of a sheet that give other averages than each other for one product
struct Rivals<'a> {
    /// The version of the present one
    present: &'a str,
    /// What the catalog has from it
    results: Vec<EditionResult>,
    /// All others, never empty
    others: Vec<(&'a Edition, &'a EditionBars)>,
}

impl<'a> Rivals<'a> {
    /// Nothing where all editions that are known agree
    fn of(product: &Product, file: &'a SourceFile, supplement: &Supplement) -> Option<Self> {
        let mut bars = file.catalog_bars.iter();
        let bars = bars.find(|b| b.products.contains(&product.path))?;
        let others = supplement.other_averages(file, bars);
        let present = file.document.revision.said()?;
        (!others.is_empty()).then(|| Self {
            present,
            results: EditionResult::of_catalog(product, &file.document.address),
            others,
        })
    }

    /// Says of a fact of the present edition that it is of this one, with what the others give in its place where
    /// compared
    fn name(&self, fact: &mut Fact, own: Option<&EditionResult>) {
        fact.edition = Known::Is(self.present.into());
        let Some(measurement) = &mut fact.measurement else {
            return;
        };
        is_of_edition(measurement, self.present);
        let Some(own) = own else {
            return;
        };
        let others: Vec<String> = self
            .others
            .iter()
            .filter_map(|(edition, bars)| {
                if let Some(there) = bars.results.iter().find(|r| r.is_of_the_same(own)) {
                    Some(format!("its {} has {}", edition.name(), there.numbers()))
                } else if bars.lacks.contains(&(own.kind, own.direction)) {
                    Some(format!("its {} has no such value", edition.name()))
                } else {
                    None
                }
            })
            .collect();
        if !others.is_empty() {
            measurement.source.document +=
                &format!(" with {}, where {}", own.numbers(), others.join(" and "));
        }
    }

    /// What the other editions say
    fn facts(&self, choice: Choice<'_>, document: &Document) -> Vec<Fact> {
        let all = self.others.iter().flat_map(|(edition, bars)| {
            let results = bars.results.iter().zip(1..);
            results.map(move |(result, number)| (*edition, *bars, result, number))
        });
        all.map(|(edition, bars, result, number)| {
            let mut fact = of_edition(choice, document, edition, bars, result);
            fact.id = format!("{}#{number}", edition.id);
            let mut own = self.results.iter();
            let own = own.find(|r| r.is_of_the_same(result));
            let now = own.map_or("no such value".into(), EditionResult::numbers);
            if let Some(measurement) = &mut fact.measurement {
                measurement.source.document += &format!(
                    " with {}, where its present edition {} has {now}",
                    result.numbers(),
                    self.present
                );
                is_of_edition(measurement, &edition.revision);
            }
            fact
        })
        .collect()
    }
}

/// The solver has no edition of a sheet, and takes it for a revision of the plastic. That is what other averages may mean
fn is_of_edition(measurement: &mut Measurement, edition: &str) {
    match &mut measurement.of {
        WhoseData::TheLine { revision, .. } | WhoseData::ThisLine { revision, .. } => {
            *revision = Known::Is(edition.into());
        }
        WhoseData::Another(_) => {}
    }
}

/// One result of an edition that gives other averages than the present one. What it does not say about its bars is not
/// known, also where the present one says it
fn of_edition(
    choice: Choice<'_>,
    document: &Document,
    edition: &Edition,
    bars: &EditionBars,
    result: &EditionResult,
) -> Fact {
    let pulled = pulled(result.direction, Known::NotSaid);
    let of = of_line(choice);
    let what = what(result.kind);
    let stress = stress(result.unit, result.average, result.plus_minus);
    let confirmed = Confirmed::WordForWord(edition.read_on);
    let source = Source {
        document: format!("{}, {}, {}", document.by, document.title, edition.name()),
        place: format!("{}, {}", edition.address, bars.found),
        revision: Known::Is(edition.revision.clone()),
        read: confirmed.reading(),
    };
    let property = stress.clone().and_then(|v| property(what, &pulled, v));
    let measurement = property.map(|property| Measurement {
        property,
        source: source.clone(),
        of: whose(
            &of,
            &choice.product().to_string(),
            choice.variant().map(|v| v.id.as_str()),
        ),
        specimen: Known::Is(Tried::Printed(for_solver(&bars.settings))),
        method: edition.standards.of(result.kind).clone(),
        conditioning: bars.conditioning.clone(),
        treated: bars.treated.clone(),
        water: Known::NotSaid,
        temperature: Known::NotSaid,
        bars: Known::NotSaid,
    });
    Fact {
        id: edition.id.clone(),
        whose: Whose::Dataset,
        what,
        of,
        pulled,
        bars: Bars::Printed,
        settings: Known::Is(bars.settings.clone()),
        conditioning: bars.conditioning.clone(),
        treated: bars.treated.clone(),
        water: Known::NotSaid,
        edition: Known::Is(edition.revision.clone()),
        confirmed,
        printed: result.numbers(),
        larger: None,
        stress,
        source,
        note: bars.note.clone(),
        measurement,
    }
}

/// Every edition of the sheet that a fact of this filament names, each once
fn editions(facts: &[Fact]) -> Vec<&str> {
    let all = facts
        .iter()
        .filter(|f| f.whose == Whose::Dataset && !matches!(f.of, Of::WithoutThese(_)))
        .filter_map(|f| f.edition.said());
    let mut editions: Vec<&str> = Vec::new();
    for edition in all {
        if !editions.contains(&edition.as_str()) {
            editions.push(edition);
        }
    }
    editions
}

fn find_edition<'a>(there: &'a [String], asked: &str) -> Option<&'a String> {
    let mut there = there.iter();
    there.find(|edition| edition.eq_ignore_ascii_case(asked.trim()))
}

/// Leaves the word to one edition. What the others say stays in the report, and is evidence for nothing about this spool
fn only_edition(
    facts: &mut [Fact],
    product: &Product,
    there: Vec<String>,
    asked: &str,
) -> Result<String, FilamentError> {
    let Some(edition) = find_edition(&there, asked).cloned() else {
        return Err(FilamentError::NoEdition {
            product: product.path.clone(),
            asked: asked.into(),
            there,
        });
    };
    for fact in facts {
        if fact.edition.said().is_some_and(|own| *own != edition) {
            fact.measurement = None;
        }
    }
    Ok(edition)
}

fn pulled(direction: Direction, lines: Known<LineWay>) -> Pulled {
    match direction {
        Direction::Flat | Direction::OnEdge => Pulled::InLayers(lines),
        Direction::Upright => Pulled::AcrossLayers,
        Direction::NotSaid => Pulled::NotSaid,
    }
}

/// A sheet speaks of the line
fn of_line(choice: Choice<'_>) -> Of {
    match choice.contents() {
        Contents::AsLine => Of::TheLine,
        Contents::More(more) => Of::WithoutThese(more),
    }
}

fn what(kind: Kind) -> What {
    match kind {
        Kind::TensileStrength => What::Strength,
        Kind::TensileModulus => What::Stiffness,
        Kind::FlexuralStrength => What::BendingStrength,
        Kind::FlexuralModulus => What::BendingStiffness,
        other => What::Sheet(other),
    }
}

/// The name of a product as its spools have it, where some lines start with the name of their maker already
fn on_the_spool(product: &Product) -> String {
    let maker = product.maker.to_string();
    match product.line.starts_with(&maker) {
        true => product.line.clone(),
        false => format!("{maker} {}", product.line),
    }
}

/// What has to be known about a product of the catalog before somebody prints with it. The numbers are those of the facts,
/// so nobody writes them a second time
fn warnings(
    product: &Product,
    facts: &[Fact],
    supplement: &Supplement,
) -> Result<Vec<Warning>, FilamentError> {
    let mut all = Vec::new();
    let replaced = supplement.sources().iter().flat_map(|s| &s.replaces);
    for replaced in replaced.filter(|r| r.old == product.path) {
        let new = Catalog::bundled()?.choose(&replaced.new, None)?;
        let facts_of_new = of_dataset(new, supplement);
        let directions = [Pulled::InLayers(Known::NotSaid), Pulled::AcrossLayers];
        let strengths = directions.map(|pulled| OldAndNew {
            old: strengths(facts, &pulled),
            new: strengths(&facts_of_new, &pulled),
            pulled,
        });
        let strengths = strengths.into_iter();
        all.push(Warning::Replaced {
            name: on_the_spool(product),
            by: on_the_spool(new.product()),
            place: replaced.address.clone(),
            strengths: strengths
                .filter(|s| !s.old.is_empty() && !s.new.is_empty())
                .collect(),
        });
    }
    for file in supplement.sources() {
        let is_it = |bars: &CatalogBars| bars.products.contains(&product.path);
        let own: Vec<About> = (file.catalog_bars.iter())
            .filter(|bars| is_it(bars))
            .map(|bars| About::CatalogBars(bars.id.clone()))
            .collect();
        for edition in &file.editions {
            if let Some(MeltIndex { present, here }) = edition.melt_index
                && edition.bars.iter().any(|bars| own.contains(&bars.about))
            {
                all.push(Warning::OtherMeltIndex {
                    now: present,
                    other: here,
                    edition: format!("the {}", edition.name()),
                    place: edition.address.clone(),
                });
            }
        }
    }
    let differ = differ(product, supplement);
    if !differ.is_empty() {
        all.push(Warning::EditionsDiffer(differ));
    }
    Ok(all)
}

/// What editions of the sheets of a product contradict, each once
fn differ(product: &Product, supplement: &Supplement) -> Vec<EditionsDiffer> {
    let mut all: Vec<EditionsDiffer> = Vec::new();
    for file in supplement.sources() {
        let bars = file.catalog_bars.iter();
        let bars = bars.filter(|bars| bars.products.contains(&product.path));
        let records = file.records.iter();
        let records = records.filter(|r| is_of(r, product));
        let ids = bars.map(|b| &b.id).chain(records.map(|r| &r.id));
        let differ = ids
            .filter_map(|id| supplement.together(id))
            .flat_map(Together::differ);
        for one in differ {
            if !all.contains(one) {
                all.push(one.clone());
            }
        }
    }
    all
}

/// Whether a record is about a product of the catalog, in any color
fn is_of(record: &Record, product: &Product) -> bool {
    matches!(&record.tested, Tested::Catalog { product: p, .. } if *p == product.path)
}

/// The averages of the dataset for pulls in this direction, whatever is said about the ways of the lines
fn strengths(facts: &[Fact], pulled: &Pulled) -> Vec<Pressure> {
    let is_in_layers = |p: &Pulled| matches!(p, Pulled::InLayers(_));
    let is_one = |f: &&Fact| {
        f.what == What::Strength
            && f.whose == Whose::Dataset
            && f.confirmed.is_found()
            && f.measurement.is_some()
            && (f.pulled == *pulled || is_in_layers(&f.pulled) && is_in_layers(pulled))
    };
    let all = facts.iter().filter(is_one);
    all.filter_map(|f| f.stress.as_ref())
        .map(|values| Pressure::mpa(average(values)))
        .collect()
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

fn in_plain_letters(text: &str) -> String {
    let letter = |c: char| match c.is_ascii_alphanumeric() {
        true => c.to_ascii_lowercase(),
        false => '-',
    };
    text.chars().map(letter).collect()
}

/// An id in the letters that a profile may have. The start of the uuid keeps apart what only differs in other letters
fn profile_id(choice: Choice<'_>, edition: &Known<String>) -> String {
    let plain = in_plain_letters;
    let product = choice.product();
    let mut id = format!(
        "ofd-{}-{}",
        plain(&product.path),
        &plain(&product.uuid)[..8]
    );
    if let Some(variant) = choice.variant() {
        id += &format!("-{}-{}", plain(&variant.id), &plain(&variant.uuid)[..8]);
    }
    if let Known::Is(edition) = edition {
        id += &format!("-{}", plain(edition));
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
    let pulled = pulled(value.direction, lines);
    let bars = match (value.process(), told) {
        (Process::Moulded, _) => Bars::NotPrinted,
        (Process::Printed, _) | (Process::Unknown, Some(_)) => Bars::Printed,
        (Process::Unknown, None) => Bars::NotSaid,
    };
    let confirmed = supplement.confirmed(product, value);
    let together = told.and_then(|(_, bars)| supplement.together(&bars.id));
    let bars_told = told.map(|(_, bars)| Told::by_editions(bars, together));
    let bars_told = bars_told.as_ref();
    let larger = together.and_then(|t| t.larger(value.property, value.direction));
    let source = Source {
        document: match (told, value.source_type) {
            (Some((document, _)), _) => {
                format!("{}, {}{}", document.by, document.title, title(together))
            }
            (None, SourceType::Primary) => format!("data sheet of {product}"),
            (None, SourceType::Secondary) => format!("copy of a data sheet of {product}"),
        },
        place: value.source_url.clone(),
        revision: told.map_or(Known::NotSaid, |(document, _)| document.revision.clone()),
        read: confirmed.reading(),
    };
    let conditioning = conditioning(value, bars_told);
    let (treated, water) = state(value, bars_told);
    let standard = match (&value.standard, bars_told) {
        (Some(own), _) => Known::Is(own.clone()),
        (None, Some(told)) => told.bars.standards.of(value.property).clone(),
        (None, None) => Known::NotSaid,
    };
    let of = of_line(choice);
    let what = what(value.property);
    let property = values(value, larger).and_then(|v| property(what, &pulled, v));
    let settings = match bars_told {
        Some(told) => Known::Is(told.settings.clone()),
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
        conditioning: conditioning.clone(),
        treated: treated.clone(),
        water: water.clone(),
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
        edition: Known::NotSaid,
        confirmed,
        printed: value.as_printed(),
        larger: larger.cloned(),
        stress: values(value, larger),
        source,
        note: join(&[
            together.map(Together::as_note).as_ref(),
            told.and_then(|(_, bars)| bars.note.said()),
            told.and_then(|(document, _)| document.note.said()),
            value.notes.as_ref(),
        ]),
        measurement,
    }
}

/// What a sheet says about the bars behind values of the catalog, with what its other editions add
struct Told<'a> {
    bars: &'a CatalogBars,
    settings: Box<Settings>,
    conditioning: Known<String>,
    treated: Known<Treated>,
}

impl<'a> Told<'a> {
    fn by_editions(bars: &'a CatalogBars, together: Option<&Together>) -> Self {
        let (settings, conditioning, treated) = together.and_then(Together::merged).unwrap_or((
            &bars.settings,
            &bars.conditioning,
            &bars.treated,
        ));
        Self {
            bars,
            settings: Box::new(settings.clone()),
            conditioning: conditioning.clone(),
            treated: treated.clone(),
        }
    }
}

/// Names the other editions behind the name of a document, so that every answer shows all of them
fn title(together: Option<&Together>) -> String {
    together.map_or(String::new(), Together::as_title)
}

/// The values with the larger `±` of another edition, if there is one
fn with_larger(values: Values<Pressure>, larger: Option<&LargerSpread>) -> Values<Pressure> {
    match (values, larger.and_then(LargerSpread::stress)) {
        (
            Values::Average {
                of,
                spread: Known::Is(own),
                weakest,
            },
            Some(by),
        ) => Values::Average {
            of,
            spread: known(Spread::new(by, own.means().clone())),
            weakest,
        },
        (values, _) => values,
    }
}

fn known<T>(value: Option<T>) -> Known<T> {
    value.map_or(Known::NotSaid, Known::Is)
}

fn conditioning(value: &Published, bars: Option<&Told<'_>>) -> Known<String> {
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

/// What the bars of a value were like in the test. The words of our own reading of the sheet go first
fn state(value: &Published, bars: Option<&Told<'_>>) -> (Known<Treated>, Known<Water>) {
    let words = (value.specimen.as_ref()).and_then(|s| s.conditioning.as_deref());
    let (treated, water) = match (bars, words) {
        (Some(told), _) => (told.treated.clone(), told.bars.water.clone()),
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
fn values(value: &Published, larger: Option<&LargerSpread>) -> Option<Values<Pressure>> {
    let values = stress(value.unit, value.value, value.plus_minus)?;
    Some(with_larger(values, larger))
}

/// The same for a number of any sheet
fn stress(unit: Unit, average: f64, plus_minus: Option<f64>) -> Option<Values<Pressure>> {
    let of = Positive::new(unit.stress(average)?).ok()?;
    Some(match plus_minus {
        Some(spread) => Values::Average {
            of,
            spread: known(
                unit.stress(spread)
                    .and_then(|by| Spread::new(by, Known::NotSaid)),
            ),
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

/// How the solver reads whose the bars were. No source names a grade or a revision of a recipe. The revision of a sheet is
/// none, and stands with the source
fn whose(of: &Of, line: &str, variant: Option<&str>) -> WhoseData {
    let (grade, revision) = (Known::NotSaid, Known::NotSaid);
    let variant = match of {
        Of::TheLine => return WhoseData::TheLine { grade, revision },
        Of::ThisColor => known(variant.map(str::to_string)),
        Of::OtherColor(id) => Known::Is(id.clone()),
        // the words of a source for its color are no id, also if they look like one
        Of::SomeColor(_) => Known::NotSaid,
        Of::WithoutThese(more) => {
            return WhoseData::Another(format!("{line} without {}", more.join(", ")));
        }
    };
    WhoseData::ThisLine {
        variant,
        grade,
        revision,
    }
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
pub(crate) fn of_record(
    choice: Option<Choice<'_>>,
    document: &Document,
    record: &Record,
    together: Option<&Together>,
) -> Fact {
    let result = EditionResult::of_record(record);
    let larger = result.and_then(|r| together?.larger(r.kind, r.direction));
    let printed_in = match &record.made {
        Known::Is(Made::Printed(settings)) => Some(settings.as_ref()),
        _ => None,
    };
    // the same for a record as for the bars of the catalog
    let (settings, conditioning, treated) = match together.and_then(Together::merged) {
        Some((settings, conditioning, treated)) => (Some(settings), conditioning, treated),
        None => (printed_in, &record.conditioning, &record.treated),
    };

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
    let (what, property) = what_was_measured(record, larger);
    let bars = match &record.made {
        Known::Is(Made::Printed(_)) => Bars::Printed,
        Known::Is(Made::Molded | Made::Strand) => Bars::NotPrinted,
        Known::NotSaid => Bars::NotSaid,
    };
    let user = match &record.whose {
        Whose::Dataset => String::new(),
        Whose::User(file) => format!(", in the file {file} of the user"),
    };
    let confirmed = match record.reading {
        Reading::Printed => Confirmed::WordForWord(document.read_on),
        Reading::OffAGraph { .. } => Confirmed::ByEye(document.read_on),
    };
    let source = Source {
        document: format!(
            "{}, {}{}{user}",
            document.by,
            document.title,
            title(together)
        ),
        place: format!("{}, {}", document.address, record.found),
        revision: match (&document.revision, &document.published) {
            (Known::Is(revision), _) => Known::Is(revision.clone()),
            (Known::NotSaid, published) => published.clone(),
        },
        read: confirmed.reading(),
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
            Known::Is(Made::Printed(own)) => {
                Known::Is(Tried::Printed(for_solver(settings.unwrap_or(own))))
            }
            Known::Is(Made::Molded) => Known::Is(Tried::Molded),
            Known::Is(Made::Strand) => Known::Is(Tried::Bulk),
            Known::NotSaid => Known::NotSaid,
        },
        method: record.standard.clone(),
        conditioning: conditioning.clone(),
        treated: treated.clone(),
        water: record.water.clone(),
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
        settings: known(settings.cloned().map(Box::new)),
        conditioning: conditioning.clone(),
        treated: treated.clone(),
        water: record.water.clone(),
        edition: Known::NotSaid,
        confirmed,
        printed: record.measured.as_printed().into(),
        larger: larger.cloned(),
        stress: results.map(|r| with_larger(r.values.clone(), larger)),
        source,
        note: join(&[
            together.map(Together::as_note).as_ref(),
            reading.as_ref(),
            record.note.said(),
            document.note.said(),
        ]),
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
        (Color::NotSaid, SourceKind::DataSheet) => of_line(choice),
        (Color::NotSaid, _) => Of::SomeColor(Known::NotSaid),
    }
}

fn what_was_measured(record: &Record, larger: Option<&LargerSpread>) -> (What, Option<Property>) {
    let stress = |what: What, values: &Values<Pressure>| {
        let values = with_larger(values.clone(), larger);
        (what, property(what, &record.pulled, values))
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
            let pulled = record.pulled.clone();
            (What::Endured, Some(Property::Endured(pulled, test)))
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
