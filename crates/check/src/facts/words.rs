//! The words and numbers of a line

use std::f64::consts::PI;
use std::fmt;

use crate::point::Point;
use crate::trig::{acos, asin, atan, cos, sin, tan};

/// Why a line of facts cannot be understood. Shown with the line, a mark under the place, the reason and a line that is
/// right
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BadFact {
    /// The number of the line, from 1
    pub line: u64,
    /// The whole line
    pub text: String,
    /// Where in the line, in bytes
    pub at: usize,
    /// The reason
    pub why: String,
    /// A line of this kind that is right, or nothing
    pub example: String,
}

impl fmt::Display for BadFact {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "line {} of the facts: {}\n    {}\n    ",
            self.line, self.why, self.text
        )?;
        // the mark counts characters, and a tab stays one so that it lines up
        for c in self.text[..self.text.floor_char_boundary(self.at)].chars() {
            f.write_str(if c == '\t' { "\t" } else { " " })?;
        }
        f.write_str("^")?;
        if !self.example.is_empty() {
            write!(f, "\nright is, for example:\n    {}", self.example)?;
        }
        Ok(())
    }
}

pub(super) type Parsed<T> = Result<T, BadFact>;

/// A word of a line. A comma is a word of its own
#[derive(Clone, Copy)]
struct Word<'a> {
    text: &'a str,
    at: usize,
}

/// The words of one line, read from left to right
pub(super) struct Words<'a> {
    pub line: u64,
    pub text: &'a str,
    pub example: &'static str,
    all: Vec<Word<'a>>,
    next: usize,
}

/// A number. With `+-` in front it stands for itself and its mirror image
#[derive(Clone, Copy, Debug)]
pub(super) struct Num {
    pub value: f64,
    pub both: bool,
}

impl Num {
    /// The number on one side, which `s` tells as 1 or -1
    pub(super) fn with_sign(self, s: f64) -> f64 {
        if self.both {
            self.value * s
        } else {
            self.value
        }
    }

    /// The same for an end of a range, where the outside changes sides too
    pub(super) fn on_side(self, s: f64) -> f64 {
        if self.value.is_finite() {
            self.with_sign(s)
        } else {
            self.value * s
        }
    }
}

/// What makes a word a number when it begins like this
const BEGINNINGS: [&str; 10] = [
    "±", "sin(", "cos(", "tan(", "asin(", "acos(", "atan(", "sqrt(", "pi*", "pi/",
];

impl<'a> Words<'a> {
    /// Splits a line at blanks and commas, and leaves out what follows a `#`. Text in quotes is one word
    pub(super) fn new(text: &'a str, line: u64) -> Parsed<Self> {
        let mut out = Self {
            line,
            text,
            example: "",
            all: Vec::new(),
            next: 0,
        };
        let bytes = text.as_bytes();
        let is_blank = |c: u8| matches!(c, b' ' | b'\t' | b'\r');
        let mut at = 0;
        while at < bytes.len() && bytes[at] != b'#' {
            let start = at;
            match bytes[at] {
                c if is_blank(c) => {
                    at += 1;
                    continue;
                }
                b',' => at += 1,
                b'"' => {
                    let Some(long) = bytes[start + 1..].iter().position(|&c| c == b'"') else {
                        return Err(BadFact {
                            line,
                            text: text.to_owned(),
                            at: start,
                            why: "this quote has no end".to_owned(),
                            example: "part \"left hinge\"".to_owned(),
                        });
                    };
                    let end = start + 1 + long;
                    out.all.push(Word {
                        text: &text[start + 1..end],
                        at: start,
                    });
                    at = end + 1;
                    continue;
                }
                _ => {
                    while at < bytes.len()
                        && !is_blank(bytes[at])
                        && !matches!(bytes[at], b',' | b'#')
                    {
                        at += 1;
                    }
                }
            }
            out.all.push(Word {
                text: &text[start..at],
                at: start,
            });
        }
        Ok(out)
    }

    pub(super) fn is_at_end(&self) -> bool {
        self.next == self.all.len()
    }

    /// Goes back to the first word
    pub(super) fn rewind(&mut self) {
        self.next = 0;
    }

    /// Goes past the next word
    pub(super) fn pass(&mut self) {
        self.next += 1;
    }

    /// Where the next word starts, or where the line ends
    pub(super) fn place(&self) -> usize {
        match (self.all.get(self.next), self.all.last()) {
            (Some(next), _) => next.at,
            (None, Some(last)) => last.at + last.text.len() + 1,
            (None, None) => 0,
        }
    }

    pub(super) fn bad_at(&self, at: usize, why: impl Into<String>) -> BadFact {
        BadFact {
            line: self.line,
            text: self.text.to_owned(),
            at: at.min(self.text.len()),
            why: why.into(),
            example: self.example.to_owned(),
        }
    }

    pub(super) fn bad(&self, why: impl Into<String>) -> BadFact {
        self.bad_at(self.place(), why)
    }

    /// What stands at the next place, for a message
    pub(super) fn here(&self) -> String {
        self.all.get(self.next).map_or_else(
            || "the line ends".to_owned(),
            |w| format!("there is `{}`", w.text),
        )
    }

    /// The next word, which is empty at the end of the line
    pub(super) fn peek(&self) -> &'a str {
        self.all.get(self.next).map_or("", |w| w.text)
    }

    /// Takes the next word if it is this one
    pub(super) fn skip(&mut self, word: &str) -> bool {
        let is_there = !self.is_at_end() && self.peek() == word;
        self.next += usize::from(is_there);
        is_there
    }

    pub(super) fn need(&mut self, word: &str) -> Parsed<()> {
        if self.skip(word) {
            Ok(())
        } else {
            Err(self.bad(format!("here comes `{word}`, but {}", self.here())))
        }
    }

    pub(super) fn take(&mut self, what: &str) -> Parsed<&'a str> {
        let word = self.peek();
        if self.is_at_end() || word == "," {
            return Err(self.bad(format!("here comes {what}, but {}", self.here())));
        }
        self.pass();
        Ok(word)
    }

    pub(super) fn done(&self) -> Parsed<()> {
        if self.is_at_end() {
            Ok(())
        } else {
            Err(self.bad(format!("the line should end here, but {}", self.here())))
        }
    }

    /// Whether the next word is meant as a number
    pub(super) fn has_number(&self) -> bool {
        let word = self.peek();
        match word.as_bytes() {
            [] => false,
            [b'0'..=b'9' | b'-' | b'.' | b'(', ..] | [b'+', _, ..] => true,
            _ => word == "pi" || BEGINNINGS.iter().any(|b| word.starts_with(b)),
        }
    }

    fn no_number(&self, word: &str) -> BadFact {
        if word.ends_with('%') {
            return self.bad(format!(
                "`{word}` is no number. A share stands only behind `within` at the end of a `volume` or `cut` line, as \
                 in: volume 48588 within 0.5%"
            ));
        }
        self.bad(format!(
            "`{word}` is no number. Write mm and degrees without a unit, and calculations without blanks, as \
             45-3*cos(30)"
        ))
    }

    /// A number, or a small calculation without blanks such as `50+24.6*cos(30)`, with angles in degrees
    pub(super) fn number(&mut self, what: &str) -> Parsed<Num> {
        if !self.has_number() {
            return Err(self.bad(format!("here comes {what}, a number, but {}", self.here())));
        }
        let word = self.peek();
        let mirrored = word.strip_prefix("+-").or_else(|| word.strip_prefix('±'));
        let value = Sum::value_of(mirrored.unwrap_or(word)).ok_or_else(|| self.no_number(word))?;
        self.pass();
        Ok(Num {
            value,
            both: mirrored.is_some(),
        })
    }

    /// A number that has no mirror image
    pub(super) fn plain(&mut self, what: &str) -> Parsed<f64> {
        let at = self.place();
        let n = self.number(what)?;
        if n.both {
            return Err(self.bad_at(
                at,
                format!("{what} is one number, so it cannot start with `+-`"),
            ));
        }
        Ok(n.value)
    }

    pub(super) fn above_zero(&mut self, what: &str) -> Parsed<f64> {
        let at = self.place();
        let n = self.plain(what)?;
        if n > 0.0 {
            Ok(n)
        } else {
            Err(self.bad_at(at, format!("{what} has to be above 0")))
        }
    }

    pub(super) fn count(&mut self, what: &str) -> Parsed<u32> {
        let at = self.place();
        let n = self.plain(what)?;
        if !(0.0..=1e6).contains(&n) || n != n.round() {
            return Err(self.bad_at(at, format!("{what} is a whole number from 0 up")));
        }
        Ok(n as u32)
    }

    /// All numbers up to the next other word
    pub(super) fn numbers(&mut self, what: &str) -> Parsed<Vec<Num>> {
        let mut out = vec![self.number(what)?];
        while self.has_number() {
            out.push(self.number(what)?);
        }
        Ok(out)
    }

    /// Three numbers without a mirror image
    pub(super) fn point(&mut self, what: &str) -> Parsed<Point> {
        let mut part = |axis: &str| self.plain(&format!("{axis} of {what}"));
        Ok(Point::new(part("x")?, part("y")?, part("z")?))
    }
}

/// A calculation while it is read
struct Sum<'a> {
    text: &'a [u8],
    at: usize,
    /// How many brackets and signs are open around the place
    depth: usize,
}

/// Nobody writes more brackets inside each other
const MOST_BRACKETS: usize = 100;

impl<'a> Sum<'a> {
    fn value_of(text: &'a str) -> Option<f64> {
        let mut sum = Self {
            text: text.as_bytes(),
            at: 0,
            depth: 0,
        };
        let value = sum.total()?;
        (sum.at == text.len() && value.is_finite()).then_some(value)
    }

    fn skip(&mut self, c: u8) -> bool {
        let is_there = self.text.get(self.at) == Some(&c);
        self.at += usize::from(is_there);
        is_there
    }

    fn total(&mut self) -> Option<f64> {
        let mut sum = self.product()?;
        loop {
            if self.skip(b'+') {
                sum += self.product()?;
            } else if self.skip(b'-') {
                sum -= self.product()?;
            } else {
                return Some(sum);
            }
        }
    }

    fn product(&mut self) -> Option<f64> {
        let mut all = self.factor()?;
        loop {
            if self.skip(b'*') {
                all *= self.factor()?;
            } else if self.skip(b'/') {
                all /= self.factor()?;
            } else {
                return Some(all);
            }
        }
    }

    fn factor(&mut self) -> Option<f64> {
        if self.depth == MOST_BRACKETS {
            return None;
        }
        self.depth += 1;
        let out = self.shallow_factor();
        self.depth -= 1;
        out
    }

    fn shallow_factor(&mut self) -> Option<f64> {
        if self.skip(b'-') {
            return Some(-self.factor()?);
        }
        if self.skip(b'+') {
            return self.factor();
        }
        if self.skip(b'(') {
            return self.closed();
        }
        let name = self.run(|c| c.is_ascii_lowercase());
        if name == "pi" {
            return Some(PI);
        }
        if !name.is_empty() {
            if !self.skip(b'(') {
                return None;
            }
            let x = self.closed()?;
            let turn = PI / 180.0;
            return match name {
                "sin" => Some(sin(x * turn)),
                "cos" => Some(cos(x * turn)),
                "tan" => Some(tan(x * turn)),
                "asin" => Some(asin(x) / turn),
                "acos" => Some(acos(x) / turn),
                "atan" => Some(atan(x) / turn),
                "sqrt" => Some(x.sqrt()),
                _ => None,
            };
        }
        self.run(|c| c.is_ascii_digit() || c == b'.').parse().ok()
    }

    /// The bytes from here on that pass a test, which only plain letters and digits do
    fn run(&mut self, is_part: impl Fn(u8) -> bool) -> &'a str {
        let from = self.at;
        while self.text.get(self.at).is_some_and(|&c| is_part(c)) {
            self.at += 1;
        }
        str::from_utf8(&self.text[from..self.at]).unwrap_or("")
    }

    /// What stands in brackets, after the first one
    fn closed(&mut self) -> Option<f64> {
        let x = self.total()?;
        self.skip(b')').then_some(x)
    }
}
