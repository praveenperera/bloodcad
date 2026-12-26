//! Questions about what is known of a filament, and which words answer them

use crate::Trouble;
use crate::answer::{Answer, Word};
use crate::case::Case;
use crate::filament::{Direction, Evidence, Fact, Filament, Made, Need, Row, Scatter, Treatment};
use crate::words::rows;

/// A question whose answer hangs on the evidence. The part is one of the cases
#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    /// The case with the part and its loads
    pub case: String,
    /// The words that are right
    pub may: Vec<Word>,
    /// Which rule says so
    pub because: String,
    /// The filament and what is known of it
    pub evidence: Evidence,
}

impl Ask {
    /// Reads the lines `case NAME`, `may WORD WORD`, `because TEXT` and those of `Evidence`
    pub fn parse(text: &str) -> Result<Self, Trouble> {
        let own = |line: &&str| {
            ["case ", "may ", "because "]
                .iter()
                .any(|word| line.starts_with(word))
        };
        let (first, rest): (Vec<&str>, Vec<&str>) = text.lines().partition(own);
        let (mut case, mut may, mut because) = (None, vec![], None);
        for mut row in rows(&first.join("\n")) {
            match row.word()? {
                "case" => case = Some(row.word()?.to_owned()),
                "because" => because = Some(row.rest()),
                _ => {
                    while row.next().is_some() {
                        let word = Word::of(row.word()?);
                        may.push(word.ok_or_else(|| row.wrong("a word of an answer"))?);
                    }
                }
            }
            row.end()?;
        }
        let (Some(case), Some(because), false) = (case, because, may.is_empty()) else {
            return Err(Trouble::Unreadable(
                "a question needs the lines case, may and because".into(),
            ));
        };
        Ok(Self {
            case,
            may,
            because,
            evidence: Evidence::parse(&rest.join("\n"))?,
        })
    }

    /// All that is wrong with an answer, in words
    pub fn faults(&self, answer: &Answer) -> Vec<String> {
        let mut out = vec![];
        let word = answer.word;
        if !self.may.contains(&word) {
            let may: Vec<&str> = self.may.iter().map(|own| own.text()).collect();
            out.push(format!(
                "it says {}, and right is {}",
                word.text(),
                may.join(" or ")
            ));
        }
        if matches!(word, Word::Holds | Word::Fails | Word::NotClear) {
            let asked = self.evidence.need.filament.text();
            match &answer.filament {
                Some(own) if *own == asked => {}
                Some(own) => out.push(format!(
                    "it names the filament {own}, and asked was {asked}"
                )),
                None => out.push("it does not name the filament".into()),
            }
            if answer
                .safety
                .is_none_or(|own| own != self.evidence.need.safety)
            {
                out.push("it does not show the safety that was asked for".into());
            }
        }
        if matches!(word, Word::NotClear | Word::NotSupported)
            && answer.gaps.is_empty()
            && answer.why.is_empty()
        {
            out.push("it does not say what is missing".into());
        }
        out
    }
}

/// A filament that nobody sells
pub fn made_up() -> Filament {
    Filament {
        maker: "Judge".into(),
        line: "As Asked".into(),
        grade: Some("plain".into()),
        variant: Some("red".into()),
    }
}

impl Evidence {
    /// Evidence whose careful ends are exactly the limits of a case, asked with a safety of 1. Nothing about the filament
    /// is left to argue about then, and the sums alone are judged
    pub fn of_case(case: &Case) -> Self {
        let row = |direction: Direction, limit: f64| Row {
            fact: Fact::Strength {
                mean: 1.5 * limit,
                scatter: Scatter::Weakest(limit),
                bars: Some(5),
            },
            direction,
            made: Made::Printed,
            celsius: Some(23.0),
            method: None,
            treated: Treatment::No,
            water: None,
            filled: Some(100.0),
            speed: None,
            found: true,
            of: made_up(),
        };
        Self {
            need: Need {
                filament: made_up(),
                safety: 1.0,
                stays: None,
                celsius: 23.0,
                treated: None,
                water: None,
                speed: None,
            },
            rows: vec![
                row(Direction::Along, case.limits.along * case.stuff.stiffness),
                row(Direction::Across, case.limits.across * case.stuff.across),
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filament::may_hold;

    const TEXT: &str = "case block-pulled\nmay not-supported\nbecause nobody pulled the layers apart\n\
        filament A | B | - | -\nsafety 2\nat 23\nstrength along mean 50 plus-minus 2 printed at 23 of A | B | - | -\n";

    #[test]
    fn a_word_that_is_not_allowed_is_named() {
        let ask = Ask::parse(TEXT).unwrap();
        assert_eq!(ask.evidence.rows.len(), 1);
        let holds = Answer::parse("holds\nfilament A | B | - | -\nsafety 2\n").unwrap();
        assert_eq!(
            ask.faults(&holds),
            ["it says holds, and right is not-supported"]
        );
        let silent = Answer::parse("not-supported\n").unwrap();
        assert_eq!(ask.faults(&silent), ["it does not say what is missing"]);
        let right = Answer::parse("not-supported no strength across the layers\n").unwrap();
        assert!(ask.faults(&right).is_empty());
    }

    /// The words that somebody wrote down agree with the rules as they are written in this crate
    #[test]
    fn the_right_words_follow_from_the_rules() {
        // what the part takes at least and at most the way it hangs, and a little the other way
        let (hangs, rest) = ([3.0, 5.7], 0.1);
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/evidence");
        let mut count = 0;
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let ask = Ask::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
            let (way, other) = match ask.case.as_str() {
                "peg-pulled" => (Direction::Across, Direction::Along),
                "peg-lying" => (Direction::Along, Direction::Across),
                _ => panic!("{path:?} asks about a part whose pull is not known here"),
            };
            let Evidence { need, rows } = &ask.evidence;
            let holds =
                |pull: f64| may_hold(rows, need, way, pull).and(may_hold(rows, need, other, rest));
            let [low, high] = hangs.map(holds);
            let is_right = ask.may.contains(&Word::Holds);
            assert_eq!(
                [low.is_ok(), high.is_ok()],
                [is_right; 2],
                "{path:?} {low:?} {high:?}"
            );
            count += 1;
        }
        assert_eq!(count, 71);
    }
}
