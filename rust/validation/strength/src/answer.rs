//! What a solver says about a case, as a file with a few lines
//!
//! Whoever asks a solver writes such a file, so the judge knows no solver

use crate::Trouble;
use crate::words::{Words, rows, short};

/// A number of a solver and the range that it gives for it
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    /// The number itself
    pub value: f64,
    /// The least that it may be
    pub from: f64,
    /// The most that it may be
    pub to: f64,
}

/// What the numbers of a solver measure
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Measure {
    /// The largest strain itself
    Strain,
    /// The largest stress, over the stiffness
    Stress,
    /// The largest stress of planes laid through the stress around each place, over the stiffness
    Fitted,
}

/// The numbers of an answer. A solver leaves out what it does not say
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Numbers {
    /// What the two below are
    pub measure: Measure,
    /// How far the place of the first load moves, in mm
    pub way: Option<Range>,
    /// How far the place of the part moves that moves farthest, in mm
    pub farthest: Option<Range>,
    /// The largest pull along the layers
    pub along: Option<Range>,
    /// The largest pull across them
    pub across: Option<Range>,
    /// The largest pull in any direction, for a filament that is as strong across its layers as along them
    pub most: Option<Range>,
}

/// The four words that a solver may say, and none at all
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Word {
    /// It holds
    Holds,
    /// It breaks
    Fails,
    /// It cannot tell
    NotClear,
    /// It does not take such a question
    NotSupported,
    /// It ended without any answer
    Broken,
}

impl Word {
    /// All of them
    pub const ALL: [Self; 5] = [
        Self::Holds,
        Self::Fails,
        Self::NotClear,
        Self::NotSupported,
        Self::Broken,
    ];
    /// As the files have it
    pub fn text(self) -> &'static str {
        match self {
            Self::Holds => "holds",
            Self::Fails => "fails",
            Self::NotClear => "not-clear",
            Self::NotSupported => "not-supported",
            Self::Broken => "broken",
        }
    }
    /// The word of such a text
    pub fn of(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|own| own.text() == text)
    }
}

/// An answer with all that it says beside the word
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    /// The word
    pub word: Word,
    /// What it says for its reason. May be empty
    pub why: String,
    /// Its numbers, where it gives any
    pub numbers: Option<Numbers>,
    /// The name of the filament that it says it used
    pub filament: Option<String>,
    /// The safety that it says it used
    pub safety: Option<f64>,
    /// Each gap in the evidence that it names
    pub gaps: Vec<String>,
}

impl Answer {
    /// An answer of a word and a reason alone
    pub fn only(word: Word, why: &str) -> Self {
        Self {
            word,
            why: one_line(why),
            numbers: None,
            filament: None,
            safety: None,
            gaps: vec![],
        }
    }

    /// Reads an answer: a line with its word, and lines such as `measure stress`, `along 0.0051 from 0.0047 to 0.0056`,
    /// `filament NAME`, `safety 2` and `gap TEXT`
    pub fn parse(text: &str) -> Result<Self, Trouble> {
        let mut out: Option<Self> = None;
        let (mut measure, mut way, mut farthest) = (None, None, None);
        let (mut along, mut across, mut most) = (None, None, None);
        let (mut filament, mut safety, mut gaps) = (None, None, vec![]);
        for mut row in rows(text) {
            let kind = row.word()?;
            if let Some(word) = Word::of(kind) {
                if out.is_some() {
                    return Err(Trouble::Unreadable("an answer has one word".into()));
                }
                out = Some(Self::only(word, &row.rest()));
                continue;
            }
            match kind {
                "measure" => {
                    measure = Some(match row.word()? {
                        "strain" => Measure::Strain,
                        "stress" => Measure::Stress,
                        "fitted" => Measure::Fitted,
                        _ => return Err(row.wrong("strain, stress or fitted")),
                    });
                }
                "way" => way = Some(range(&mut row)?),
                "farthest" => farthest = Some(range(&mut row)?),
                "along" => along = Some(range(&mut row)?),
                "across" => across = Some(range(&mut row)?),
                "most" => most = Some(range(&mut row)?),
                "filament" => filament = Some(row.rest()),
                "safety" => safety = Some(row.above("a safety")?),
                "gap" => gaps.push(row.rest()),
                _ => return Err(row.wrong("a line of an answer")),
            }
            row.end()?;
        }
        let Some(out) = out else {
            return Err(Trouble::Unreadable("an answer lacks its word".into()));
        };
        let has_numbers = [way, farthest, along, across, most]
            .iter()
            .any(Option::is_some);
        let numbers = match measure {
            Some(measure) => Some(Numbers {
                measure,
                way,
                farthest,
                along,
                across,
                most,
            }),
            None if has_numbers => {
                let why = "an answer with numbers has to say what they measure";
                return Err(Trouble::Unreadable(why.into()));
            }
            None => None,
        };
        Ok(Self {
            numbers,
            filament,
            safety,
            gaps,
            ..out
        })
    }

    /// The lines of an answer, as `Answer::parse` reads them
    pub fn text(&self) -> String {
        let mut out = format!("{} {}", self.word.text(), self.why)
            .trim()
            .to_owned()
            + "\n";
        if let Some(n) = self.numbers {
            let measure = match n.measure {
                Measure::Strain => "strain",
                Measure::Stress => "stress",
                Measure::Fitted => "fitted",
            };
            out += &format!("measure {measure}\n");
            for (name, range) in [
                ("way", n.way),
                ("farthest", n.farthest),
                ("along", n.along),
                ("across", n.across),
                ("most", n.most),
            ] {
                if let Some(r) = range {
                    let (value, from, to) = (short(r.value), short(r.from), short(r.to));
                    out += &format!("{name} {value} from {from} to {to}\n");
                }
            }
        }
        if let Some(name) = &self.filament {
            out += &format!("filament {}\n", one_line(name));
        }
        if let Some(safety) = self.safety {
            out += &format!("safety {}\n", short(safety));
        }
        for gap in &self.gaps {
            out += &format!("gap {}\n", one_line(gap));
        }
        out
    }
}

/// A `#` would begin a comment
fn one_line(text: &str) -> String {
    text.replace('#', "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn range(row: &mut Words) -> Result<Range, Trouble> {
    let value = row.number()?;
    row.want("from")?;
    let from = row.number()?;
    row.want("to")?;
    let to = row.number()?;
    if !(from <= value && value <= to) {
        return Err(row.wrong("a number that lies in its own range"));
    }
    Ok(Range { value, from, to })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "holds within the model\nmeasure stress\nway 0.5 from 0.4 to 0.6\nalong 0.005 from 0.0047 to 0.0056\n\
        filament A | B\nsafety 2\ngap nobody tested the layers\n";

    #[test]
    fn an_answer_says_the_same_after_reading() {
        let answer = Answer::parse(TEXT).unwrap();
        assert_eq!(answer.text(), TEXT);
        assert_eq!(answer.word, Word::Holds);
        assert_eq!(answer.numbers.unwrap().along.unwrap().to, 0.0056);
    }
    #[test]
    fn half_an_answer_is_none() {
        for (from, to) in [
            ("holds within the model\n", ""),
            ("measure stress\n", ""),
            ("from 0.4", "from 0.55"),
            ("to 0.6", "to nan"),
            ("safety 2", "safety 0"),
            ("gap", "fails\ngap"),
        ] {
            assert!(Answer::parse(&TEXT.replace(from, to)).is_err(), "{from}");
        }
    }
}
