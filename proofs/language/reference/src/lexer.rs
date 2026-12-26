//! From letters to words

use crate::units;

/// The largest whole number that every calculation keeps exact, 2^53
pub const MOST_WHOLE: i64 = 9_007_199_254_740_992;

/// A place in the text, from its first byte to the one behind it
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Span {
    /// The first byte
    pub start: usize,
    /// The byte behind the last one
    pub end: usize,
}

impl Span {
    /// From the start of this one to the end of the other
    pub fn to(self, other: Self) -> Self {
        Self {
            start: self.start,
            end: other.end,
        }
    }
}

/// Why a text is refused, and where
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    /// The code that the documentation gives it
    pub code: &'static str,
    /// The place
    pub at: Span,
    /// For somebody who looks for the cause
    pub why: String,
}

impl Refusal {
    /// An error at a place
    pub fn new(code: &'static str, at: Span, why: impl Into<String>) -> Self {
        Self {
            code,
            at,
            why: why.into(),
        }
    }
}

/// What a word is
#[derive(Clone, Debug, PartialEq)]
pub enum Word {
    /// A name, or a word of the language such as `let`
    Name(String),
    /// A whole number
    Whole(i64),
    /// A number with a fraction or a power of ten
    Number(f64),
    /// A number with its unit
    Size(f64, &'static units::Unit),
    /// A text, with words between the braces
    Text(Vec<Piece>),
    /// A sign such as `=>`
    Sign(&'static str),
    /// A line that begins with `///`
    Doc(String),
    /// The end of the text
    End,
}

/// A piece of a text in quotes
#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    /// Letters as they are
    Letters(String),
    /// The words of a value, with an end behind them
    Value(Vec<Token>),
}

/// A word with its place
#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    /// What it is
    pub word: Word,
    /// Where it stands
    pub at: Span,
    /// Whether a new line begins between the word before and this one
    pub fresh: bool,
}

/// The longer ones first, so that `..=` is not read as `..`
const SIGNS: [&str; 34] = [
    "..=", "...", "=>", "->", "==", "!=", "<=", ">=", "&&", "||", "..", "+", "-", "*", "/", "%",
    "^", "<", ">", "=", "!", "?", ".", ",", ":", ";", "(", ")", "[", "]", "{", "}", "|", "&",
];

struct Reader<'a> {
    text: &'a str,
    at: usize,
    end: usize,
}

/// All words of a text
pub fn words(text: &str) -> Result<Vec<Token>, Refusal> {
    let mut reader = Reader {
        text,
        // some editors put a mark before the text
        at: if text.starts_with('\u{feff}') { 3 } else { 0 },
        end: text.len(),
    };
    reader.all()
}

impl Reader<'_> {
    fn rest(&self) -> &str {
        &self.text[self.at..self.end]
    }

    fn from(&self, start: usize) -> Span {
        Span {
            start,
            end: self.at,
        }
    }

    fn take_while(&mut self, fits: impl Fn(char) -> bool) -> &str {
        let start = self.at;
        let length = self.rest().find(|own| !fits(own));
        self.at += length.unwrap_or(self.end - start);
        &self.text[start..self.at]
    }

    fn all(&mut self) -> Result<Vec<Token>, Refusal> {
        let mut tokens = Vec::new();
        // what is open, so that a bracket without an end is told where it begins
        let mut open: Vec<(&str, Span)> = Vec::new();
        loop {
            let fresh = self.skip()?;
            let start = self.at;
            let Some(first) = self.rest().chars().next() else {
                if let Some((sign, at)) = open.first() {
                    return Err(Refusal::new(
                        "unclosed",
                        *at,
                        format!("`{sign}` has no end"),
                    ));
                }
                tokens.push(Token {
                    word: Word::End,
                    at: self.from(start),
                    fresh,
                });
                return Ok(tokens);
            };
            let word = if first.is_ascii_digit() {
                self.number()?
            } else if first == '"' {
                self.quoted()?
            } else if self.rest().starts_with("///") {
                let line = self.take_while(|own| own != '\n');
                Word::Doc(line[3..].trim().to_string())
            } else if first.is_alphabetic() || first == '_' {
                Word::Name(self.name().to_string())
            } else {
                let found = SIGNS.iter().find(|sign| self.rest().starts_with(**sign));
                let Some(sign) = found else {
                    self.at += first.len_utf8();
                    // a text in the quotes of another language
                    if first == '\''
                        && let Some(length) = self.rest().find('\'')
                        && !self.rest()[..length].contains('\n')
                    {
                        self.at += length + 1;
                    }
                    return Err(Refusal::new(
                        "bad_character",
                        self.from(start),
                        first.to_string(),
                    ));
                };
                self.at += sign.len();
                let at = self.from(start);
                match *sign {
                    "(" | "[" | "{" => open.push((sign, at)),
                    ")" | "]" | "}" => {
                        let last = open.pop();
                        let before = last.map(|(sign, _)| sign);
                        if !matches!(
                            (before, *sign),
                            (Some("("), ")") | (Some("["), "]") | (Some("{"), "}")
                        ) {
                            return Err(match last {
                                Some((_, open)) => Refusal::new("unclosed", open, "it has no end"),
                                None => Refusal::new(
                                    "unexpected_token",
                                    at,
                                    "a bracket that closes nothing",
                                ),
                            });
                        }
                    }
                    _ => {}
                }
                Word::Sign(sign)
            };
            tokens.push(Token {
                word,
                at: self.from(start),
                fresh,
            });
        }
    }

    /// Goes over spaces and comments, and tells whether a line ended there
    fn skip(&mut self) -> Result<bool, Refusal> {
        let mut fresh = self.at == 0;
        loop {
            let blank = self.take_while(char::is_whitespace);
            fresh |= blank.contains('\n');
            let rest = self.rest();
            if rest.starts_with("//") && !rest.starts_with("///") {
                self.take_while(|own| own != '\n');
            } else if let Some(inside) = rest.strip_prefix("/*") {
                let Some(length) = inside.find("*/") else {
                    let start = self.at;
                    self.at += 2;
                    return Err(Refusal::new("unclosed", self.from(start), "a comment"));
                };
                fresh |= rest[..length + 2].contains('\n');
                self.at += length + 4;
            } else {
                return Ok(fresh);
            }
        }
    }

    fn name(&mut self) -> &str {
        self.take_while(|own| own.is_alphanumeric() || own == '_')
    }

    /// Digits, with one `_` at a time between two of them
    fn digits(&mut self) {
        self.take_while(|own| own.is_ascii_digit());
        while let Some(more) = self.rest().strip_prefix('_')
            && more.starts_with(|own: char| own.is_ascii_digit())
        {
            self.at += 1;
            self.take_while(|own| own.is_ascii_digit());
        }
    }

    fn number(&mut self) -> Result<Word, Refusal> {
        let start = self.at;
        self.digits();
        let mut whole = true;
        let mut after = self.rest().chars();
        if after.next() == Some('.') && after.next().is_some_and(|own| own.is_ascii_digit()) {
            whole = false;
            self.at += 1;
            self.digits();
        }
        let rest = self.rest();
        if rest.starts_with(['e', 'E']) {
            let behind = rest[1..].strip_prefix(['+', '-']).unwrap_or(&rest[1..]);
            if behind.starts_with(|own: char| own.is_ascii_digit()) {
                whole = false;
                self.at = self.end - behind.len();
                self.digits();
            }
        }
        let letters = self.text[start..self.at].replace('_', "");
        let number_at = self.from(start);
        let bad = |why: &str| Err(Refusal::new("bad_number", number_at, why));
        let value: f64 = letters.parse().unwrap_or(f64::INFINITY);
        if !value.is_finite() {
            return bad("beyond all numbers");
        }

        let unit_start = self.at;
        let unit = self.name().to_string();
        if !unit.is_empty() {
            // a density has a stroke in its unit
            for whole_unit in ["g/cm3", "kg/m3"] {
                let ahead = &self.text[unit_start..self.end];
                let goes_on = |rest: &str| rest.starts_with(|own: char| own.is_alphanumeric());
                if ahead
                    .strip_prefix(whole_unit)
                    .is_some_and(|rest| !goes_on(rest))
                {
                    self.at = unit_start + whole_unit.len();
                }
            }
            let name = &self.text[unit_start..self.at];
            let Some(unit) = units::unit(name) else {
                return Err(Refusal::new(
                    "unknown_unit",
                    self.from(unit_start),
                    name.to_string(),
                ));
            };
            let size = unit.size_of(&letters);
            return if size.is_finite() {
                Ok(Word::Size(size, unit))
            } else {
                bad("beyond all sizes")
            };
        }
        if !whole {
            return Ok(Word::Number(value));
        }
        match letters.parse::<i64>() {
            Ok(value) if value <= MOST_WHOLE => Ok(Word::Whole(value)),
            _ => bad("no whole number is as large"),
        }
    }

    fn quoted(&mut self) -> Result<Word, Refusal> {
        let start = self.at;
        self.at += 1;
        let line_end = self.rest().find('\n').map_or(self.end, |own| self.at + own);
        let mut pieces = Vec::new();
        let mut letters = String::new();
        loop {
            let here = self.at;
            let next = self.text[here..line_end].chars().next();
            let Some(letter) = next else {
                return Err(Refusal::new("unclosed", self.from(start), "a text"));
            };
            self.at += letter.len_utf8();
            match letter {
                '"' => {
                    pieces.push(Piece::Letters(letters));
                    return Ok(Word::Text(pieces));
                }
                '\\' => {
                    let escaped = self.text[self.at..line_end].chars().next();
                    letters.push(match escaped {
                        Some('n') => '\n',
                        Some('t') => '\t',
                        Some(own @ ('"' | '\\' | '{' | '}')) => own,
                        _ => {
                            self.at += escaped.map_or(0, char::len_utf8);
                            return Err(Refusal::new(
                                "bad_text_literal",
                                self.from(here),
                                "an escape that means nothing",
                            ));
                        }
                    });
                    self.at += 1;
                }
                '}' => {
                    return Err(Refusal::new(
                        "bad_text_literal",
                        self.from(here),
                        "`}` without `{`",
                    ));
                }
                '{' => {
                    // the value ends at the brace that belongs to this one, and holds no text
                    let mut depth = 1;
                    let inside = self.text[self.at..line_end].char_indices();
                    let close = inside
                        .take_while(|(_, own)| *own != '"')
                        .find(|(_, own)| {
                            depth += match own {
                                '{' => 1,
                                '}' => -1,
                                _ => 0,
                            };
                            depth == 0
                        })
                        .map(|(at, _)| self.at + at);
                    let Some(close) = close else {
                        return Err(Refusal::new(
                            "unclosed",
                            self.from(here),
                            "a value in a text",
                        ));
                    };
                    let mut inner = Reader {
                        text: self.text,
                        at: self.at,
                        end: close,
                    };
                    pieces.push(Piece::Letters(std::mem::take(&mut letters)));
                    pieces.push(Piece::Value(inner.all()?));
                    self.at = close + 1;
                }
                other => letters.push(other),
            }
        }
    }
}
