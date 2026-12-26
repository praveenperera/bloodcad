//! Numbers and words of the text files

use crate::Trouble;
use crate::point::{Point, point};

/// A number with six digits that matter, without zeros at its end
pub fn short(x: f64) -> String {
    digits(x, 6)
}

/// A number with so many digits that matter, without zeros at its end
pub fn digits(x: f64, count: i32) -> String {
    if x == 0.0 {
        return "0".into();
    }
    if !x.is_finite() {
        return "none".into();
    }
    let size = x.abs().log10().floor() as i32;
    let after = (count - 1 - size).clamp(0, 14) as usize;
    let text = format!("{x:.after$}");
    if !text.contains('.') {
        return text;
    }
    let cut = text.trim_end_matches('0').trim_end_matches('.');
    if cut == "-0" { "0".into() } else { cut.into() }
}

/// A share as text, such as `12.50 %`
pub fn percent(share: f64) -> String {
    format!("{:.2} %", 100.0 * share)
}

/// Three numbers as the texts have them
pub fn of_point(a: Point) -> String {
    format!("{} {} {}", digits(a.x, 9), digits(a.y, 9), digits(a.z, 9))
}

/// Reads the words of one line one after the other
pub struct Words<'a> {
    words: Vec<&'a str>,
    at: usize,
    row: usize,
}

/// The lines of a text that say something. A `#` starts a comment
pub fn rows(text: &str) -> impl Iterator<Item = Words<'_>> {
    text.lines().enumerate().filter_map(|(i, line)| {
        let words: Vec<&str> = line
            .split('#')
            .next()
            .unwrap_or_default()
            .split_whitespace()
            .collect();
        (!words.is_empty()).then_some(Words {
            words,
            at: 0,
            row: i + 1,
        })
    })
}

impl<'a> Words<'a> {
    /// The trouble that something else stands where `wanted` belongs. The word is the one that was read last
    pub fn wrong(&self, wanted: &str) -> Trouble {
        let own = self
            .at
            .checked_sub(1)
            .and_then(|at| self.words.get(at))
            .unwrap_or(&"nothing");
        Trouble::Unreadable(format!(
            "line {}: {own} stands where {wanted} belongs",
            self.row
        ))
    }
    /// The next word
    pub fn word(&mut self) -> Result<&'a str, Trouble> {
        self.at += 1;
        self.words
            .get(self.at - 1)
            .copied()
            .ok_or_else(|| self.wrong("a word"))
    }
    /// The next word without taking it
    pub fn next(&self) -> Option<&'a str> {
        self.words.get(self.at).copied()
    }
    /// All words that are left, as one text
    pub fn rest(&mut self) -> String {
        let out = self.words[self.at.min(self.words.len())..].join(" ");
        self.at = self.words.len();
        out
    }
    /// Takes this word, or fails when another one stands there
    pub fn want(&mut self, word: &str) -> Result<(), Trouble> {
        if self.word()? == word {
            Ok(())
        } else {
            Err(self.wrong(word))
        }
    }
    /// Takes this word if it is the next one
    pub fn takes(&mut self, word: &str) -> bool {
        let is_there = self.next() == Some(word);
        self.at += usize::from(is_there);
        is_there
    }
    /// A finite number
    pub fn number(&mut self) -> Result<f64, Trouble> {
        let word = self.word()?;
        word.parse()
            .ok()
            .filter(|x: &f64| x.is_finite())
            .ok_or_else(|| self.wrong("a number"))
    }
    /// A number above zero
    pub fn above(&mut self, what: &str) -> Result<f64, Trouble> {
        let x = self.number()?;
        if x > 0.0 {
            Ok(x)
        } else {
            Err(self.wrong(&format!("{what} above 0")))
        }
    }
    /// A whole number
    pub fn count(&mut self) -> Result<usize, Trouble> {
        self.word()?
            .parse()
            .map_err(|_| self.wrong("a whole number"))
    }
    /// Three numbers
    pub fn place(&mut self) -> Result<Point, Trouble> {
        Ok(point(self.number()?, self.number()?, self.number()?))
    }
    /// Three numbers as a direction, which comes back with length one
    pub fn way(&mut self) -> Result<Point, Trouble> {
        let v = self.place()?;
        if v.len() > 1e-9 {
            Ok(v.unit())
        } else {
            Err(self.wrong("a direction"))
        }
    }
    /// Fails when something is left on the line
    pub fn end(&mut self) -> Result<(), Trouble> {
        if self.at >= self.words.len() {
            return Ok(());
        }
        self.at += 1;
        Err(self.wrong("the end of the line"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_keep_their_digits_and_lose_their_zeros() {
        assert_eq!(short(1234.5678), "1234.57");
        assert_eq!(short(-0.000_123_456_78), "-0.000123457");
        assert_eq!(short(40.0), "40");
        assert_eq!(digits(1e-16, 6), "0");
        assert_eq!(digits(1_234_567.8, 3), "1234568");
    }
    #[test]
    fn a_wrong_word_is_named_with_its_line() {
        let mut row = rows("# only a comment\n\nway 1 zwei 3").next().unwrap();
        assert_eq!(row.word().unwrap(), "way");
        assert_eq!(
            row.place().unwrap_err().to_string(),
            "line 3: zwei stands where a number belongs"
        );
        let mut row = rows("a inf").next().unwrap();
        row.word().unwrap();
        assert!(row.number().is_err());
    }
}
