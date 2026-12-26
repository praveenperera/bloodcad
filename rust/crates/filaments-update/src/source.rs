//! Reads an archive of the Open Filament Database
//!
//! The files of the database are read in memory and parsed, and nothing of it is unpacked or run. Every field of a
//! product or a variant is named here, so a field that the database brings in later stops the update until somebody has
//! looked at it. Values that count only for one color would be such a field

use std::collections::BTreeMap;
use std::io::{Read, Take};

use color_eyre::Result;
use color_eyre::eyre::{WrapErr, bail, ensure, eyre};
use feruscad_filaments::{Maker, Product, Published, Sku, Temperatures, Variant, sha256};
use flate2::read::GzDecoder;
use serde::Deserialize;
use serde::de::{DeserializeOwned, IgnoredAny};
use tar::{Archive, EntryType};

/// More than the whole database unpacked. A small archive that unpacks to more is refused
const MOST_BYTES: u64 = 2 << 30;
/// More than any file of the data
const MOST_FILE: u64 = 4 << 20;

/// The parts of the archive that the snapshot needs
pub struct Source {
    /// From the head of the archive
    pub commit: String,
    /// Of the archive
    pub sha256: String,
    /// The licence of the database
    pub licence: String,
    files: BTreeMap<String, Vec<u8>>,
}

#[derive(Deserialize)]
struct RawBrand {
    id: String,
    name: String,
    parent_brand: Option<String>,
}

#[derive(Deserialize)]
struct RawMaterial {
    material: String,
}

type Traits = BTreeMap<String, bool>;

/// Fields that the snapshot leaves out are named and ignored
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[expect(
    dead_code,
    reason = "the ignored fields are named, so that a new one is noticed"
)]
struct RawFilament {
    uuid: String,
    #[serde(default)]
    moved_from: Vec<String>,
    id: String,
    name: String,
    density: f64,
    min_print_temperature: Option<i32>,
    max_print_temperature: Option<i32>,
    min_bed_temperature: Option<i32>,
    max_bed_temperature: Option<i32>,
    data_sheet_url: Option<String>,
    discontinued: Option<bool>,
    #[serde(default)]
    traits: Traits,
    #[serde(default)]
    mechanical: Vec<Published>,
    diameter_tolerance: Option<IgnoredAny>,
    shore_hardness_a: Option<IgnoredAny>,
    shore_hardness_d: Option<IgnoredAny>,
    certifications: Option<IgnoredAny>,
    max_dry_temperature: Option<IgnoredAny>,
    preheat_temperature: Option<IgnoredAny>,
    min_chamber_temperature: Option<IgnoredAny>,
    max_chamber_temperature: Option<IgnoredAny>,
    min_print_speed: Option<IgnoredAny>,
    max_print_speed: Option<IgnoredAny>,
    max_volumetric_speed: Option<IgnoredAny>,
    min_fan_speed: Option<IgnoredAny>,
    max_fan_speed: Option<IgnoredAny>,
    dry_temperature: Option<IgnoredAny>,
    dry_time: Option<IgnoredAny>,
    enclosure: Option<IgnoredAny>,
    chamber_temperature: Option<IgnoredAny>,
    min_nozzle_diameter: Option<IgnoredAny>,
    safety_sheet_url: Option<IgnoredAny>,
    sustainability: Option<IgnoredAny>,
    slicer_ids: Option<IgnoredAny>,
    slicer_settings: Option<IgnoredAny>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[expect(
    dead_code,
    reason = "the ignored fields are named, so that a new one is noticed"
)]
struct RawVariant {
    uuid: String,
    #[serde(default)]
    moved_from: Vec<String>,
    id: String,
    name: String,
    discontinued: Option<bool>,
    #[serde(default)]
    traits: Traits,
    color_hex: IgnoredAny,
    hex_variants: Option<IgnoredAny>,
    transmission_distance: Option<IgnoredAny>,
    sustainability: Option<IgnoredAny>,
    color_standards: Option<IgnoredAny>,
}

#[derive(Deserialize)]
struct RawSize {
    filament_weight: f64,
    diameter: f64,
    gtin: Option<String>,
    ean: Option<String>,
    article_number: Option<String>,
}

impl Source {
    /// Reads a packed archive as the host of the database gives it out for a commit
    pub fn read(archive: &[u8]) -> Result<Self> {
        let unpacked: Take<_> = GzDecoder::new(archive).take(MOST_BYTES);
        let mut commit = None;
        let mut licence = None;
        let mut files = BTreeMap::new();
        for entry in Archive::new(unpacked).entries()? {
            let mut entry = entry.wrap_err("the archive is damaged")?;
            let kind = entry.header().entry_type();
            if kind == EntryType::XGlobalHeader {
                let mut text = String::new();
                entry.read_to_string(&mut text)?;
                // written as `52 comment=<commit>`
                commit = text
                    .trim_end()
                    .split_once(" comment=")
                    .map(|(_, c)| c.to_string());
                continue;
            }
            if kind != EntryType::Regular {
                continue;
            }
            let path = entry.path()?.to_string_lossy().into_owned();
            // the first folder is the name of the archive
            let Some((_, path)) = path.split_once('/') else {
                continue;
            };
            let is_data = path.starts_with("data/") && path.ends_with(".json");
            if !is_data && path != "LICENSE" {
                continue;
            }
            ensure!(
                entry.size() <= MOST_FILE,
                "{path} is too large for this data"
            );
            let path = path.to_string();
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes)?;
            if is_data {
                files.insert(path, bytes);
            } else {
                licence = Some(String::from_utf8(bytes)?);
            }
        }
        let commit =
            commit.ok_or_else(|| eyre!("the archive does not say of which commit it is"))?;
        ensure!(
            commit.len() == 40 && commit.bytes().all(|b| b.is_ascii_hexdigit()),
            "\"{commit}\" is no commit"
        );
        Ok(Self {
            commit,
            sha256: sha256(archive),
            licence: licence.ok_or_else(|| eyre!("the archive has no LICENSE"))?,
            files,
        })
    }

    fn parse<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        let bytes = self
            .files
            .get(path)
            .ok_or_else(|| eyre!("{path} is missing"))?;
        serde_json::from_slice(bytes).wrap_err_with(|| path.to_string())
    }

    /// Every product line with its variants and values
    pub fn products(&self) -> Result<Vec<Product>> {
        // variants stand under their product, whichever order the files come in
        let mut variants: BTreeMap<&str, Vec<Variant>> = BTreeMap::new();
        for path in self.files.keys() {
            let Some(folder) = path.strip_suffix("/variant.json") else {
                continue;
            };
            let (product, id) = folder
                .rsplit_once('/')
                .ok_or_else(|| eyre!("{path} belongs to no product"))?;
            variants
                .entry(product)
                .or_default()
                .push(self.variant(folder, id)?);
        }
        let mut products = Vec::new();
        for path in self.files.keys() {
            if let Some(folder) = path.strip_suffix("/filament.json") {
                products.push(self.product(folder, variants.remove(folder).unwrap_or_default())?);
            }
        }
        if let Some(folder) = variants.keys().next() {
            bail!("{folder} has variants and no filament.json");
        }
        Ok(products)
    }

    fn product(&self, folder: &str, variants: Vec<Variant>) -> Result<Product> {
        let path = folder.strip_prefix("data/").unwrap_or(folder);
        let &[brand, material, id] = path.split('/').collect::<Vec<_>>().as_slice() else {
            bail!("{path} is not a maker, a material and a product");
        };
        let raw: RawFilament = self.parse(&format!("{folder}/filament.json"))?;
        ensure!(raw.id == id, "{path} calls itself {}", raw.id);
        ensure!(
            raw.density.is_finite() && raw.density > 0.0,
            "{path} has a density of {}",
            raw.density
        );
        for value in &raw.mechanical {
            ensure!(
                quoted(value),
                "{path}: {} of {} does not stand in its quote \"{}\"",
                value.property,
                value.as_printed(),
                value.source_quote
            );
        }
        let brand: RawBrand = self.parse(&format!("data/{brand}/brand.json"))?;
        let parent = match brand.parent_brand {
            Some(id) => Some(
                self.parse::<RawBrand>(&format!("data/{id}/brand.json"))?
                    .name,
            ),
            None => None,
        };
        let folder = format!("data/{}/{material}/material.json", brand.id);
        Ok(Product {
            path: path.into(),
            uuid: raw.uuid,
            moved_from: raw.moved_from,
            maker: Maker {
                id: brand.id,
                name: brand.name,
                parent,
            },
            line: raw.name,
            material: self.parse::<RawMaterial>(&folder)?.material,
            density: raw.density,
            nozzle: Temperatures {
                min: raw.min_print_temperature,
                max: raw.max_print_temperature,
            },
            bed: Temperatures {
                min: raw.min_bed_temperature,
                max: raw.max_bed_temperature,
            },
            traits: set(raw.traits),
            discontinued: raw.discontinued,
            data_sheet: raw.data_sheet_url,
            variants,
            mechanical: raw.mechanical,
        })
    }

    fn variant(&self, folder: &str, id: &str) -> Result<Variant> {
        let raw: RawVariant = self.parse(&format!("{folder}/variant.json"))?;
        ensure!(raw.id == id, "{folder} calls itself {}", raw.id);
        let sizes: Vec<RawSize> = self.parse(&format!("{folder}/sizes.json"))?;
        let skus = sizes.into_iter().filter_map(|size| {
            let RawSize {
                filament_weight: grams,
                diameter,
                gtin,
                ean,
                article_number: article,
            } = size;
            let has_number = article.is_some() || gtin.is_some() || ean.is_some();
            has_number.then_some(Sku {
                grams,
                diameter,
                article,
                gtin,
                ean,
            })
        });
        Ok(Variant {
            id: raw.id,
            uuid: raw.uuid,
            moved_from: raw.moved_from,
            name: raw.name,
            traits: set(raw.traits),
            discontinued: raw.discontinued,
            skus: skus.collect(),
        })
    }
}

/// The names of the traits that are set
fn set(traits: Traits) -> Vec<String> {
    let set = traits.into_iter().filter(|(_, is_set)| *is_set);
    set.map(|(name, _)| name).collect()
}

/// Whether the numbers of a value stand in its quote, as the database promises
fn quoted(value: &Published) -> bool {
    let numbers = numbers(&value.source_quote);
    let has = |number: f64| numbers.contains(&number);
    has(value.value) && value.plus_minus.is_none_or(has)
}

/// Every number of a text, with a comma read both as a decimal point and as a mark between thousands
fn numbers(text: &str) -> Vec<f64> {
    let is_part = |c: char| c.is_ascii_digit() || c == '.' || c == ',';
    let mut found = Vec::new();
    for word in text.split(|c: char| !is_part(c)) {
        let word = word.trim_matches(['.', ',']);
        found.extend(word.replace(',', ".").parse::<f64>());
        found.extend(word.replace(',', "").parse::<f64>());
    }
    found
}
