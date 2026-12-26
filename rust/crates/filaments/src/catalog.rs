//! The snapshot of the Open Filament Database: which products there are, and what their sheets say
//!
//! One line of JSON per product, in the order of their paths, behind a first line that says from which archive it was
//! made. Fields that the database leaves out are left out here too

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::contents::{Contents, beside};
use crate::digest::sha256;
use crate::published::Published;

/// The form of the snapshot. Another form gets another number
pub const FORMAT: u32 = 1;

const SNAPSHOT: &str = include_str!("../data/ofd/catalog.ndjson");
const PIN: &str = include_str!("../data/ofd/pin.json");

/// The licence of the Open Filament Database, which has to go along with every copy of the data
pub const LICENCE: &str = include_str!("../data/ofd/LICENSE");

/// What the program ships that others wrote, with their licences. A program that somebody passes on alone has to be able
/// to show it
pub const NOTICES: &str = include_str!("../../../NOTICES.md");

/// How the Open Filament Database asks to be named
pub const ATTRIBUTION: &str =
    "Filament data from Open Filament Database (https://openfilamentdatabase.org)";

/// What the snapshot was made from, and what it has to be
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pin {
    /// Where the archive is
    pub archive: String,
    /// Its digest
    pub archive_sha256: String,
    /// The commit of the database
    pub commit: String,
    /// The digest of the snapshot
    pub snapshot_sha256: String,
}

impl Pin {
    /// The pin of the snapshot in this program
    pub fn bundled() -> Result<Self, DataError> {
        serde_json::from_str(PIN).map_err(|e| DataError::at("pin.json", &e))
    }
}

/// The first line of the snapshot
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Header {
    /// [`FORMAT`]
    pub format: u32,
    /// The commit of the database
    pub commit: String,
    /// The digest of the archive
    pub archive_sha256: String,
    /// Copyright and licence
    pub licence: String,
    /// How many products follow
    pub products: usize,
    /// How many variants they have
    pub variants: usize,
    /// How many values they have
    pub values: usize,
}

impl Header {
    /// The line for these products
    pub fn of(commit: &str, archive_sha256: &str, products: &[Product]) -> Self {
        Self {
            format: FORMAT,
            commit: commit.into(),
            archive_sha256: archive_sha256.into(),
            licence:
                "MIT, Copyright 2025 SimplyPrint ApS and the Open Filament Database contributors"
                    .into(),
            products: products.len(),
            variants: products.iter().map(|p| p.variants.len()).sum(),
            values: products.iter().map(|p| p.mechanical.len()).sum(),
        }
    }
}

/// Who sells it
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Maker {
    /// In the database, such as `polylite`
    pub id: String,
    /// As it is written, such as `PolyLite`
    pub name: String,
    /// The company behind the name, such as `Polymaker`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
}

impl fmt::Display for Maker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.parent {
            Some(parent) => write!(f, "{parent} {}", self.name),
            None => f.write_str(&self.name),
        }
    }
}

/// Numbers that one spool size is ordered by
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sku {
    /// Plastic on the spool
    pub grams: f64,
    /// Of the filament, in mm
    pub diameter: f64,
    /// The number of the maker
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub article: Option<String>,
    /// The number under the bars
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gtin: Option<String>,
    /// The European number under the bars, where the database has it apart
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ean: Option<String>,
}

/// A color or another variant of a product
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Variant {
    /// Within the product, such as `army_beige`
    pub id: String,
    /// In the whole database
    pub uuid: String,
    /// Ids that it had before
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub moved_from: Vec<String>,
    /// As it is written
    pub name: String,
    /// What the database says about it, such as `glow`
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub traits: Vec<String>,
    /// Whether it is no longer made, where that is told
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discontinued: Option<bool>,
    /// Spool sizes that have a number
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skus: Vec<Sku>,
}

/// A range of temperatures in °C, each end only where it is told
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Temperatures {
    /// The lower end
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<i32>,
    /// The upper end
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<i32>,
}

impl Temperatures {
    fn is_silent(&self) -> bool {
        self.min.is_none() && self.max.is_none()
    }
}

/// One product line of one maker
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Product {
    /// Its place in the database, such as `polylite/PLA/pla_pro`
    pub path: String,
    /// Its id in the database, which stays when the place changes
    pub uuid: String,
    /// Ids that it had before
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub moved_from: Vec<String>,
    /// Who sells it
    pub maker: Maker,
    /// The product line, such as `PLA Pro`
    pub line: String,
    /// The kind of plastic
    pub material: String,
    /// In g/cm³, as the database says it
    pub density: f64,
    /// Of the nozzle
    #[serde(default, skip_serializing_if = "Temperatures::is_silent")]
    pub nozzle: Temperatures,
    /// Of the bed
    #[serde(default, skip_serializing_if = "Temperatures::is_silent")]
    pub bed: Temperatures,
    /// What the database says about the whole line
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub traits: Vec<String>,
    /// Whether it is no longer made, where that is told
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discontinued: Option<bool>,
    /// The sheet of the maker
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_sheet: Option<String>,
    /// Colors and other variants
    pub variants: Vec<Variant>,
    /// What was measured on the line
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mechanical: Vec<Published>,
}

impl Product {
    /// The variant with exactly this id
    pub fn variant(&self, id: &str) -> Option<&Variant> {
        self.variants.iter().find(|v| v.id == id || v.uuid == id)
    }

    /// Whether this variant is the same stuff as the line
    pub fn contents(&self, variant: &Variant) -> Contents {
        beside(self, variant)
    }
}

impl fmt::Display for Product {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {} [{}]", self.maker, self.line, self.path)
    }
}

/// Which data an answer rests on
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
pub struct DatasetVersion {
    /// The dataset
    pub name: String,
    /// Its own version
    pub version: String,
    /// Of all of its bytes, so that no change goes unseen
    pub sha256: String,
}

impl fmt::Display for DatasetVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}, sha256 {}", self.name, self.version, self.sha256)
    }
}

/// Why data cannot be read
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum DataError {
    /// Something in it is wrong
    #[error("{place}: {what}")]
    Bad {
        /// The file, the line and the record
        place: String,
        /// What is wrong
        what: String,
    },
    /// It is not the data that it says it is
    #[error("the data changed: its digest is {found}, and the pin says {pinned}")]
    Changed {
        /// What the pin says
        pinned: String,
        /// What it is
        found: String,
    },
}

impl DataError {
    pub(crate) fn at(place: impl Into<String>, what: &impl ToString) -> Self {
        Self::Bad {
            place: place.into(),
            what: what.to_string(),
        }
    }
}

/// All products of the snapshot
#[derive(Clone, Debug)]
pub struct Catalog {
    header: Header,
    products: Vec<Product>,
    sha256: String,
    by_id: HashMap<String, usize>,
    moved: BTreeMap<String, usize>,
}

impl Catalog {
    /// The snapshot in this program. It is read once, and compared with its pin
    pub fn bundled() -> Result<&'static Self, DataError> {
        static CATALOG: OnceLock<Result<Catalog, DataError>> = OnceLock::new();
        let read = || {
            let (pin, catalog) = (Pin::bundled()?, Self::read(SNAPSHOT)?);
            match catalog.sha256 == pin.snapshot_sha256 {
                true => Ok(catalog),
                false => Err(DataError::Changed {
                    pinned: pin.snapshot_sha256,
                    found: catalog.sha256,
                }),
            }
        };
        CATALOG.get_or_init(read).as_ref().map_err(Clone::clone)
    }

    /// Reads a snapshot. Nothing is skipped: one bad line refuses all of it
    pub fn read(text: &str) -> Result<Self, DataError> {
        let mut lines = text.lines().zip(1..);
        let line = |number: usize| format!("snapshot, line {number}");
        let (first, _) = lines
            .next()
            .ok_or_else(|| DataError::at("snapshot", &"it is empty"))?;
        let header: Header = serde_json::from_str(first).map_err(|e| DataError::at(line(1), &e))?;
        if header.format != FORMAT {
            let what = format!("form {}, and this program reads {FORMAT}", header.format);
            return Err(DataError::at(line(1), &what));
        }
        let mut products: Vec<Product> = Vec::with_capacity(header.products);
        let mut by_id = HashMap::with_capacity(2 * header.products);
        for (text, number) in lines {
            let product: Product =
                serde_json::from_str(text).map_err(|e| DataError::at(line(number), &e))?;
            let place = || format!("{}, {}", line(number), product.path);
            if products
                .last()
                .is_some_and(|last| last.path >= product.path)
            {
                return Err(DataError::at(
                    place(),
                    &"it is out of order, or there twice",
                ));
            }
            if let Some(what) = product.mechanical.iter().find_map(Published::fault) {
                return Err(DataError::at(place(), &what));
            }
            for id in [&product.path, &product.uuid] {
                if by_id.insert(id.clone(), products.len()).is_some() {
                    return Err(DataError::at(
                        place(),
                        &format!("the id {id} is there twice"),
                    ));
                }
            }
            products.push(product);
        }
        let counted = Header::of(&header.commit, &header.archive_sha256, &products);
        if counted != header {
            let what = format!(
                "it says {} products, {} variants and {} values, and has {}, {} and {}",
                header.products,
                header.variants,
                header.values,
                counted.products,
                counted.variants,
                counted.values
            );
            return Err(DataError::at(line(1), &what));
        }
        let old =
            |(at, p): (usize, &Product)| p.moved_from.clone().into_iter().map(move |id| (id, at));
        let moved = products.iter().enumerate().flat_map(old).collect();
        Ok(Self {
            header,
            products,
            sha256: sha256(text.as_bytes()),
            by_id,
            moved,
        })
    }

    /// The bytes of a snapshot of these products, which are always the same for the same products
    pub fn write(commit: &str, archive_sha256: &str, mut products: Vec<Product>) -> String {
        products.sort_by(|a, b| a.path.cmp(&b.path));
        let mut text = to_line(&Header::of(commit, archive_sha256, &products));
        for product in &products {
            text += &to_line(product);
        }
        text
    }

    /// From which state of the database it is, with its digest
    pub fn version(&self) -> DatasetVersion {
        DatasetVersion {
            name: "Open Filament Database".into(),
            version: self.header.commit.clone(),
            sha256: self.sha256.clone(),
        }
    }

    /// What the first line says
    pub fn header(&self) -> &Header {
        &self.header
    }

    /// Every product, in the order of their paths
    pub fn products(&self) -> &[Product] {
        &self.products
    }

    /// The product with exactly this path or uuid. Anything else is refused, with the products that it may have meant
    pub fn product(&self, id: &str) -> Result<&Product, NoProduct> {
        if let Some(at) = self.by_id.get(id) {
            return Ok(&self.products[*at]);
        }
        if let Some(at) = self.moved.get(id) {
            return Err(NoProduct::Moved {
                id: id.into(),
                to: self.products[*at].path.clone(),
            });
        }
        let found = self.find(id);
        let names = found.iter().map(|p| p.to_string()).collect();
        Err(NoProduct::NotAnId {
            id: id.into(),
            candidates: names,
        })
    }

    /// The product, and the variant where one is asked for
    pub fn choose(&self, id: &str, variant: Option<&str>) -> Result<Choice<'_>, NoProduct> {
        let product = self.product(id)?;
        let find = |v: &str| {
            product.variant(v).ok_or_else(|| NoProduct::NoVariant {
                product: product.path.clone(),
                variant: v.into(),
                variants: product.variants.iter().map(|v| v.id.clone()).collect(),
            })
        };
        Ok(Choice {
            product,
            variant: variant.map(find).transpose()?,
        })
    }

    /// Every product that has all of these words in its maker, line, material or path, or this number on a spool
    ///
    /// The names that fit best come first. It is a list to choose from, also when it has one product
    pub fn find(&self, text: &str) -> Vec<&Product> {
        let words: Vec<String> = words(text).collect();
        if words.is_empty() {
            return Vec::new();
        }
        let mut found: Vec<(u8, &Product)> = (self.products.iter())
            .filter_map(|p| Some((fit(p, text.trim(), &words)?, p)))
            .collect();
        // products are in the order of their paths, and a stable sort keeps that within a rank
        found.sort_by_key(|(rank, _)| *rank);
        found.into_iter().map(|(_, p)| p).collect()
    }
}

/// How well a product fits, from 0 for the best. Nothing if it does not fit
fn fit(product: &Product, text: &str, asked: &[String]) -> Option<u8> {
    let line: Vec<String> = words(&product.line).collect();
    if line == asked {
        return Some(0);
    }
    let is_whole = |own: &[String]| asked.iter().all(|w| own.contains(w));
    if is_whole(&line) {
        return Some(1);
    }
    let all: Vec<String> = [
        &product.maker.id,
        &product.maker.name,
        &product.line,
        &product.material,
        &product.path,
    ]
    .into_iter()
    .chain(&product.maker.parent)
    .flat_map(|t| words(t))
    .collect();
    if is_whole(&all) {
        return Some(2);
    }
    if asked
        .iter()
        .all(|w| all.iter().any(|o| o.starts_with(w.as_str())))
    {
        return Some(3);
    }
    let codes = |s: &Sku| [s.article.clone(), s.gtin.clone(), s.ean.clone()];
    let mut skus = product.variants.iter().flat_map(|v| &v.skus);
    skus.any(|s| codes(s).iter().flatten().any(|c| c == text))
        .then_some(4)
}

fn words(text: &str) -> impl Iterator<Item = String> {
    text.split(|c: char| !c.is_alphanumeric() && c != '+')
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
}

fn to_line(value: &impl Serialize) -> String {
    // structs of texts and finite numbers always become JSON
    serde_json::to_string(value).expect("it is plain data") + "\n"
}

/// A product that somebody named by its exact id, and the variant if one was named
#[derive(Clone, Copy, Debug)]
pub struct Choice<'a> {
    product: &'a Product,
    variant: Option<&'a Variant>,
}

impl<'a> Choice<'a> {
    /// The product line
    pub fn product(self) -> &'a Product {
        self.product
    }

    /// The color or variant. Nothing if none was named
    pub fn variant(self) -> Option<&'a Variant> {
        self.variant
    }

    /// Whether what was chosen is the same stuff as the line that the sheet is about
    pub fn contents(self) -> Contents {
        self.variant
            .map_or(Contents::AsLine, |v| self.product.contents(v))
    }
}

/// Why no product was chosen
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoProduct {
    /// It is no id. A name is never enough, since several makers use the same one
    NotAnId {
        /// What was asked for
        id: String,
        /// Products that have these words, the best first
        candidates: Vec<String>,
    },
    /// The product has another id now
    Moved {
        /// What was asked for
        id: String,
        /// Where it is now
        to: String,
    },
    /// The product has no such variant
    NoVariant {
        /// The product
        product: String,
        /// What was asked for
        variant: String,
        /// The ones there are
        variants: Vec<String>,
    },
}

impl fmt::Display for NoProduct {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const MOST: usize = 12;
        let list = |f: &mut fmt::Formatter<'_>, names: &[String]| {
            write!(f, "{}", names[..names.len().min(MOST)].join(", "))?;
            match names.len().checked_sub(MOST) {
                None | Some(0) => Ok(()),
                Some(more) => write!(f, " and {more} more"),
            }
        };
        match self {
            Self::NotAnId { id, candidates } if candidates.is_empty() => {
                write!(f, "\"{id}\" is no product, and none has a name like it")
            }
            Self::NotAnId { id, candidates } => {
                write!(f, "\"{id}\" is no id of a product. Choose one of: ")?;
                list(f, candidates)
            }
            Self::Moved { id, to } => write!(f, "\"{id}\" is now {to}. Choose it by its new id"),
            Self::NoVariant {
                product,
                variant,
                variants,
            } => {
                write!(f, "{product} has no variant \"{variant}\". It has: ")?;
                list(f, variants)
            }
        }
    }
}

impl std::error::Error for NoProduct {}
