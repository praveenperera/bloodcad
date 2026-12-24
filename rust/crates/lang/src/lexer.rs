//! Text to tokens. It never fails as a whole: a bad place gives a diagnostic and reading goes on behind it

use bloodcad_units::{NumberError, Unit, scan_number};

use crate::diagnostic::{Code, Diagnostic};
use crate::nearest::nearest;
use crate::source::Span;

/// What a token is
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// A name that starts with a small letter or `_`
    Name,
    /// A name that starts with a capital, so a type, a case, or a constant such as `X`
    BigName,
    /// A word of the language
    Word(Word),
    /// A whole number without a unit
    Whole(i64),
    /// A number with a unit, or one with a fraction. The unit has its row in the table
    Real(f64, Option<&'static Unit>),
    /// A number that has its diagnostic already
    Broken,
    /// A text in quotes. The parser reads what is inside
    Text,
    /// A sign
    Sign(Sign),
    /// Behind the last token
    End,
}

/// The words that no name can have
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Word {
    Let,
    Fn,
    Struct,
    Enum,
    Input,
    Match,
    If,
    Else,
    For,
    In,
    With,
    True,
    False,
    Return,
}

impl Word {
    /// Every word with its spelling
    pub const ALL: &'static [(&'static str, Self)] = &[
        ("let", Self::Let),
        ("fn", Self::Fn),
        ("struct", Self::Struct),
        ("enum", Self::Enum),
        ("input", Self::Input),
        ("match", Self::Match),
        ("if", Self::If),
        ("else", Self::Else),
        ("for", Self::For),
        ("in", Self::In),
        ("with", Self::With),
        ("true", Self::True),
        ("false", Self::False),
        ("return", Self::Return),
    ];
}

macro_rules! signs {
    ($($name:ident $text:literal)*) => {
        /// Everything that is neither a word nor a number
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Sign { $($name),* }

        impl Sign {
            /// As it is written
            pub fn text(self) -> &'static str {
                match self { $(Self::$name => $text),* }
            }

            // the longer ones stand first
            const ALL: &'static [Self] = &[$(Self::$name),*];
        }
    };
}

signs! {
    DotDotEquals "..=" ThreeDots "..." DotDot ".." Arrow "->" FatArrow "=>" Equals2 "==" NotEquals "!=" AtMost "<=" AtLeast ">="
    And "&&" Or "||" Colons "::" PlusEquals "+=" MinusEquals "-=" TimesEquals "*=" OverEquals "/="
    OpenRound "(" CloseRound ")" OpenCurly "{" CloseCurly "}" OpenSquare "[" CloseSquare "]"
    Comma "," Colon ":" Semicolon ";" Dot "." Equals "=" Plus "+" Minus "-" Star "*" Slash "/" Percent "%" Caret "^"
    Less "<" More ">" Not "!" Question "?" Bar "|" Ampersand "&"
}

/// One token
#[derive(Clone, Copy, Debug)]
pub struct Token {
    /// What it is
    pub kind: Kind,
    /// Where it stands
    pub span: Span,
    /// Whether it is the first one in its line
    pub starts_line: bool,
}

/// What a comment is for
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommentKind {
    /// `//`, for readers of the source
    Plain,
    /// `///`, the text of the item below
    Item,
    /// `//!`, what the file makes
    File,
}

/// A comment. The parser takes the texts of items from here, and the formatter keeps all of them
#[derive(Clone, Copy, Debug)]
pub struct Comment {
    /// What it is for
    pub kind: CommentKind,
    /// Where it stands, with its slashes
    pub span: Span,
}

/// All tokens, with [`Kind::End`] as the last one
#[derive(Debug)]
pub struct Lexed {
    /// In the order of the text
    pub tokens: Vec<Token>,
    /// In the order of the text
    pub comments: Vec<Comment>,
    /// What could not be read
    pub problems: Vec<Diagnostic>,
}

/// The largest whole number, up or down. Every one up to it is exact as a `Number` too
pub const MOST_INT: i64 = 1 << 53;

pub(crate) fn is_name_start(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}

pub(crate) fn is_name_part(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Reads all of a text. `offset` is where it starts in its source, for texts inside of texts
pub fn lex(text: &str, offset: usize) -> Lexed {
    let mut lexer = Lexer {
        text,
        offset,
        at: 0,
        starts_line: true,
        out: Lexed {
            tokens: Vec::with_capacity(text.len() / 4 + 1),
            comments: Vec::new(),
            problems: Vec::new(),
        },
    };
    lexer.run();
    lexer.out
}

struct Lexer<'a> {
    text: &'a str,
    offset: usize,
    at: usize,
    starts_line: bool,
    out: Lexed,
}

impl Lexer<'_> {
    fn rest(&self) -> &str {
        &self.text[self.at..]
    }

    fn span(&self, len: usize) -> Span {
        Span::new(self.offset + self.at, self.offset + self.at + len)
    }

    fn push(&mut self, kind: Kind, len: usize) {
        let span = self.span(len);
        self.out.tokens.push(Token {
            kind,
            span,
            starts_line: self.starts_line,
        });
        self.starts_line = false;
        self.at += len;
    }

    fn problem(
        &mut self,
        code: Code,
        len: usize,
        message: impl Into<String>,
        hint: impl Into<String>,
    ) {
        let problem = Diagnostic::new(code, self.span(len), message).hint(hint);
        self.out.problems.push(problem);
    }

    fn run(&mut self) {
        while let Some(c) = self.rest().chars().next() {
            match c {
                '\n' => {
                    self.starts_line = true;
                    self.at += 1;
                }
                c if c.is_whitespace() || c == '\u{feff}' => self.at += c.len_utf8(),
                '/' if self.rest().starts_with("//") => self.line_comment(),
                '/' if self.rest().starts_with("/*") => self.block_comment(),
                '"' => self.text_literal(),
                '0'..='9' => self.number(),
                c if is_name_start(c) => self.name(),
                _ => self.sign(c),
            }
        }
        self.push(Kind::End, 0);
    }

    fn line_comment(&mut self) {
        let rest = self.rest();
        let len = rest.find('\n').unwrap_or(rest.len());
        let kind = match rest.as_bytes() {
            [_, _, b'!', ..] => CommentKind::File,
            [_, _, b'/', b'/', ..] => CommentKind::Plain,
            [_, _, b'/', ..] => CommentKind::Item,
            _ => CommentKind::Plain,
        };
        let span = self.span(len);
        self.out.comments.push(Comment { kind, span });
        self.at += len;
    }

    fn block_comment(&mut self) {
        // the star of the start is not the one of the end, as in `/*/`
        let len = match self.rest()[2..].find("*/") {
            Some(end) => end + 4,
            None => {
                self.problem(
                    Code::Unclosed,
                    2,
                    "this comment has no end",
                    "close it with `*/`, or start each line with `//`",
                );
                self.rest().len()
            }
        };
        self.starts_line |= self.rest()[..len].contains('\n');
        let span = self.span(len);
        self.out.comments.push(Comment {
            kind: CommentKind::Plain,
            span,
        });
        self.at += len;
    }

    fn text_literal(&mut self) {
        let rest = self.rest();
        let mut escaped = false;
        let end = rest.char_indices().skip(1).find_map(|(at, c)| match c {
            '\n' => Some((at, false)),
            _ if escaped => {
                escaped = false;
                None
            }
            '\\' => {
                escaped = true;
                None
            }
            '"' => Some((at + 1, true)),
            _ => None,
        });
        let (len, closed) = end.unwrap_or((rest.len(), false));
        if !closed {
            self.problem(
                Code::Unclosed,
                len,
                "this text has no end in its line",
                "close it with `\"`. A line break inside of a text is `\\n`",
            );
        }
        self.push(Kind::Text, len);
    }

    fn number(&mut self) {
        let scanned = match scan_number(self.rest()) {
            Ok(scanned) => scanned,
            Err(error) => {
                let len = match error {
                    NumberError::TooLarge(len) => len,
                    NumberError::NoDigit => 1,
                };
                self.problem(
                    Code::BadNumber,
                    len,
                    "this number is too large",
                    "use a number below 1e308",
                );
                self.push(Kind::Broken, len);
                return;
            }
        };
        let behind = &self.rest()[scanned.len..];
        if let Some((unit, len)) = Unit::at_start(behind) {
            let len = scanned.len + len;
            if !unit.store(scanned.value).is_finite() {
                self.problem(
                    Code::BadNumber,
                    len,
                    "this number is too large",
                    "use a smaller one",
                );
                self.push(Kind::Broken, len);
                return;
            }
            self.push(Kind::Real(scanned.value, Some(unit)), len);
            return;
        }
        let word: usize = behind
            .chars()
            .take_while(|c| is_name_part(*c) || matches!(c, '°' | '²' | '³'))
            .map(char::len_utf8)
            .sum();
        if word > 0 {
            let written = behind[..word].to_string();
            self.at += scanned.len;
            self.unknown_unit(&written);
            self.at -= scanned.len;
            self.push(Kind::Broken, scanned.len + word);
            return;
        }
        if !scanned.whole {
            self.push(Kind::Real(scanned.value, None), scanned.len);
        } else if let Some(whole) = self.rest()[..scanned.len]
            .replace('_', "")
            .parse()
            .ok()
            .filter(|whole| *whole <= MOST_INT)
        {
            self.push(Kind::Whole(whole), scanned.len);
        } else {
            self.problem(
                Code::BadNumber,
                scanned.len,
                format!("a whole number goes up to {MOST_INT}"),
                "write it with a fraction, as in 1e20",
            );
            self.push(Kind::Broken, scanned.len);
        }
    }

    fn unknown_unit(&mut self, written: &str) {
        let spelled = match written.to_lowercase().as_str() {
            "°" | "degree" | "degrees" => Some("deg"),
            "millimeter" | "millimeters" | "millimetre" | "millimetres" => Some("mm"),
            "inch" | "inches" => Some("in"),
            "radians" => Some("rad"),
            "mm²" => Some("mm2"),
            "mm³" => Some("mm3"),
            _ => nearest(
                written,
                bloodcad_units::UNITS.iter().map(|unit| unit.symbol),
            ),
        };
        let hint = match spelled {
            Some(symbol) => format!("write `{symbol}`"),
            None => "units are mm, cm, m, in, deg, rad, turn, g, kg, s, N, MPa and more: `bloodcad explain unknown_unit`".to_string(),
        };
        self.problem(
            Code::UnknownUnit,
            written.len(),
            format!("there is no unit `{written}`"),
            hint,
        );
    }

    fn name(&mut self) {
        let len: usize = self
            .rest()
            .chars()
            .take_while(|c| is_name_part(*c))
            .map(char::len_utf8)
            .sum();
        let text = &self.rest()[..len];
        let kind = match Word::ALL.iter().find(|(own, _)| *own == text) {
            Some((_, word)) => Kind::Word(*word),
            None if text.starts_with(char::is_uppercase) => Kind::BigName,
            None => Kind::Name,
        };
        self.push(kind, len);
    }

    /// `'text'` as one mistake, so that its letters are no names
    fn single_quoted(&mut self) -> bool {
        let line = self.rest().lines().next().unwrap_or("");
        let Some(end) = line[1..].find('\'') else {
            return false;
        };
        let inner = line[1..=end].to_string();
        self.problem(
            Code::BadCharacter,
            end + 2,
            "a text stands in double quotes",
            format!("write \"{inner}\""),
        );
        self.push(Kind::Broken, end + 2);
        true
    }

    fn sign(&mut self, c: char) {
        if c == '\'' && self.single_quoted() {
            return;
        }
        if let Some(sign) = Sign::ALL
            .iter()
            .find(|sign| self.rest().starts_with(sign.text()))
        {
            self.push(Kind::Sign(*sign), sign.text().len());
            return;
        }
        let hint = match c {
            '\'' => "a text stands in double quotes, as in \"box\"",
            '#' => "a comment starts with `//`",
            '°' => "write `deg` right behind the number, as in 30deg",
            '×' => "write `*`",
            '−' | '–' => "write a plain `-`",
            '“' | '”' | '„' => "write plain quotes `\"`",
            _ => "leave it out",
        };
        let len = c.len_utf8();
        // a run of the same signs is one problem
        let run = self.rest().chars().take_while(|next| *next == c).count() * len;
        self.problem(
            Code::BadCharacter,
            run,
            format!("`{c}` has no meaning here"),
            hint,
        );
        self.at += run;
    }
}
