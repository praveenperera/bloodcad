//! Goes through the bytes of a STEP file: blanks, comments, texts, numbers and lists

use std::str::from_utf8;

use crate::error::ImportErrorKind::{self, BadNumber, BadSyntax, TooDeep, TooMany, Truncated};
use crate::text;

/// Most lists inside each other
pub(super) const MOST_DEEP: usize = 64;
/// Most values of one record, as they take far more room than their text
const MOST_VALUES: usize = 10_000_000;
/// More digits than this do not fit into the number of a record
const MOST_DIGITS: usize = 18;

/// What is wrong at a byte. The line of it is only counted for an error that somebody gets to see
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Slip {
    pub(super) kind: ImportErrorKind,
    pub(super) at: usize,
}

/// A value of a record
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Value<'a> {
    /// `$` or `*`
    Nothing,
    Number(f64),
    Text(String),
    /// A word between dots, such as `T` for true
    Flag(&'a str),
    /// The number of a record, which may not be there
    Link(u64),
    List(Vec<Value<'a>>),
    /// The values behind a word that says what they are, such as `LENGTH_MEASURE(25.4)`
    Typed(Vec<Value<'a>>),
}

impl Value<'_> {
    pub(super) fn real(&self) -> Option<f64> {
        match self {
            Self::Number(x) => Some(*x),
            Self::Typed(values) => match &values[..] {
                [one] => one.real(),
                _ => None,
            },
            _ => None,
        }
    }
}

/// A word with its values
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Entity<'a> {
    pub(super) word: &'a str,
    pub(super) values: Vec<Value<'a>>,
    /// The byte where the word starts
    pub(super) at: usize,
}

/// A place in the bytes of a file, which never lies behind their end
#[derive(Clone, Copy, Debug)]
pub(super) struct Scan<'a> {
    data: &'a [u8],
    at: usize,
    /// How many more values the present record may have
    values_left: usize,
}

const fn is_letter(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

impl<'a> Scan<'a> {
    pub(super) fn new(data: &'a [u8], at: usize) -> Self {
        Self {
            data,
            at: at.min(data.len()),
            values_left: MOST_VALUES,
        }
    }

    pub(super) fn at(&self) -> usize {
        self.at
    }

    pub(super) fn peek(&self) -> Option<u8> {
        self.data.get(self.at).copied()
    }

    fn skip(&mut self, count: usize) {
        self.at = (self.at + count).min(self.data.len());
    }

    /// Goes on while the bytes are of a kind, and gives those
    fn take(&mut self, is_kind: impl Fn(u8) -> bool) -> &'a [u8] {
        let rest = &self.data[self.at..];
        let end = rest.iter().position(|&b| !is_kind(b));
        let found = &rest[..end.unwrap_or(rest.len())];
        self.at += found.len();
        found
    }

    /// Goes on behind this byte if it is the next one
    pub(super) fn eat(&mut self, wanted: u8) -> bool {
        let is_there = self.peek() == Some(wanted);
        self.at += usize::from(is_there);
        is_there
    }

    pub(super) fn follows(&self, word: &[u8]) -> bool {
        self.data[self.at..].starts_with(word)
    }

    pub(super) fn slip(&self, kind: ImportErrorKind) -> Slip {
        Slip { kind, at: self.at }
    }

    /// Goes on to the next byte that is no blank and in no comment
    pub(super) fn gap(&mut self) {
        loop {
            self.take(|b| matches!(b, b' ' | b'\n' | b'\r' | b'\t'));
            if !self.follows(b"/*") {
                return;
            }
            self.skip(2);
            let end = self.data[self.at..].windows(2).position(|w| w == b"*/");
            self.skip(end.map_or(usize::MAX - self.at, |n| n + 2));
        }
    }

    /// Goes behind the next semicolon that is in no text and no comment
    pub(super) fn pass(&mut self) -> Result<(), Slip> {
        let start = *self;
        while let Some(b) = self.peek() {
            match b {
                b';' => {
                    self.skip(1);
                    return Ok(());
                }
                // a doubled quote ends one text and starts the next
                b'\'' | b'"' => {
                    self.skip(1);
                    self.take(|c| c != b);
                    self.skip(1);
                }
                b'/' if self.follows(b"/*") => self.gap(),
                _ => self.skip(1),
            }
        }
        Err(start.slip(Truncated))
    }

    pub(super) fn word(&mut self) -> &'a str {
        from_utf8(self.take(is_letter)).unwrap_or_default()
    }

    /// The number behind `#`
    pub(super) fn link(&mut self) -> Result<u64, Slip> {
        self.skip(1);
        let start = *self;
        let digits = self.take(|b| b.is_ascii_digit());
        if digits.is_empty() || digits.len() > MOST_DIGITS {
            return Err(start.slip(BadNumber));
        }
        Ok(digits.iter().fold(0, |n, b| n * 10 + u64::from(b - b'0')))
    }

    /// A word and the values behind it
    pub(super) fn entity(&mut self) -> Result<Entity<'a>, Slip> {
        self.entity_in(0)
    }

    fn entity_in(&mut self, depth: usize) -> Result<Entity<'a>, Slip> {
        let start = *self;
        let word = self.word();
        self.gap();
        if word.is_empty() || !self.eat(b'(') {
            return Err(start.slip(BadSyntax));
        }
        Ok(Entity {
            word,
            values: self.list(depth)?,
            at: start.at,
        })
    }

    /// The values behind an open bracket, up to the closed one
    fn list(&mut self, depth: usize) -> Result<Vec<Value<'a>>, Slip> {
        let mut out = Vec::new();
        self.gap();
        if self.eat(b')') {
            return Ok(out);
        }
        loop {
            out.push(self.value(depth + 1)?);
            self.gap();
            match self.peek() {
                None => return Err(self.slip(Truncated)),
                Some(b')') => {
                    self.skip(1);
                    return Ok(out);
                }
                Some(b',') => self.skip(1),
                Some(_) => return Err(self.slip(BadSyntax)),
            }
        }
    }

    fn value(&mut self, depth: usize) -> Result<Value<'a>, Slip> {
        if depth > MOST_DEEP {
            return Err(self.slip(TooDeep { most: MOST_DEEP }));
        }
        let too_many = self.slip(TooMany { most: MOST_VALUES });
        self.values_left = self.values_left.checked_sub(1).ok_or(too_many)?;
        self.gap();
        let start = *self;
        let first = self.peek().ok_or(self.slip(Truncated))?;
        Ok(match first {
            b'$' | b'*' => {
                self.skip(1);
                Value::Nothing
            }
            b'#' => Value::Link(self.link()?),
            b'(' => {
                self.skip(1);
                Value::List(self.list(depth)?)
            }
            b'\'' | b'"' => Value::Text(self.text(first)?),
            b'.' => {
                self.skip(1);
                let word = self.word();
                if !self.eat(b'.') {
                    return Err(start.slip(BadSyntax));
                }
                Value::Flag(word)
            }
            b'0'..=b'9' | b'-' | b'+' => {
                let word = self
                    .take(|b| b.is_ascii_digit() || matches!(b, b'-' | b'+' | b'.' | b'e' | b'E'));
                Value::Number(text::number(word).ok_or(start.slip(BadNumber))?)
            }
            _ if is_letter(first) => Value::Typed(self.entity_in(depth)?.values),
            _ => return Err(self.slip(BadSyntax)),
        })
    }

    /// A text without its quotes. Signs beyond ASCII are written as `\X2\00E9\X0\` and in three
    /// other ways
    fn text(&mut self, quote: u8) -> Result<String, Slip> {
        let start = *self;
        self.skip(1);
        let mut out = Vec::new();
        let mut page = Page::Latin;
        loop {
            out.extend(
                self.take(|b| b != quote && b != b'\\')
                    .iter()
                    .filter(|b| !matches!(b, b'\n' | b'\r')),
            );
            match self.peek() {
                None => return Err(start.slip(Truncated)),
                Some(b'\\') => {
                    self.skip(1);
                    self.escaped(quote, &mut page, &mut out)?;
                }
                Some(_) => {
                    self.skip(1);
                    if !self.eat(quote) {
                        return Ok(text::name(&out));
                    }
                    out.push(quote);
                }
            }
        }
    }

    /// What stands behind a backslash
    fn escaped(&mut self, quote: u8, page: &mut Page, out: &mut Vec<u8>) -> Result<(), Slip> {
        let wide = if self.follows(b"X2\\") {
            4
        } else if self.follows(b"X4\\") {
            8
        } else {
            0
        };
        if wide > 0 {
            self.skip(3);
            while !self.follows(b"\\X0\\") {
                let sign = self.sign(wide).ok_or(self.slip(BadSyntax))?;
                push_sign(sign, out);
                self.skip(wide);
            }
            self.skip(4);
        } else if self.follows(b"X\\") {
            self.skip(2);
            // what stands here instead of the digits may be the end of the text
            if let Some(sign) = self.sign(2) {
                push_sign(sign, out);
                self.skip(2);
            }
        } else if self.follows(b"S\\") {
            self.skip(2);
            if let Some(low) = self.low_half(quote) {
                push_sign(page.upper(low), out);
            }
        } else if let Some(other) = self.page() {
            *page = other;
            self.skip(3);
        } else if self.eat(b'\\') {
            out.push(b'\\');
        }
        Ok(())
    }

    /// The plain letter that stands for a sign beyond ASCII. A quote in it is doubled as anywhere in
    /// a text, and a single one is the end of the text
    fn low_half(&mut self, quote: u8) -> Option<u8> {
        let low = self.peek().filter(|b| matches!(b, b' '..=b'~'))?;
        if low == quote {
            if self.data.get(self.at + 1) != Some(&quote) {
                return None;
            }
            self.skip(1);
        }
        self.skip(1);
        Some(low)
    }

    /// The page that `\PA\` chooses, behind its first backslash
    fn page(&self) -> Option<Page> {
        match self.data.get(self.at..self.at + 3)? {
            b"PA\\" => Some(Page::Latin),
            &[b'P', b'B'..=b'I', b'\\'] => Some(Page::Other),
            _ => None,
        }
    }

    /// The number of a sign from so many hex digits
    fn sign(&self, wide: usize) -> Option<u32> {
        let digits = self.data.get(self.at..self.at + wide)?;
        digits
            .iter()
            .try_fold(0, |n: u32, &b| Some(n << 4 | char::from(b).to_digit(16)?))
    }
}

/// Which signs a text means with `\S\`
#[derive(Clone, Copy)]
enum Page {
    /// ISO 8859-1, whose numbers are the ones of Unicode
    Latin,
    /// One of the other parts of ISO 8859, whose signs the reader does not know
    Other,
}

impl Page {
    fn upper(self, low: u8) -> u32 {
        match self {
            Self::Latin => u32::from(low | 0x80),
            Self::Other => char::REPLACEMENT_CHARACTER.into(),
        }
    }
}

fn push_sign(sign: u32, out: &mut Vec<u8>) {
    let sign = char::from_u32(sign).unwrap_or(char::REPLACEMENT_CHARACTER);
    out.extend(sign.encode_utf8(&mut [0; 4]).bytes());
}
