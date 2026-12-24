//! In which state bars were tested: treated after the print or not, dry or damp
//!
//! Heat after the print and water change what a plastic takes more than most settings do, so both are parsed here and
//! not left to whoever reads the words of a source

use bloodcad_strength::{Known, Treated, Water};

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

/// Whether a name of a plastic is one of a polyamide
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
