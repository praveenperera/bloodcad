//! Whether a color or variant is the same stuff as its line
//!
//! A sheet is about the line. Glow powder, fibers, metal or a silk finish change what a plastic takes, so a variant that
//! has something the line does not have gets no value of the line. The list below names what changes nothing, and
//! everything else counts as a change, also words that the database brings in later

use std::collections::BTreeSet;

use crate::catalog::{Product, Variant};

/// Tags that are about color, use or origin, and not about what is mixed in
const HARMLESS: [&str; 12] = [
    "translucent",
    "transparent",
    "without_pigments",
    "gradual_color_change",
    "bio_based",
    "recyclable",
    "biodegradable",
    "home_compostable",
    "industrially_compostable",
    "filtration_recommended",
    "limited_edition",
    "biocompatible",
];

/// For a name that may be one of a color or one of what is mixed in
const PERHAPS_METAL: &str = "perhaps_metal";

/// Words in names that tell what the tags forgot, with the tag that they stand for
///
/// Copper, silver, gold and the like are names of plain colors far more often than of powders, but a name does not tell
/// which, so they count as a change too. Cobalt is not here, since it stands for a blue
const WORDS: [(&str, &str); 64] = [
    ("glow", "glow"),
    ("gitd", "glow"),
    ("luminous", "glow"),
    ("phosphorescent", "glow"),
    ("neon", "neon"),
    ("fluo", "neon"),
    ("fluor", "neon"),
    ("fluorescent", "neon"),
    ("fluorescente", "neon"),
    ("silk", "silk"),
    ("satin", "silk"),
    ("matte", "matte"),
    ("matt", "matte"),
    ("glitter", "glitter"),
    ("sparkle", "glitter"),
    ("sparkling", "glitter"),
    ("sparkly", "glitter"),
    ("twinkling", "glitter"),
    ("galaxy", "glitter"),
    ("shimmer", "glitter"),
    ("shimmering", "glitter"),
    ("pearl", "pearlescent"),
    ("pearlescent", "pearlescent"),
    ("iridescent", "iridescent"),
    ("chameleon", "iridescent"),
    ("metallic", "imitates_metal"),
    ("metal", "imitates_metal"),
    ("marble", "imitates_marble"),
    ("stone", "imitates_stone"),
    ("granite", "imitates_stone"),
    ("rock", "imitates_stone"),
    ("concrete", "imitates_stone"),
    ("wood", "contains_wood"),
    ("bamboo", "contains_wood"),
    ("cork", "contains_cork"),
    ("carbon", "contains_carbon_fiber"),
    ("cf", "contains_carbon_fiber"),
    ("gf", "contains_glass_fiber"),
    ("kevlar", "contains_kevlar"),
    ("ceramic", "contains_ceramic"),
    ("lw", "foaming"),
    ("aero", "foaming"),
    ("recycled", "recycled"),
    ("conductive", "conductive"),
    ("esd", "esd_safe"),
    ("thermochromic", "temperature_color_change"),
    ("dual", "coextruded"),
    ("bicolor", "coextruded"),
    ("copper", PERHAPS_METAL),
    ("bronze", PERHAPS_METAL),
    ("brass", PERHAPS_METAL),
    ("silver", PERHAPS_METAL),
    ("gold", PERHAPS_METAL),
    ("golden", PERHAPS_METAL),
    ("steel", PERHAPS_METAL),
    ("iron", PERHAPS_METAL),
    ("aluminium", PERHAPS_METAL),
    ("aluminum", PERHAPS_METAL),
    ("alumine", PERHAPS_METAL),
    ("titanium", PERHAPS_METAL),
    ("chrome", PERHAPS_METAL),
    ("nickel", PERHAPS_METAL),
    ("tungsten", PERHAPS_METAL),
    ("zinc", PERHAPS_METAL),
];

/// Fibers wear out a nozzle, so a line that has them is abrasive in every color
const FIBERS: [&str; 3] = [
    "contains_carbon_fiber",
    "contains_glass_fiber",
    "contains_kevlar",
];

/// What a variant is, next to its line
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Contents {
    /// Nothing says that there is more in it than color. Values of the line may stand for it, as values of the line
    AsLine,
    /// It has something else in it, in the words of the database. No value of the line stands for it
    More(Vec<String>),
}

/// What a variant has that its line does not have
pub(crate) fn beside(product: &Product, variant: &Variant) -> Contents {
    let line = of_line(product);
    let mut own = tags(&variant.traits);
    own.extend(words(&variant.name));
    own.extend(words(&variant.id));
    let more: Vec<String> = own.difference(&line).map(ToString::to_string).collect();
    match more.is_empty() {
        true => Contents::AsLine,
        false => Contents::More(more),
    }
}

/// What the line itself is, by its own tags, by its name, or since every one of its variants is so. A line with one
/// variant says nothing with it, since the tag may be about that color alone
fn of_line(product: &Product) -> BTreeSet<&str> {
    let mut line = tags(&product.traits);
    line.extend(words(&product.line));
    if let [first, others @ ..] = product.variants.as_slice()
        && !others.is_empty()
    {
        let mut shared = tags(&first.traits);
        shared.retain(|tag| others.iter().all(|v| v.traits.iter().any(|own| own == tag)));
        line.extend(shared);
    }
    if FIBERS.iter().any(|fiber| line.contains(fiber)) {
        line.insert("abrasive");
    }
    line
}

fn tags(traits: &[String]) -> BTreeSet<&str> {
    let tags = traits.iter().map(String::as_str);
    tags.filter(|tag| !HARMLESS.contains(tag)).collect()
}

fn words<'a>(name: &str) -> impl Iterator<Item = &'a str> + use<'a> {
    let name = name.to_lowercase();
    WORDS
        .iter()
        .filter(move |(word, _)| {
            name.split(|c: char| !c.is_alphanumeric())
                .any(|w| w == *word)
        })
        .map(|(_, tag)| *tag)
}
