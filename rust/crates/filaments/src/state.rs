//! In which state bars were tested: treated after the print or not, dry or damp
//!
//! Heat after the print and water change what a plastic takes more than most settings do, so both are parsed here and
//! not left to whoever reads the words of a source

use std::fmt;

use bloodcad_strength::Known;

/// What was done to printed bars beyond drying them and leaving them in the air of a laboratory
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Treated {
    /// Nothing
    No,
    /// They were annealed or changed in another way, in these words. They tell nothing about a part that was not
    Was(String),
}

impl fmt::Display for Treated {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::No => f.write_str("none"),
            Self::Was(how) => f.write_str(how),
        }
    }
}

/// How much water was in the bars
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Water {
    /// The source says that they were dry
    Dry,
    /// They lay in water or in damp air until they had taken some
    Damp,
}

impl fmt::Display for Water {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Dry => "dry",
            Self::Damp => "damp",
        })
    }
}

/// Reads what the catalog says was done to bars. Words that are not known here count as a treatment, so an answer needs
/// somebody who read them
pub(crate) fn of_words(words: &str) -> (Known<Treated>, Known<Water>) {
    if words.starts_with("not annealed") {
        return (Known::Is(Treated::No), Known::NotSaid);
    }
    let water = match words.contains("dried") {
        true => Known::Is(Water::Dry),
        false => Known::NotSaid,
    };
    (Known::Is(Treated::Was(words.into())), water)
}

/// Why a part of a filament has to count as damp, unless its user says that it stays dry
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TakesWater {
    /// It is a polyamide or has one in it, in the words of the catalog or of the user
    Polyamide(String),
    /// Damp bars of it were weaker than dry ones
    Tested {
        /// The value of the dry bars, by its id
        dry: String,
        /// The value of the damp bars
        damp: String,
    },
}

impl fmt::Display for TakesWater {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Polyamide(name) => write!(f, "{name} is a polyamide or has one in it"),
            Self::Tested { dry, damp } => {
                write!(f, "damp bars ({damp}) were weaker than dry ones ({dry})")
            }
        }
    }
}

/// Whether a name of a plastic or of a product line is one of a polyamide
pub(crate) fn is_polyamide(name: &str) -> bool {
    let name = name.to_lowercase();
    // "Support for PA12" is made to go with a polyamide, and is none
    let name = name.split(" for ").next().unwrap_or_default();
    let mut words = name.split(|c: char| !c.is_ascii_alphanumeric());
    words.any(|word| {
        let is_numbered = |rest: &str| rest.bytes().all(|b| b.is_ascii_digit());
        // PEBA is made of blocks, and some of them are polyamide
        matches!(word, "ppa" | "paht" | "copa" | "peba" | "polyamide")
            || word.contains("nylon")
            || word.strip_prefix("pa").is_some_and(is_numbered)
    })
}
