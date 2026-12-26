//! One look for all models: indents, spaces and blank lines. Where a line breaks stays with the author

use crate::diagnostic::{Diagnostic, Severity};
use crate::lexer::{Comment, Kind, Sign, Token, Word, lex};
use crate::parser::parse;
use crate::source::{Source, Span};
use crate::syntax::Item;

const INDENT: &str = "    ";

/// The text of a model in its usual look, or what keeps it from being read
pub fn format(source: &Source) -> Result<String, Vec<Diagnostic>> {
    let parsed = parse(source);
    if parsed
        .problems
        .iter()
        .any(|problem| problem.severity == Severity::Error)
    {
        return Err(parsed.problems);
    }
    let where_clauses: Vec<Span> = parsed
        .file
        .items
        .iter()
        .filter_map(|item| {
            if let Item::Refined(own) = item {
                Some(own.where_span)
            } else {
                None
            }
        })
        .collect();
    if parsed
        .file
        .items
        .iter()
        .any(|item| matches!(item, crate::syntax::Item::Test(_)))
    {
        let checked = crate::check_only(source);
        if checked.is_refused() {
            return Err(checked.problems);
        }
    }
    let lexed = lex(source.text(), 0);
    let mut writer = Writer {
        text: source.text(),
        out: String::new(),
        brackets: Vec::new(),
        last: None,
        before: None,
        code: None,
        generics: &parsed.generics,
        where_clauses: &where_clauses,
        range_signs: &parsed.range_signs,
    };
    writer.run(&lexed.tokens, &lexed.comments);
    Ok(writer.out)
}

/// A bracket that is open, with the indent of its line
struct Bracket {
    indent: usize,
    // whether it holds the types of a generic one
    generic: bool,
}

/// A token or a comment
#[derive(Clone, Copy)]
enum Piece {
    Token(Token),
    Comment(Comment),
}

impl Piece {
    fn span(self) -> Span {
        match self {
            Self::Token(token) => token.span,
            Self::Comment(comment) => comment.span,
        }
    }
}

struct Writer<'a> {
    text: &'a str,
    out: String,
    brackets: Vec<Bracket>,
    // the piece before, and the token before that one in its line
    last: Option<Piece>,
    before: Option<Token>,
    // the token before, whatever comments lie between
    code: Option<Kind>,
    generics: &'a [Span],
    where_clauses: &'a [Span],
    range_signs: &'a [Span],
}

impl Writer<'_> {
    fn run(&mut self, tokens: &[Token], comments: &[Comment]) {
        let mut comments = comments.iter().copied().peekable();
        let mut indent = 0;
        let mut breaks_next = false;
        for (at, token) in tokens.iter().enumerate() {
            while let Some(comment) =
                comments.next_if(|comment| comment.span.start < token.span.start)
            {
                // a comment stays in the line that it is about
                let line = self.new_line(Piece::Comment(comment), false);
                if line {
                    indent = match self.brackets.last() {
                        // a comment before a closing bracket belongs to what is inside
                        Some(open) if closes(token.kind) => open.indent + 1,
                        // and any other to the line below, as to the next call of a chain
                        _ => self.indent(token),
                    };
                    self.out.push_str(&INDENT.repeat(indent));
                } else {
                    self.out.push(' ');
                }
                self.comment(comment);
                self.last = Some(Piece::Comment(comment));
                self.before = None;
            }
            match token.kind {
                Kind::End => continue,
                // the next statement gets a line of its own, and the sign goes unless a `-` would then belong to the line above
                Kind::Sign(Sign::Semicolon) if !is_minus(tokens.get(at + 1)) => {
                    breaks_next = true;
                    continue;
                }
                _ => {}
            }
            let line = self.new_line(Piece::Token(*token), breaks_next);
            breaks_next = token.kind == Kind::Sign(Sign::Semicolon);
            if line {
                indent = self.indent(token);
                self.out.push_str(&INDENT.repeat(indent));
            } else if self.space_before(token) {
                self.out.push(' ');
            }
            self.token(token, indent);
        }
        if !self.out.is_empty() {
            self.out.push('\n');
        }
    }

    /// Ends the line if the author did, and keeps one blank line between things. Tells whether a new line starts
    fn new_line(&mut self, next: Piece, forced: bool) -> bool {
        let Some(last) = self.last else { return true };
        let between = &self.text[last.span().end as usize..next.span().start as usize];
        let breaks = between.matches('\n').count();
        if breaks == 0 && !forced {
            return false;
        }
        let opened = matches!(last, Piece::Token(token) if opens(token.kind));
        let closes = matches!(next, Piece::Token(token) if closes(token.kind));
        self.out.push('\n');
        if breaks > 1 && !opened && !closes {
            self.out.push('\n');
        }
        true
    }

    fn comment(&mut self, comment: Comment) {
        let text = self.text[comment.span.range()].trim_end();
        let slashes = text.len() - text.trim_start_matches('/').len();
        let (mark, rest) = match text.as_bytes().get(slashes) {
            Some(b'!') if slashes == 2 => text.split_at(3),
            _ if text.starts_with("//") => text.split_at(slashes),
            _ => (text, ""),
        };
        self.out.push_str(mark);
        if !rest.is_empty() && !rest.starts_with([' ', '\t']) {
            self.out.push(' ');
        }
        self.out.push_str(rest);
    }

    fn token(&mut self, token: &Token, indent: usize) {
        let text = &self.text[token.span.range()];
        // `::` and `.` are the same, and one of them is enough
        self.out
            .push_str(if token.kind == Kind::Sign(Sign::Colons) {
                "."
            } else {
                text
            });
        match token.kind {
            Kind::Sign(Sign::OpenRound | Sign::OpenCurly | Sign::OpenSquare) => {
                self.brackets.push(Bracket {
                    indent,
                    generic: false,
                })
            }
            Kind::Sign(Sign::Less) if self.is_generic(token) => self.brackets.push(Bracket {
                indent,
                generic: true,
            }),
            Kind::Sign(Sign::More) if self.in_generic() => _ = self.brackets.pop(),
            kind if closes(kind) => _ = self.brackets.pop(),
            _ => {}
        }
        self.before = self.last_token();
        self.last = Some(Piece::Token(*token));
        self.code = Some(token.kind);
    }

    fn last_token(&self) -> Option<Token> {
        match self.last {
            Some(Piece::Token(token)) => Some(token),
            _ => None,
        }
    }

    fn ends_value(&self, token: Token) -> bool {
        ends_value(token.kind) && self.where_clauses.binary_search(&token.span).is_err()
    }

    /// Whether `<` opens the types inside of another one, and compares nothing
    fn is_generic(&self, token: &Token) -> bool {
        self.generics.binary_search(&token.span).is_ok()
    }

    fn in_generic(&self) -> bool {
        self.brackets.last().is_some_and(|open| open.generic)
    }

    fn indent(&self, token: &Token) -> usize {
        let Some(open) = self.brackets.last() else {
            // only a rule has a comma without brackets around it, in front of its reason
            let comma = Kind::Sign(Sign::Comma);
            let in_rule = token.kind == comma
                || self.code == Some(comma)
                || self.code == Some(Kind::Word(Word::Require));
            return usize::from(in_rule || self.goes_on(token));
        };
        if closes(token.kind) {
            return open.indent;
        }
        open.indent + 1 + usize::from(self.goes_on(token))
    }

    /// Whether a line belongs to the one above
    fn goes_on(&self, token: &Token) -> bool {
        let behind = self.text[token.span.end as usize..].trim_start();
        let next = behind.chars().next();
        let sign = |kind: Kind| match kind {
            Kind::Sign(sign) => Some(sign),
            _ => None,
        };
        let starts = match sign(token.kind) {
            // `.Case` starts an arm or a value, and `.method` does not
            Some(Sign::Dot | Sign::Colons) => !next.is_some_and(char::is_uppercase),
            Some(own @ (Sign::Minus | Sign::Bar)) => {
                own == Sign::Bar || self.code.is_some_and(ends_value)
            }
            Some(own) => is_operator(own) || own == Sign::Arrow,
            None => {
                (matches!(token.kind, Kind::Word(Word::In | Word::With | Word::Else))
                    || self.where_clauses.binary_search(&token.span).is_ok())
                    && self.code != Some(Kind::Sign(Sign::CloseCurly))
            }
        };
        let left_open = self.code.and_then(sign).is_some_and(|last| {
            is_operator(last)
                || matches!(last, Sign::Equals | Sign::FatArrow | Sign::Arrow)
                || last == Sign::Minus
        });
        starts || left_open
    }

    /// Whether two tokens in one line stand apart
    fn space_before(&self, token: &Token) -> bool {
        let Some(Piece::Token(last)) = self.last else {
            return true;
        };
        let ends = self.ends_value(last);
        match (last.kind, token.kind) {
            (Kind::Sign(Sign::OpenCurly), Kind::Sign(Sign::CloseCurly)) => false,
            (Kind::Sign(Sign::OpenCurly), _) | (_, Kind::Sign(Sign::CloseCurly)) => true,
            (
                Kind::Sign(
                    Sign::OpenRound
                    | Sign::OpenSquare
                    | Sign::Dot
                    | Sign::Colons
                    | Sign::DotDot
                    | Sign::DotDotEquals
                    | Sign::Not,
                ),
                _,
            ) => false,
            (Kind::Sign(Sign::Caret), _) | (_, Kind::Sign(Sign::Caret)) => false,
            (
                _,
                Kind::Sign(
                    Sign::CloseRound
                    | Sign::CloseSquare
                    | Sign::Comma
                    | Sign::Semicolon
                    | Sign::Colon
                    | Sign::Question,
                ),
            ) => false,
            // `0..5`, and the rest of a pattern as in `.Hole(radius, ..)`
            (last, Kind::Sign(Sign::DotDot | Sign::DotDotEquals)) => {
                last == Kind::Sign(Sign::Comma)
            }
            // a sign before a value, as in `-x` and `-(a + b)`
            (Kind::Sign(Sign::Minus | Sign::Plus), _)
                if !self.before.is_some_and(|before| self.ends_value(before))
                    || self.range_signs.binary_search(&last.span).is_ok() =>
            {
                false
            }
            // `.Case` behind a word or an operator, and `x.field`
            (_, Kind::Sign(Sign::Dot | Sign::Colons)) => !ends,
            (_, Kind::Sign(Sign::OpenRound | Sign::OpenSquare)) => !ends,
            (Kind::Sign(Sign::Less), _) if self.in_generic() => false,
            (_, Kind::Sign(Sign::Less)) if self.is_generic(token) => false,
            (_, Kind::Sign(Sign::More)) if self.in_generic() => false,
            _ => true,
        }
    }
}

fn is_minus(token: Option<&Token>) -> bool {
    token.is_some_and(|token| token.kind == Kind::Sign(Sign::Minus))
}

fn opens(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Sign(Sign::OpenRound | Sign::OpenCurly | Sign::OpenSquare)
    )
}

fn closes(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Sign(Sign::CloseRound | Sign::CloseCurly | Sign::CloseSquare)
    )
}

/// Whether a token can be the last one of a value or a name
fn ends_value(kind: Kind) -> bool {
    match kind {
        Kind::Name
        | Kind::BigName
        | Kind::Whole(_)
        | Kind::Real(..)
        | Kind::Text
        | Kind::Broken
        | Kind::Word(Word::True | Word::False) => true,
        Kind::Sign(sign) => matches!(
            sign,
            Sign::CloseRound | Sign::CloseSquare | Sign::CloseCurly | Sign::Question
        ),
        _ => false,
    }
}

fn is_operator(sign: Sign) -> bool {
    matches!(
        sign,
        Sign::Plus
            | Sign::Star
            | Sign::Slash
            | Sign::Percent
            | Sign::And
            | Sign::Or
            | Sign::Equals2
            | Sign::NotEquals
            | Sign::AtMost
            | Sign::AtLeast
            | Sign::Less
            | Sign::More
    )
}
