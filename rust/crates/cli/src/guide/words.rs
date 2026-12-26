//! Which sections and calls fit some words

use feruscad_lang::CallInfo;
use feruscad_trig::ln;

use super::pages::{About, Pages, Section};

/// Words that say nothing about a topic
const EMPTY: &str = "a an the of to in on at for with and or how do does i is it my what which when where from by as be can make get use using not no that this";

/// The words of a question that say something
pub struct Words(Vec<String>);

/// Where a section has a word
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Nowhere,
    Once,
    Often,
    Title,
}

impl Place {
    fn weight(self) -> f64 {
        match self {
            Self::Nowhere => 0.0,
            Self::Once => 1.0,
            Self::Often => 2.0,
            Self::Title => 6.0,
        }
    }
}

/// A section with how well it fits
pub struct Fit<'a> {
    pub section: &'a Section,
    pub points: f64,
}

impl Words {
    /// The words, or nothing when none of them says anything
    pub fn of(question: &str) -> Option<Self> {
        let words: Vec<String> = split(question)
            .filter(|own| !EMPTY.split(' ').any(|empty| empty == own))
            .map(|own| stem(&own))
            .collect();
        (!words.is_empty()).then_some(Self(words))
    }

    /// Whether the words match in order, including short words such as "in" and "from"
    pub fn same_title(title: &str, topic: &str) -> bool {
        split(title).eq(split(topic))
    }

    /// The words of a title or a question in one order, to tell whether two of them ask for the same
    pub fn key(text: &str) -> Vec<String> {
        let mut words = match Self::of(text) {
            Some(own) => own.0,
            // "How is it" says nothing by itself, and is a title all the same
            None => split(text).collect(),
        };
        words.sort_unstable();
        words.dedup();
        words
    }

    /// The words that nothing in the guide and no call has
    pub fn unknown(&self, pages: &Pages, calls: &[CallInfo]) -> Vec<String> {
        let texts = pages.all().iter().map(|own| own.text.clone());
        let calls = calls
            .iter()
            .map(|own| format!("{} {}", spread(name_of(own)), own.doc));
        let all: Vec<String> = texts
            .chain(calls)
            .flat_map(|own| split(&own).collect::<Vec<_>>())
            .collect();
        let unknown = self.0.iter().filter(|own| count(&all, own) == 0);
        unknown.cloned().collect()
    }

    /// Whether one section fits so well that a reader wants it at once
    pub fn is_clear(&self, fits: &[Fit]) -> bool {
        let Some((first, rest)) = fits.split_first() else {
            return false;
        };
        // a page also answers for the sections that it contains
        let second = rest.iter().find(|fit| !first.section.covers(fit.section));
        first.points >= 5.0 * self.0.len() as f64
            && second.is_none_or(|own| first.points > 1.5 * own.points)
    }

    /// The sections that have the words, the best first. A word that few of them have counts more
    pub fn sections<'a>(&self, pages: &'a Pages) -> Vec<Fit<'a>> {
        let all = pages.all();
        let titles: Vec<Vec<String>> = all
            .iter()
            .map(|own| {
                let page = if own.is_page() { own.name.as_str() } else { "" };
                split(&format!("{} {page}", own.title)).collect()
            })
            .collect();
        let texts: Vec<Vec<String>> = all.iter().map(|own| split(&own.text).collect()).collect();
        let mut points = vec![0.0; all.len()];
        let mut is_missing = vec![false; all.len()];
        for word in &self.0 {
            let places: Vec<Place> = titles
                .iter()
                .zip(&texts)
                .map(|(title, text)| {
                    if count(title, word) > 0 {
                        return Place::Title;
                    }
                    match count(text, word) {
                        0 => Place::Nowhere,
                        1 | 2 => Place::Once,
                        _ => Place::Often,
                    }
                })
                .collect();
            let having = places.iter().filter(|own| **own != Place::Nowhere).count();
            let rare = ln(1.0 + all.len() as f64 / having.max(1) as f64);
            for (at, place) in places.iter().enumerate() {
                points[at] += rare * place.weight();
                is_missing[at] |= *place == Place::Nowhere;
            }
        }
        let mut fits: Vec<Fit> = all
            .iter()
            .zip(points)
            .zip(is_missing)
            .map(|((section, points), is_missing)| {
                let reader = match section.about {
                    About::Models => 1.5,
                    About::Library => 1.0,
                    About::Plans => 0.25,
                };
                let all_words = if is_missing { 1.0 / 3.0 } else { 1.0 };
                Fit {
                    section,
                    points: points * reader * all_words,
                }
            })
            .filter(|own| own.points > 0.0)
            .collect();
        fits.sort_by(|a, b| b.points.total_cmp(&a.points));
        fits
    }

    /// The calls that have all of the words in their names or their texts, the best first
    pub fn calls(&self, all: &[CallInfo]) -> Vec<CallInfo> {
        let mut fits: Vec<(usize, &CallInfo)> = all
            .iter()
            .filter_map(|own| {
                let name: Vec<String> = split(&spread(name_of(own))).collect();
                let doc: Vec<String> = split(&own.doc).collect();
                let points = self.0.iter().map(|word| {
                    if count(&name, word) > 0 {
                        Some(3)
                    } else {
                        (count(&doc, word) > 0).then_some(1)
                    }
                });
                Some((points.sum::<Option<usize>>()?, own))
            })
            .collect();
        fits.sort_by_key(|(points, _)| std::cmp::Reverse(*points));
        fits.into_iter().map(|(_, own)| own.clone()).collect()
    }
}

/// The name of a call without its type and its parameters, such as `cut` or `Counterbore`
pub fn name_of(call: &CallInfo) -> &str {
    let end = call.signature.find(['(', ':']);
    let name = &call.signature[..end.unwrap_or(call.signature.len())];
    name.rsplit_once('.').map_or(name, |(_, own)| own)
}

/// How many groups of three letters two names share, by their length. It finds a name in spite of a mistake
pub fn alike(asked: &str, name: &str) -> f64 {
    let bare = |text: &str| -> Vec<char> {
        let small = text.to_lowercase();
        small.chars().filter(|own| own.is_alphanumeric()).collect()
    };
    let (asked, name) = (bare(asked), bare(name));
    let shared = asked
        .windows(3)
        .filter(|own| name.windows(3).any(|other| other == *own))
        .count();
    if shared < 2 {
        return 0.0;
    }
    shared as f64 / (asked.len() + name.len()) as f64
}

/// The words of a text in small letters
fn split(text: &str) -> impl Iterator<Item = String> {
    let small = text.to_lowercase();
    let words: Vec<String> = small
        .split(|own: char| !own.is_alphanumeric())
        .filter(|own| !own.is_empty())
        .map(str::to_string)
        .collect();
    words.into_iter()
}

/// How many words start with this one
fn count(words: &[String], word: &str) -> usize {
    words.iter().filter(|own| own.starts_with(word)).count()
}

/// `CountersunkHole` as two words
fn spread(name: &str) -> String {
    let mut out = String::new();
    for own in name.chars() {
        if own.is_uppercase() {
            out.push(' ');
        }
        out.push(own);
    }
    out
}

/// A word without the ending of more than one, so that `bodies` finds `body` and the other way round
fn stem(word: &str) -> String {
    let start = word.strip_suffix("ies").or_else(|| word.strip_suffix('y'));
    if let Some(start) = start.filter(|own| own.len() > 2) {
        return start.into();
    }
    match word.strip_suffix('s') {
        Some(start) if word.len() > 3 && !start.ends_with('s') => start.into(),
        _ => word.into(),
    }
}
