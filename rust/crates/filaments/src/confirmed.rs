//! Which values of the catalog somebody has found in the documents that they come from
//!
//! The catalog is written by many hands. A value that nobody has compared with its document is shown, and is evidence for
//! nothing. The list is kept by document with a digest of the values, so a value that an update brings in or changes is
//! not taken for one that was compared

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use feruscad_strength::{Date, Reading};
use serde::{Deserialize, Serialize};

use crate::catalog::{Catalog, DataError};
use crate::digest::sha256;
use crate::published::Published;
use crate::supplement::date;

/// The name of the list in the index
pub(crate) const FILE: &str = "confirmed.json";

/// Whether a number stands in its source
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Confirmed {
    /// It stands there word for word, as compared on this day
    WordForWord(Date),
    /// Somebody looked at the document on this day and saw it, though its text does not give the words of the catalog
    ByEye(Date),
    /// Somebody opened the document on this day and did not find it, for this reason
    NotFound(Date, String),
    /// Nobody has opened the document for these values
    NotCompared,
}

impl Confirmed {
    /// Whether somebody found the number in its source, in either way
    pub fn is_found(&self) -> bool {
        matches!(self, Self::WordForWord(_) | Self::ByEye(_))
    }

    /// The same for the solver
    pub(crate) fn reading(&self) -> Reading {
        match self {
            Self::WordForWord(day) | Self::ByEye(day) => Reading::On(*day),
            Self::NotFound(day, _) => Reading::NotFound(*day),
            Self::NotCompared => Reading::NotCompared,
        }
    }
}

impl fmt::Display for Confirmed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WordForWord(day) => write!(f, "found in its source word for word on {day}"),
            Self::ByEye(day) => write!(f, "seen in its source by eye on {day}"),
            Self::NotFound(_, why) => write!(f, "NOT CONFIRMED: {why}"),
            Self::NotCompared => {
                f.write_str("NOT CONFIRMED: nobody has compared it with its source")
            }
        }
    }
}

/// One document that the values of the catalog were compared with
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Compared {
    /// The day, such as `2026-12-24`
    pub on: String,
    /// The digest of the values that the catalog had from there on that day
    pub values: String,
    /// Those that somebody saw there by eye, and not word for word
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub by_eye: BTreeSet<String>,
    /// Those that are not there, or that could not be read, each with why
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub not_found: BTreeMap<String, String>,
}

/// Every document that was opened to compare values, by its address
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Comparisons(pub BTreeMap<String, Compared>);

/// How the list names a value, with all that a slip could change
fn line(product: &str, value: &Published) -> String {
    format!(
        "{product} {} {}: {}",
        value.property.name(),
        value.direction.name(),
        value.as_printed()
    )
}

/// The values that the catalog has from an address, in the words of the list
pub fn values_from(catalog: &Catalog, address: &str) -> BTreeSet<String> {
    FromThere::of(catalog, address).lines
}

/// The values that the catalog has from one document
struct FromThere {
    /// In the words of the list
    lines: BTreeSet<String>,
    /// Of everything that the catalog says about them, but for the day on which somebody copied them
    digest: String,
}

impl FromThere {
    fn of(catalog: &Catalog, address: &str) -> Self {
        let mut lines = BTreeSet::new();
        let mut all = String::new();
        for product in catalog.products() {
            let values = product.mechanical.iter();
            for value in values.filter(|v| v.source_url == address) {
                lines.insert(line(&product.path, value));
                let value = Published {
                    retrieved: String::new(),
                    ..value.clone()
                };
                #[expect(clippy::expect_used, reason = "numbers of the catalog are finite")]
                let value = serde_json::to_string(&value).expect("a value makes JSON");
                all += &format!("{} {value}\n", product.path);
            }
        }
        Self {
            lines,
            digest: sha256(all.as_bytes()),
        }
    }
}

impl Comparisons {
    /// Reads the list. A day that is none and a value that no document has are refused
    pub fn read(text: &str) -> Result<Self, DataError> {
        let list: Self = serde_json::from_str(text).map_err(|e| DataError::at(FILE, &e))?;
        for (address, compared) in &list.0 {
            if date(&compared.on).is_none() {
                let what = format!("\"{}\" is no day", compared.on);
                return Err(DataError::at(format!("{FILE}, {address}, on"), &what));
            }
            if let Some((value, _)) = compared.not_found.iter().find(|(_, w)| w.trim().is_empty()) {
                let place = format!("{FILE}, {address}, not_found, {value}");
                return Err(DataError::at(place, &"it has to say why"));
            }
            if let Some(value) = compared
                .by_eye
                .iter()
                .find(|v| compared.not_found.contains_key(*v))
            {
                let place = format!("{FILE}, {address}, by_eye, {value}");
                return Err(DataError::at(place, &"it is in not_found too"));
            }
        }
        Ok(list)
    }

    /// As it is written to a file
    pub fn to_text(&self) -> String {
        #[expect(clippy::expect_used, reason = "maps of texts always make JSON")]
        let text = serde_json::to_string_pretty(self).expect("a list makes JSON");
        text + "\n"
    }

    /// Notes that all values which the catalog has from this address were compared on this day. A value that was not
    /// found has to be one of them
    pub fn add(
        &mut self,
        catalog: &Catalog,
        address: &str,
        on: &str,
        by_eye: BTreeSet<String>,
        not_found: BTreeMap<String, String>,
    ) -> Result<usize, DataError> {
        let FromThere { lines, digest } = FromThere::of(catalog, address);
        if lines.is_empty() {
            return Err(DataError::at(
                address,
                &"the catalog has no value from there",
            ));
        }
        let mut exceptions = not_found.keys().chain(&by_eye);
        if let Some(value) = exceptions.find(|v| !lines.contains(*v)) {
            return Err(DataError::at(
                address,
                &format!("the catalog has no \"{value}\" from there"),
            ));
        }
        let compared = Compared {
            on: on.into(),
            values: digest,
            by_eye,
            not_found,
        };
        let mut list = self.clone();
        list.0.insert(address.into(), compared);
        *self = Self::read(&list.to_text())?;
        Ok(lines.len())
    }

    /// Leaves only documents of which the catalog has the same values as on the day of the comparison
    pub fn current(mut self, catalog: &Catalog) -> Current {
        self.0
            .retain(|address, compared| FromThere::of(catalog, address).digest == compared.values);
        Current(self)
    }

    /// Addresses whose values nobody has compared as they are now, with those values
    pub fn open(&self, catalog: &Catalog) -> BTreeMap<String, BTreeSet<String>> {
        let products = catalog.products().iter();
        let addresses = products.flat_map(|p| p.mechanical.iter().map(|v| &v.source_url));
        let addresses: BTreeSet<&String> = addresses.collect();
        let mut open = BTreeMap::new();
        for address in addresses {
            let FromThere { lines, digest } = FromThere::of(catalog, address);
            if self.0.get(address).map(|c| &c.values) != Some(&digest) {
                open.insert(address.clone(), lines);
            }
        }
        open
    }

    /// One line for each document, for the index
    pub(crate) fn lines(&self) -> impl Iterator<Item = (String, String)> {
        self.0.iter().map(|(address, compared)| {
            let mut says = format!("compared on {}, values {}", compared.on, compared.values);
            for value in &compared.by_eye {
                says += &format!(", by eye: {value}");
            }
            for (value, why) in &compared.not_found {
                says += &format!(", not found: {value} ({why})");
            }
            (format!("{FILE}/{address}"), says)
        })
    }
}

/// The comparisons that hold for the catalog as it is now
#[derive(Clone, Debug)]
pub struct Current(Comparisons);

impl Current {
    /// What is known about one value of a product
    pub fn of(&self, product: &str, value: &Published) -> Confirmed {
        let Some(compared) = self.0.0.get(&value.source_url) else {
            return Confirmed::NotCompared;
        };
        let line = line(product, value);
        let is_by_eye = compared.by_eye.contains(&line);
        let why = compared.not_found.get(&line);
        match (why, date(&compared.on)) {
            (Some(why), Some(day)) => Confirmed::NotFound(day, why.clone()),
            (None, Some(day)) if is_by_eye => Confirmed::ByEye(day),
            (None, Some(day)) => Confirmed::WordForWord(day),
            (_, None) => Confirmed::NotCompared,
        }
    }
}
