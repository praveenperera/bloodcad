//! Tokens to the syntax tree
//!
//! A mistake costs the statement or the item that it stands in. Reading goes on behind it, so that one look finds all of them

mod model_tests;

use std::rc::Rc;

use feruscad_units::Unit;

use crate::diagnostic::{Code, Diagnostic};
use crate::lexer::{Comment, CommentKind, Kind, Lexed, Sign, Token, Word, lex};
use crate::source::{Source, Span};
use crate::syntax::{
    Argument, Arm, Binary, Binding, Block, Enum, Expr, ExprKind, Field, File, For, Function, Input,
    Item, Name, Pattern, PatternKind, PatternPart, Piece, Refined, Rule, Series, Statement, Struct,
    Target, TypeKind, TypeName, Unary,
};

/// More problems than this help nobody
const MOST_PROBLEMS: usize = 30;
/// Brackets inside of each other
const MOST_DEPTH: u32 = 80;
/// Steps from an expression down to its smallest part. A chain of calls counts each one
const MOST_HEIGHT: u32 = 400;

/// The tree of a text, and everything that is wrong with its form
pub struct Parsed {
    /// Without the pieces that could not be read
    pub file: File,
    /// In the order of the text
    pub problems: Vec<Diagnostic>,
    /// Where each `<` stands that opens the types inside of another one. All others compare
    pub generics: Vec<Span>,
    /// Unary signs after contextual words in test ranges, in source order
    pub range_signs: Vec<Span>,
}

/// Reads all of a source
pub fn parse(source: &Source) -> Parsed {
    let text = source.text();
    if text.len() > Source::MOST_BYTES {
        let message = format!(
            "the file has {} bytes, and {} is the most",
            text.len(),
            Source::MOST_BYTES
        );
        let problem = Diagnostic::new(Code::TooLong, Span::new(0, 0), message).hint(
            "split it into models of their own, or compute the points instead of listing them",
        );
        return Parsed {
            file: File::default(),
            problems: vec![problem],
            generics: Vec::new(),
            range_signs: Vec::new(),
        };
    }
    let Lexed {
        tokens,
        comments,
        problems,
    } = lex(text, 0);
    let mut parser = Parser {
        text,
        tokens: &tokens,
        comments: &comments,
        at: 0,
        depth: 0,
        in_brackets: false,
        problems,
        generics: Vec::new(),
        range_signs: Vec::new(),
    };
    let file = parser.file();
    let mut problems = parser.problems;
    problems.sort_by_key(|problem| problem.span);
    problems.truncate(MOST_PROBLEMS);
    Parsed {
        file,
        problems,
        generics: parser.generics,
        range_signs: parser.range_signs,
    }
}

/// The problem is told already
#[derive(Debug)]
struct Told;

type Read<T> = Result<T, Told>;

struct Parser<'a> {
    text: &'a str,
    tokens: &'a [Token],
    comments: &'a [Comment],
    at: usize,
    depth: u32,
    // inside of round or square brackets a line break has no meaning
    in_brackets: bool,
    problems: Vec<Diagnostic>,
    generics: Vec<Span>,
    range_signs: Vec<Span>,
}

/// Words that start a statement elsewhere, with what to write here
const FOREIGN: &[(&str, &str)] = &[
    (
        "while",
        "loops go over a range or a list: `for i in 0..10 { .. }`",
    ),
    (
        "loop",
        "loops go over a range or a list: `for i in 0..10 { .. }`",
    ),
    (
        "var",
        "write `let`. A value does not change after it is made",
    ),
    ("const", "write `let`"),
    (
        "mut",
        "leave it out. A value does not change after it is made",
    ),
    (
        "pub",
        "leave it out. Everything in a file is visible in all of it",
    ),
    (
        "function",
        "write `fn name(size: Length) -> Result<Solid> { .. }`",
    ),
    (
        "def",
        "write `fn name(size: Length) -> Result<Solid> { .. }`",
    ),
    (
        "func",
        "write `fn name(size: Length) -> Result<Solid> { .. }`",
    ),
    (
        "module",
        "write `fn name(size: Length) -> Result<Solid> { .. }`",
    ),
    ("use", "leave it out. All calls are there without it"),
    ("import", "leave it out. All calls are there without it"),
    ("from", "leave it out. All calls are there without it"),
    ("static", "write `let`"),
    ("interface", "write `struct Name { field: Type }`"),
    (
        "class",
        "write `struct Name { field: Type }`, and functions beside it",
    ),
    (
        "impl",
        "write the functions beside the type. `f(x)` and `x.f()` are the same call",
    ),
    ("switch", "write `match value { .Case => .., }`"),
    ("throw", "write `ensure(condition, \"reason\")?`"),
    ("param", "write `input name: Length = 5mm in 1mm..=10mm`"),
    (
        "model",
        "leave it out. The name of the file is the name of the model",
    ),
    ("try", "leave it out, and write `?` behind the call"),
    (
        "break",
        "leave elements out with `for x in list if condition { .. }`",
    ),
    (
        "continue",
        "leave elements out with `for x in list if condition { .. }`",
    ),
];

impl<'a> Parser<'a> {
    // tokens

    fn token(&self) -> Token {
        self.tokens[self.at.min(self.tokens.len() - 1)]
    }

    fn peek(&self, ahead: usize) -> Token {
        self.tokens[(self.at + ahead).min(self.tokens.len() - 1)]
    }

    fn slice(&self, span: Span) -> &'a str {
        self.text.get(span.range()).unwrap_or("")
    }

    fn previous(&self) -> Span {
        match self.at {
            0 => Span::default(),
            at => self.tokens[at - 1].span,
        }
    }

    fn bump(&mut self) -> Token {
        let token = self.token();
        self.at = (self.at + 1).min(self.tokens.len() - 1);
        token
    }

    fn is(&self, sign: Sign) -> bool {
        self.token().kind == Kind::Sign(sign)
    }

    fn is_word(&self, word: Word) -> bool {
        self.token().kind == Kind::Word(word)
    }

    fn eat(&mut self, sign: Sign) -> bool {
        let there = self.is(sign);
        if there {
            self.bump();
        }
        there
    }

    fn eat_word(&mut self, word: Word) -> bool {
        let there = self.is_word(word);
        if there {
            self.bump();
        }
        there
    }

    /// What stands at a token, for messages
    fn shown(&self, token: Token) -> String {
        match token.kind {
            Kind::End => "the end of the file".to_string(),
            Kind::Text => "a text".to_string(),
            _ => format!("`{}`", self.slice(token.span)),
        }
    }

    // problems

    fn tell(&mut self, problem: Diagnostic) -> Told {
        self.problems.push(problem);
        Told
    }

    fn expected(&mut self, what: &str) -> Told {
        self.expected_hint(what, None)
    }

    fn expected_hint(&mut self, what: &str, hint: Option<&str>) -> Told {
        let token = self.token();
        // a number that could not be read is told already
        if token.kind == Kind::Broken {
            return Told;
        }
        let found = self.shown(token);
        let mut problem = Diagnostic::new(
            Code::UnexpectedToken,
            token.span,
            format!("expected {what}, found {found}"),
        )
        .mismatch(what, found);
        problem.hint = hint.map(str::to_string);
        self.tell(problem)
    }

    fn foreign(&mut self, span: Span, message: impl Into<String>, hint: impl Into<String>) -> Told {
        self.tell(Diagnostic::new(Code::ForeignSyntax, span, message).hint(hint))
    }

    fn need(&mut self, sign: Sign, place: &str) -> Read<Span> {
        if self.is(sign) {
            return Ok(self.bump().span);
        }
        Err(self.expected(&format!("`{}` {place}", sign.text())))
    }

    /// The end of a bracket that was opened at `open`
    fn close(&mut self, sign: Sign, open: Span) -> Read<Span> {
        if self.is(sign) {
            return Ok(self.bump().span);
        }
        let token = self.token();
        if token.kind == Kind::Broken {
            return Err(Told);
        }
        let found = self.shown(token);
        let is_other_end = matches!(
            token.kind,
            Kind::Sign(Sign::CloseRound | Sign::CloseCurly | Sign::CloseSquare)
        );
        // what comes next cannot stand in a bracket, so the end is missing above it
        let begins = token.starts_line
            && matches!(
                token.kind,
                Kind::Word(
                    Word::Let
                        | Word::Fn
                        | Word::Struct
                        | Word::Enum
                        | Word::Input
                        | Word::Require
                        | Word::Return
                )
            );
        let problem = if token.kind == Kind::End || is_other_end || begins {
            let message = format!("`{}` has no `{}`", self.slice(open), sign.text());
            let problem = Diagnostic::new(Code::Unclosed, open, message)
                .hint(format!("write `{}` where it ends", sign.text()));
            if token.kind == Kind::End {
                problem
            } else {
                problem.note(token.span, "it has to end before this")
            }
        } else {
            Diagnostic::new(
                Code::UnexpectedToken,
                token.span,
                format!("expected `,` or `{}`, found {found}", sign.text()),
            )
            .note(open, "opened here")
        };
        Err(self.tell(problem.mismatch(format!("`{}`", sign.text()), found)))
    }

    /// Runs one level deeper, or refuses if that is too deep
    fn deeper<T>(&mut self, read: impl FnOnce(&mut Self) -> Read<T>) -> Read<T> {
        if self.depth >= MOST_DEPTH {
            let span = self.token().span;
            return Err(self.too_deep(span));
        }
        self.depth += 1;
        let result = read(self);
        self.depth -= 1;
        result
    }

    fn too_deep(&mut self, span: Span) -> Told {
        let problem = Diagnostic::new(
            Code::TooDeep,
            span,
            "this is nested too deep, or its chain of calls is too long",
        )
        .hint("give parts of it a name with `let`");
        self.tell(problem)
    }

    fn node(&mut self, kind: ExprKind, span: Span) -> Read<Expr> {
        let expr = Expr::new(kind, span);
        if expr.height() > MOST_HEIGHT {
            Err(self.too_deep(span))
        } else {
            Ok(expr)
        }
    }

    /// Runs with line breaks as they count inside of brackets, or outside of them
    fn bracketed<T>(
        &mut self,
        in_brackets: bool,
        read: impl FnOnce(&mut Self) -> Read<T>,
    ) -> Read<T> {
        let before = std::mem::replace(&mut self.in_brackets, in_brackets);
        let result = read(self);
        self.in_brackets = before;
        result
    }

    // going on after a mistake

    /// Letters before the first token of a line
    fn indent(&self, token: Token) -> usize {
        let start = token.span.start as usize;
        start - self.text[..start].rfind('\n').map_or(0, |at| at + 1)
    }

    /// Skips the rest of a statement that starts at `first`: to the next line that stands at most as far to the right and does not
    /// just close a bracket
    fn skip_statement(&mut self, first: usize) {
        if let Some(end) = self.block_end_in_line(first) {
            self.at = self.at.max(end);
            return;
        }
        // a statement in the middle of a line is as far to the right as its line
        let line = (0..=first)
            .rev()
            .find(|at| self.tokens[*at].starts_line)
            .unwrap_or(0);
        let indent = self.indent(self.tokens[line]);
        if self.at <= first {
            self.bump();
        }
        loop {
            let token = self.token();
            if token.kind == Kind::End {
                return;
            }
            let closes = matches!(
                token.kind,
                Kind::Sign(Sign::CloseRound | Sign::CloseCurly | Sign::CloseSquare)
            );
            let own = self.indent(token);
            if token.starts_line && (own < indent || own == indent && !closes) {
                return;
            }
            self.bump();
        }
    }

    /// The `}` in the line of a statement that ends the block around it
    fn block_end_in_line(&self, first: usize) -> Option<usize> {
        let mut open = 0_usize;
        for (at, token) in self.tokens.iter().enumerate().skip(first) {
            if at > first && token.starts_line {
                return None;
            }
            match token.kind {
                Kind::Sign(Sign::OpenCurly) => open += 1,
                Kind::Sign(Sign::CloseCurly) if open == 0 => return Some(at),
                Kind::Sign(Sign::CloseCurly) => open -= 1,
                _ => {}
            }
        }
        None
    }

    fn skip_item(&mut self, first: usize) {
        if self.at <= first {
            self.bump();
        }
        loop {
            let token = self.token();
            let starts = matches!(
                token.kind,
                Kind::Word(
                    Word::Let | Word::Fn | Word::Struct | Word::Enum | Word::Input | Word::Require,
                )
            ) || self.starts_type()
                || self.is_test();
            if token.kind == Kind::End || token.starts_line && starts && self.indent(token) == 0 {
                return;
            }
            self.bump();
        }
    }

    // items

    fn file(&mut self) -> File {
        let about = self
            .comments
            .iter()
            .filter(|comment| comment.kind == CommentKind::File);
        let about = about
            .map(|comment| self.slice(comment.span)[3..].trim())
            .collect::<Vec<_>>()
            .join(" ");
        let mut file = File {
            about,
            items: Vec::new(),
        };
        loop {
            while self.eat(Sign::Semicolon) {}
            if self.token().kind == Kind::End || self.problems.len() >= MOST_PROBLEMS {
                break;
            }
            let first = self.at;
            match self.item() {
                Ok(item) => file.items.push(item),
                Err(Told) => self.skip_item(first),
            }
        }
        file
    }

    /// The `///` lines before a token. A stray `;` between them is nothing, as `fmt` drops it
    fn doc(&self, token: Token) -> String {
        let before = self
            .comments
            .partition_point(|comment| comment.span.start < token.span.start);
        let item_before = self.tokens[..self.at]
            .iter()
            .rfind(|token| token.kind != Kind::Sign(Sign::Semicolon));
        let previous = item_before.map_or(0, |token| token.span.end);
        let lines = self.comments[..before]
            .iter()
            .rev()
            .take_while(|comment| comment.span.start >= previous);
        let mut lines: Vec<&str> = lines
            .filter(|comment| comment.kind == CommentKind::Item)
            .map(|comment| self.slice(comment.span)[3..].trim())
            .collect();
        lines.reverse();
        lines.join(" ")
    }

    fn item(&mut self) -> Read<Item> {
        let token = self.token();
        let doc = self.doc(token);
        match token.kind {
            Kind::Word(Word::Input) => self.input(doc).map(|input| Item::Input(Rc::new(input))),
            Kind::Word(Word::Require) => self.rule().map(|rule| Item::Require(Rc::new(rule))),
            Kind::Word(Word::Let) => {
                let (binding, read) = self.binding()?;
                read?;
                self.line_ends()?;
                Ok(Item::Let(Rc::new(binding)))
            }
            Kind::Word(Word::Fn) => self
                .function()
                .map(|function| Item::Function(Rc::new(function))),
            Kind::Word(Word::Struct) => {
                self.bump();
                let name = self.big_name("a name for the record")?;
                self.fields(name, false)
                    .map(|own| Item::Struct(Rc::new(own)))
            }
            Kind::Word(Word::Enum) => self.choice().map(|own| Item::Enum(Rc::new(own))),
            Kind::Name if self.starts_type() => {
                self.refined().map(|own| Item::Refined(Rc::new(own)))
            }
            Kind::Name if self.is_test() => self.model_test(doc).map(Item::Test),
            Kind::Name => Err(match self.foreign_word() {
                Some(told) => told,
                None => self.expected_hint(
                    "`input`, `require`, `let`, `fn`, `struct`, `enum`, `type` or `test`",
                    Some("steps stand inside of `fn build() -> Result<Design> { .. }`"),
                ),
            }),
            _ => Err(
                self.expected("`input`, `require`, `let`, `fn`, `struct`, `enum`, `type` or `test`")
            ),
        }
    }

    /// Tells about a word of another language at the start of a statement
    fn foreign_word(&mut self) -> Option<Told> {
        let token = self.token();
        let word = self.slice(token.span);
        let (_, hint) = FOREIGN.iter().find(|(own, _)| *own == word)?;
        // also a fine name for a value or a function
        let used_as_name = matches!(self.peek(1).kind, Kind::Sign(sign) if !matches!(sign, Sign::OpenCurly | Sign::OpenRound));
        // as the last value on its line it is a name, such as `to - from`
        let ends_line = !token.starts_line && self.peek(1).starts_line;
        if token.kind != Kind::Name
            || used_as_name
            || ends_line
            || self.peek(1).kind == Kind::End
            || self.peek(1).kind == Kind::Sign(Sign::OpenRound) && word != "while"
        {
            return None;
        }
        Some(self.foreign(token.span, format!("there is no `{word}` here"), *hint))
    }

    /// A literal before `^2` or `^3` with the unit that this means, such as `5mm2`
    fn unit_with_power(&self) -> Option<String> {
        let literal = self.slice(self.previous());
        let power = self.slice(self.peek(1).span);
        let is_length = literal.starts_with(|first: char| first.is_ascii_digit())
            && ["mm", "cm"].iter().any(|unit| literal.ends_with(unit));
        (is_length && matches!(power, "2" | "3")).then(|| format!("{literal}{power}"))
    }

    /// The name that takes the value which starts here, as in `let name = value`
    fn name_before_value(&self) -> Option<&'a str> {
        let [name, sign] = self.tokens.get(self.at.checked_sub(2)?..self.at)? else {
            return None;
        };
        let is_named = name.kind == Kind::Name && sign.kind == Kind::Sign(Sign::Equals);
        is_named.then(|| self.slice(name.span))
    }

    fn starts_type(&self) -> bool {
        self.token().kind == Kind::Name && self.slice(self.token().span) == "type"
    }

    fn refined(&mut self) -> Read<Refined> {
        self.bump();
        let name = self.big_name("a name for the type")?;
        self.need(Sign::Equals, "and the base type")?;
        let base = self.type_name()?;
        let clause = self.token();
        if clause.kind != Kind::Name || self.slice(clause.span) != "where" {
            return Err(self.expected_hint(
                "`where` and a condition",
                Some("write `type Wall = Length where value >= 0.8mm`"),
            ));
        }
        self.bump();
        let condition = self.expr()?;
        self.line_ends()?;
        Ok(Refined {
            name,
            base,
            where_span: clause.span,
            condition,
        })
    }

    fn input(&mut self, doc: String) -> Read<Input> {
        self.bump();
        let name = self.readable_name("a name for the size")?;
        if !self.is(Sign::Colon) {
            return Err(self.expected_hint(
                "`:` and a type",
                Some("write `input width: Length = 60mm in 20mm..=250mm`"),
            ));
        }
        self.bump();
        let ty = self.type_name()?;
        if !self.is(Sign::Equals) {
            return Err(self.expected_hint(
                "`=` and a default",
                Some("write `input width: Length = 60mm in 20mm..=250mm`"),
            ));
        }
        self.bump();
        let default = self.expr()?;
        let mut range = None;
        if self.eat_word(Word::In) {
            let low = self.expr()?;
            let sign = self.token();
            match sign.kind {
                Kind::Sign(Sign::DotDotEquals) => {
                    self.bump();
                }
                Kind::Sign(Sign::DotDot | Sign::ThreeDots) => {
                    self.bump();
                    self.foreign(
                        sign.span,
                        "the range of an input holds both ends",
                        "write `..=`",
                    );
                }
                _ => {
                    return Err(self.expected_hint(
                        "`..=` and the largest value",
                        Some("write `in 20mm..=250mm`"),
                    ));
                }
            }
            range = Some((low, self.expr()?));
        }
        self.line_ends()?;
        Ok(Input {
            doc,
            name,
            ty,
            default,
            range,
        })
    }

    fn rule(&mut self) -> Read<Rule> {
        self.bump();
        let condition = self.expr()?;
        if let ExprKind::Tuple(_) = condition.kind {
            return Err(self.foreign(
                condition.span,
                "a rule is no call, so its condition and its reason stand in no brackets",
                "write `require diameter > 2 * wall, \"the walls leave no hole\"`",
            ));
        }
        let mut reason = None;
        if self.eat(Sign::Comma) {
            let token = self.token();
            if token.kind != Kind::Text {
                return Err(self.expected_hint(
                    "a text with the reason",
                    Some("write `require diameter > 2 * wall, \"the walls leave no hole\"`"),
                ));
            }
            self.bump();
            let pieces = self.text_pieces(token.span)?;
            reason = Some(self.plain_letters(
                pieces,
                token.span,
                "the reason of a rule has no values inside of its text",
                "leave them out. Whoever breaks the rule sees the sizes beside it",
            )?);
        }
        self.line_ends()?;
        Ok(Rule { condition, reason })
    }

    /// The letters of a text that cannot have values inside
    fn plain_letters(
        &mut self,
        pieces: Vec<Piece>,
        span: Span,
        message: &str,
        hint: &str,
    ) -> Read<String> {
        let letters = pieces.into_iter().map(|piece| match piece {
            Piece::Letters(letters) => Some(letters),
            Piece::Value(_) => None,
        });
        match letters.collect() {
            Some(letters) => Ok(letters),
            None => Err(self.tell(Diagnostic::new(Code::BadTextLiteral, span, message).hint(hint))),
        }
    }

    fn function(&mut self) -> Read<Function> {
        self.bump();
        let name = self.readable_name("a name for the function")?;
        if self.is(Sign::Less) {
            let span = self.token().span;
            return Err(self.foreign(
                span,
                "a function has no type parameters",
                "write the types that it takes",
            ));
        }
        let open = self.need(Sign::OpenRound, "and the parameters")?;
        let mut parameters = Vec::new();
        self.bracketed(true, |own| {
            while !own.is(Sign::CloseRound) {
                parameters.push(own.field("parameter")?);
                if !own.eat(Sign::Comma) {
                    break;
                }
            }
            own.close(Sign::CloseRound, open)
        })?;
        let mut result = None;
        if self.eat(Sign::Arrow) {
            result = Some(self.type_name()?);
        } else {
            let place = self.previous().after();
            self.tell(
                Diagnostic::new(Code::UnexpectedToken, place, format!("`{}` does not say what it gives", name.text))
                    .mismatch("`->` and a type", "nothing")
                    .hint("write `-> Result<Solid>` if a step in it can fail, or `-> Length` for a plain value"),
            );
        }
        if !self.is(Sign::OpenCurly) {
            return Err(self.expected("`{` and the body"));
        }
        let body = self.bracketed(false, Self::block)?;
        Ok(Function {
            name,
            parameters,
            result,
            body,
        })
    }

    fn field(&mut self, what: &str) -> Read<Field> {
        let name = self.name(&format!("the name of a {what}"))?;
        if !self.eat(Sign::Colon) {
            return Err(self.expected_hint("`:` and a type", Some("write `width: Length`")));
        }
        Ok(Field {
            name,
            ty: self.type_name()?,
        })
    }

    /// The fields of a record or a case, in round or curly brackets
    fn fields(&mut self, name: Name, is_case: bool) -> Read<Struct> {
        let open = self.token();
        let close = match open.kind {
            Kind::Sign(Sign::OpenCurly) => Sign::CloseCurly,
            Kind::Sign(Sign::OpenRound) => Sign::CloseRound,
            _ if is_case => {
                return Ok(Struct {
                    name,
                    fields: Vec::new(),
                });
            }
            _ => return Err(self.expected("`{` and the fields")),
        };
        self.bump();
        let mut fields = Vec::new();
        while !self.is(close) {
            if is_case
                && self.token().kind == Kind::BigName
                && self.peek(1).kind != Kind::Sign(Sign::Colon)
                && fields.is_empty()
            {
                // `Bore(Length)` holds one value without a name
                let span = self.token().span;
                fields.push(Field {
                    name: Name {
                        text: "value".into(),
                        span,
                    },
                    ty: self.type_name()?,
                });
                if !self.is(close) {
                    return Err(self.expected_hint(&format!("`{}`", close.text()), Some("give the values of a case names: `Bore(radius: Length, depth: Length)`")));
                }
                break;
            }
            let token = self.token();
            self.readable("the name of a field")?;
            let field = self.field("field")?;
            if token.kind == Kind::BigName {
                let small = field.name.text.to_lowercase();
                let problem = Diagnostic::new(
                    Code::CapitalLetter,
                    token.span,
                    format!(
                        "`{}` has to start with a small letter, as a capital behind a dot is a case",
                        field.name.text
                    ),
                );
                self.tell(problem.hint(format!("write `{small}`")));
            }
            fields.push(field);
            if !self.eat(Sign::Comma) && !self.eat(Sign::Semicolon) && !self.token().starts_line {
                break;
            }
        }
        self.close(close, open.span)?;
        Ok(Struct { name, fields })
    }

    fn choice(&mut self) -> Read<Enum> {
        self.bump();
        let name = self.big_name("a name for the choice")?;
        let open = self.need(Sign::OpenCurly, "and the cases")?;
        let mut cases = Vec::new();
        while !self.is(Sign::CloseCurly) {
            // `case Raised` and `.Raised` are how others write it
            self.eat(Sign::Dot);
            let case = self.big_name("a case")?;
            cases.push(self.fields(case, true)?);
            if !self.eat(Sign::Comma) && !self.token().starts_line {
                break;
            }
        }
        self.close(Sign::CloseCurly, open)?;
        Ok(Enum { name, cases })
    }

    fn name(&mut self, what: &str) -> Read<Name> {
        let token = self.token();
        match token.kind {
            // a constant may be in capitals
            Kind::Name | Kind::BigName => {
                self.bump();
                Ok(Name {
                    text: self.slice(token.span).into(),
                    span: token.span,
                })
            }
            Kind::Word(_) => {
                let word = self.slice(token.span);
                Err(self.tell(
                    Diagnostic::new(
                        Code::UnexpectedToken,
                        token.span,
                        format!("`{word}` is a word of the language"),
                    )
                    .mismatch(what, format!("`{word}`"))
                    .hint(format!("choose another name, such as `{word}_size`")),
                ))
            }
            _ => Err(self.expected(what)),
        }
    }

    /// The name of something that nothing else can stand for, so `_` alone is none
    fn readable_name(&mut self, what: &str) -> Read<Name> {
        self.readable(what)?;
        self.name(what)
    }

    /// Refuses `_` where a name has to follow that other lines can write
    fn readable(&mut self, what: &str) -> Read<()> {
        let token = self.token();
        if token.kind != Kind::Name || self.slice(token.span) != "_" {
            return Ok(());
        }
        let problem = Diagnostic::new(Code::UnexpectedToken, token.span, "`_` is no name")
            .mismatch(what, "`_`");
        Err(self.tell(problem.hint("give it a name that other lines can write")))
    }

    fn big_name(&mut self, what: &str) -> Read<Name> {
        let token = self.token();
        let name = self.name(what)?;
        if token.kind == Kind::Name {
            let mut letters = name.text.chars();
            let first = letters
                .next()
                .map(|c| c.to_uppercase().to_string())
                .unwrap_or_default();
            let hint = format!("write `{first}{}`", letters.as_str());
            let problem = Diagnostic::new(
                Code::CapitalLetter,
                name.span,
                format!(
                    "`{}` has to start with a capital letter, as types and cases do",
                    name.text
                ),
            );
            self.tell(problem.hint(hint));
        }
        Ok(name)
    }

    // types

    fn type_name(&mut self) -> Read<TypeName> {
        self.deeper(|own| {
            let mut left = own.type_factor()?;
            // a chain of factors is as deep as it is long
            for _ in 0..16 {
                let product = own.is(Sign::Star);
                if !product && !own.is(Sign::Slash) {
                    return Ok(left);
                }
                own.bump();
                let right = own.type_factor()?;
                let span = left.span.to(right.span);
                let (left_part, right_part) = (Box::new(left), Box::new(right));
                let kind = if product {
                    TypeKind::Product(left_part, right_part)
                } else {
                    TypeKind::Quotient(left_part, right_part)
                };
                left = TypeName { kind, span };
            }
            Err(own.too_deep(left.span))
        })
    }

    fn type_factor(&mut self) -> Read<TypeName> {
        let token = self.token();
        let mut ty = match token.kind {
            Kind::Name | Kind::BigName => {
                self.bump();
                let name = Name {
                    text: self.slice(token.span).into(),
                    span: token.span,
                };
                let mut parts = Vec::new();
                if self.is(Sign::Less) {
                    let open = self.bump().span;
                    self.generics.push(open);
                    while !self.is(Sign::More) {
                        parts.push(self.type_name()?);
                        if !self.eat(Sign::Comma) {
                            break;
                        }
                    }
                    self.close(Sign::More, open)?;
                }
                TypeName {
                    kind: TypeKind::Named(name, parts),
                    span: token.span.to(self.previous()),
                }
            }
            Kind::Sign(Sign::OpenRound) => {
                self.bump();
                let mut parts = Vec::new();
                while !self.is(Sign::CloseRound) {
                    parts.push(self.type_name()?);
                    if !self.eat(Sign::Comma) {
                        break;
                    }
                }
                let end = self.close(Sign::CloseRound, token.span)?;
                let span = token.span.to(end);
                match <[TypeName; 1]>::try_from(parts) {
                    Ok([only]) => only,
                    Err(parts) => TypeName {
                        kind: TypeKind::Tuple(parts),
                        span,
                    },
                }
            }
            Kind::Sign(Sign::OpenSquare) => {
                self.bump();
                let part = self.type_name()?;
                let shown = self.slice(part.span);
                let hint = format!("write `List<{shown}>`");
                self.foreign(token.span, "a list has a name as a type", hint);
                self.eat(Sign::CloseSquare);
                TypeName {
                    kind: TypeKind::Broken,
                    span: token.span,
                }
            }
            _ => return Err(self.expected("a type")),
        };
        if self.is(Sign::Caret) {
            self.bump();
            let minus = self.eat(Sign::Minus);
            let token = self.token();
            let power = match token.kind {
                Kind::Whole(power) if power <= 12 => power as i8,
                _ => return Err(self.expected("a whole power, as in `Length^4`")),
            };
            self.bump();
            let span = ty.span.to(token.span);
            ty = TypeName {
                kind: TypeKind::Power(Box::new(ty), if minus { -power } else { power }),
                span,
            };
        }
        if self.is(Sign::OpenSquare) && self.peek(1).kind == Kind::Sign(Sign::CloseSquare) {
            let span = self.token().span;
            let hint = format!("write `List<{}>`", self.slice(ty.span));
            self.bump();
            self.bump();
            self.foreign(span, "a list has a name as a type", hint);
            return Ok(TypeName {
                kind: TypeKind::Broken,
                span,
            });
        }
        if self.is(Sign::Question) {
            let span = self.token().span;
            let hint = format!("write `Option<{}>`", self.slice(ty.span));
            self.bump();
            self.foreign(span, "a type that may be missing has a name", hint);
            return Ok(TypeName {
                kind: TypeKind::Broken,
                span,
            });
        }
        Ok(ty)
    }

    // blocks and statements

    fn block(&mut self) -> Read<Block> {
        self.deeper(|own| own.bracketed(false, Self::block_inside))
    }

    fn block_inside(&mut self) -> Read<Block> {
        let open = self.need(Sign::OpenCurly, "and a block")?;
        let (mut statements, mut result) = (Vec::new(), None);
        let mut failed = false;
        while !self.is(Sign::CloseCurly)
            && self.token().kind != Kind::End
            && self.problems.len() < MOST_PROBLEMS
        {
            // a function in the first column belongs to the file
            let token = self.token();
            let is_item = matches!(
                token.kind,
                Kind::Word(Word::Fn | Word::Struct | Word::Enum | Word::Input | Word::Require)
            ) || self.starts_type()
                && self.peek(1).kind == Kind::BigName
                && !self.peek(1).starts_line;
            if token.starts_line && is_item && self.indent(token) == 0 {
                break;
            }
            // an earlier result was only a step after all
            if let Some(value) = result.take() {
                statements.push(Statement::Do(value));
            }
            let first = self.at;
            let read = if self.is_word(Word::Let) {
                self.binding().and_then(|(binding, read)| {
                    statements.push(Statement::Let(binding));
                    read
                })
            } else {
                self.expr().map(|value| result = Some(value))
            };
            if read.and_then(|()| self.line_ends()).is_err() {
                failed = true;
                // half of a statement is no value
                result = None;
                self.skip_statement(first);
                // items in the first column mean that the rest of the block is lost
                let token = self.token();
                if token.starts_line && self.indent(token) == 0 && !self.is(Sign::CloseCurly) {
                    return Err(Told);
                }
            }
        }
        if failed && !self.is(Sign::CloseCurly) {
            return Err(Told);
        }
        let end = self.close(Sign::CloseCurly, open)?;
        if failed && result.is_none() {
            // the missing value of the block is not one more problem
            result = Some(Expr::new(ExprKind::Broken, end));
        }
        Ok(Block {
            statements,
            result: result.map(Box::new),
            span: open.to(end),
        })
    }

    /// A statement ends with its line, a semicolon or its block
    fn line_ends(&mut self) -> Read<()> {
        let token = self.token();
        match token.kind {
            Kind::Sign(Sign::Semicolon) => {
                while self.eat(Sign::Semicolon) {}
                Ok(())
            }
            Kind::End | Kind::Sign(Sign::CloseCurly) => Ok(()),
            Kind::Sign(Sign::Equals | Sign::PlusEquals | Sign::MinusEquals | Sign::TimesEquals | Sign::OverEquals) => Err(self.foreign(
                token.span,
                "a value does not change after it is made",
                "give the new value a name with `let`, which may be the same one. A loop hands a value on: `for x in list with sum = 0mm { sum + x }`",
            )),
            Kind::Name if self.slice(token.span) == "as" => Err(self.foreign(
                token.span,
                "there is no `as`",
                "a whole number fits wherever a number does, and `.floor()`, `.round()` or `.ceil()` makes a whole one",
            )),
            Kind::Sign(Sign::DotDot | Sign::DotDotEquals | Sign::ThreeDots) => {
                Err(self.tell(Diagnostic::new(Code::UnexpectedToken, token.span, "a range stands only behind `in`").hint("write `for i in 0..10 { .. }`")))
            }
            _ if token.starts_line => Ok(()),
            _ => Err(self.expected("the end of the line")),
        }
    }

    /// A value that cannot be read still leaves its name, so that what uses the name has nothing to add
    fn binding(&mut self) -> Read<(Binding, Read<()>)> {
        self.bump();
        let mutable = self.token();
        if mutable.kind == Kind::Name
            && self.slice(mutable.span) == "mut"
            && matches!(
                self.peek(1).kind,
                Kind::Name | Kind::BigName | Kind::Sign(Sign::OpenRound)
            )
        {
            self.bump();
            self.foreign(
                mutable.span,
                "a value does not change after it is made",
                "leave `mut` out. A later `let` may use the name again, and a loop hands a value on: `for x in list with sum = 0mm { sum + x }`",
            );
        }
        let target = self.target()?;
        let ty = if self.eat(Sign::Colon) {
            Some(self.type_name()?)
        } else {
            None
        };
        self.need(Sign::Equals, "and a value")?;
        let start = self.token().span;
        let read = self.expr().and_then(|value| {
            // `let double = x => x * 2`
            if !self.is(Sign::FatArrow) {
                return Ok(value);
            }
            let hint = match &target {
                Target::Name(name) => outer_function(&name.text),
                Target::Parts(..) => outer_function("double"),
            };
            Err(self.foreign(self.token().span, "there are no closures", hint))
        });
        let (value, read) = match read {
            Ok(value) => (value, Ok(())),
            Err(told) => (Expr::new(ExprKind::Broken, start), Err(told)),
        };
        Ok((Binding { target, ty, value }, read))
    }

    fn target(&mut self) -> Read<Target> {
        if !self.is(Sign::OpenRound) {
            return self.name("a name").map(Target::Name);
        }
        let open = self.bump().span;
        let mut names = Vec::new();
        while !self.is(Sign::CloseRound) {
            names.push(self.name("a name")?);
            if !self.eat(Sign::Comma) {
                break;
            }
        }
        let end = self.close(Sign::CloseRound, open)?;
        Ok(Target::Parts(names, open.to(end)))
    }

    // expressions

    fn expr(&mut self) -> Read<Expr> {
        self.deeper(|own| own.binary(0))
    }

    fn operator(&self) -> Option<(Binary, u8)> {
        let Kind::Sign(sign) = self.token().kind else {
            return None;
        };
        Some(match sign {
            Sign::Or => (Binary::Or, 1),
            Sign::And => (Binary::And, 2),
            Sign::Equals2 => (Binary::Equal, 3),
            Sign::NotEquals => (Binary::NotEqual, 3),
            Sign::Less => (Binary::Less, 3),
            Sign::AtMost => (Binary::AtMost, 3),
            Sign::More => (Binary::More, 3),
            Sign::AtLeast => (Binary::AtLeast, 3),
            Sign::Plus => (Binary::Add, 4),
            Sign::Minus => (Binary::Subtract, 4),
            Sign::Star => (Binary::Multiply, 5),
            Sign::Slash => (Binary::Divide, 5),
            Sign::Percent => (Binary::Remainder, 5),
            _ => return None,
        })
    }

    /// Everything that binds stronger than `least`
    fn binary(&mut self, least: u8) -> Read<Expr> {
        let mut left = self.unary()?;
        loop {
            let token = self.token();
            if token.kind == Kind::Sign(Sign::Caret) {
                let hint = match self.unit_with_power() {
                    Some(literal) => format!("write `{literal}`"),
                    None => {
                        "write `x.squared()`, `x.cubed()`, or `x.pow(n)` for a plain number".into()
                    }
                };
                return Err(self.foreign(token.span, "there is no `^` between values", hint));
            }
            if token.kind == Kind::Sign(Sign::Star) && self.peek(1).kind == Kind::Sign(Sign::Star) {
                return Err(self.foreign(
                    token.span,
                    "there is no `**`",
                    "write `x.squared()`, `x.cubed()`, or `x.pow(n)` for a plain number",
                ));
            }
            if token.kind == Kind::Name
                && !token.starts_line
                && matches!(self.slice(token.span), "and" | "or")
            {
                let sign = if self.slice(token.span) == "and" {
                    "&&"
                } else {
                    "||"
                };
                return Err(self.foreign(
                    token.span,
                    format!("there is no `{}`", self.slice(token.span)),
                    format!("write `{sign}`"),
                ));
            }
            let Some((operator, strength)) = self.operator() else {
                return Ok(left);
            };
            if strength <= least {
                return Ok(left);
            }
            if operator == Binary::Subtract && token.starts_line && !self.in_brackets {
                return Err(self.tell(
                    Diagnostic::new(Code::UnexpectedToken, token.span, "a line cannot start with `-`, as it could belong to the line above or stand for itself")
                        .hint("put the `-` at the end of the line above, or round brackets around the whole value"),
                ));
            }
            self.bump();
            let right = self.deeper(|own| own.binary(strength))?;
            let compares = strength == 3;
            let span = left.span.to(right.span);
            left = self.node(
                ExprKind::Binary {
                    operator,
                    sign: token.span,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                span,
            )?;
            if compares && self.operator().is_some_and(|(_, next)| next == 3) {
                let span = self.token().span;
                return Err(self.foreign(
                    span,
                    "comparisons do not chain",
                    "write `a < b && b < c`",
                ));
            }
        }
    }

    fn unary(&mut self) -> Read<Expr> {
        let token = self.token();
        let operator = match token.kind {
            Kind::Sign(Sign::Minus) => Unary::Minus,
            Kind::Sign(Sign::Not) => Unary::Not,
            Kind::Sign(Sign::Ampersand) => {
                return Err(self.foreign(token.span, "there are no references", "leave `&` out"));
            }
            Kind::Name
                if self.slice(token.span) == "not"
                    && !matches!(self.peek(1).kind, Kind::Sign(_)) =>
            {
                return Err(self.foreign(token.span, "there is no `not`", "write `!`"));
            }
            _ => return self.postfix(),
        };
        self.bump();
        let value = self.deeper(Self::unary)?;
        let span = token.span.to(value.span);
        self.node(ExprKind::Unary(operator, Box::new(value)), span)
    }

    fn postfix(&mut self) -> Read<Expr> {
        let mut value = self.primary()?;
        loop {
            let token = self.token();
            let Kind::Sign(sign) = token.kind else {
                return Ok(value);
            };
            match sign {
                Sign::Dot | Sign::Colons => {
                    // a case in the next line starts an arm of its own, and one before `=>` was meant to
                    if self.peek(1).kind == Kind::BigName
                        && (token.starts_line || self.starts_arm())
                    {
                        return Ok(value);
                    }
                    self.bump();
                    value = self.member(value)?;
                }
                Sign::Question => {
                    self.bump();
                    let next = self.token();
                    let starts_value = matches!(
                        next.kind,
                        Kind::Name | Kind::BigName | Kind::Whole(_) | Kind::Real(..) | Kind::Text
                    );
                    if starts_value && !next.starts_line && self.slice(next.span) != "as" {
                        return Err(self.foreign(
                            token.span,
                            "there is no `a ? b : c`",
                            "write `if a { b } else { c }`",
                        ));
                    }
                    let span = value.span.to(token.span);
                    value = self.node(
                        ExprKind::Try {
                            value: Box::new(value),
                            sign: token.span,
                        },
                        span,
                    )?;
                }
                Sign::OpenSquare if !token.starts_line => {
                    self.bump();
                    let index = self.bracketed(true, Self::expr)?;
                    let end = self.close(Sign::CloseSquare, token.span)?;
                    let span = value.span.to(end);
                    value = self.node(
                        ExprKind::Index {
                            target: Box::new(value),
                            index: Box::new(index),
                        },
                        span,
                    )?;
                }
                Sign::OpenRound if !token.starts_line => {
                    return Err(self.tell(
                        Diagnostic::new(
                            Code::UnexpectedToken,
                            token.span,
                            "only a function can be called",
                        )
                        .hint("call it by its name, as in `f(x)` or `x.f()`"),
                    ));
                }
                _ => return Ok(value),
            }
        }
    }

    /// Whether the case behind this dot, with what it holds, is followed by `=>` or `|`
    fn starts_arm(&self) -> bool {
        let mut open = 0_usize;
        for token in &self.tokens[(self.at + 2).min(self.tokens.len())..] {
            match token.kind {
                Kind::Sign(Sign::OpenRound | Sign::OpenCurly | Sign::OpenSquare) => open += 1,
                Kind::Sign(Sign::CloseRound | Sign::CloseCurly | Sign::CloseSquare) => {
                    if open == 0 {
                        return false;
                    }
                    open -= 1;
                }
                Kind::Sign(Sign::FatArrow | Sign::Bar) if open == 0 => return true,
                _ if open == 0 => return false,
                _ => {}
            }
        }
        false
    }

    /// What follows a dot
    fn member(&mut self, target: Expr) -> Read<Expr> {
        let token = self.token();
        match token.kind {
            Kind::BigName => {
                if let ExprKind::Name(ty) = &target.kind {
                    return self.case(Some(ty.clone()), target.span);
                }
                Err(self.expected("a field or a method"))
            }
            Kind::Whole(_) | Kind::Real(..) => Err(self.foreign(
                token.span,
                "parts of a tuple have no numbers",
                "give them names: `let (a, b) = value`. A point has `.x`, `.y` and `.z`",
            )),
            _ => {
                let name = self.name("a field or a method")?;
                if self.is(Sign::OpenRound) && !self.token().starts_line {
                    let arguments = self.arguments()?;
                    let span = target.span.to(self.previous());
                    return self.node(
                        ExprKind::Method {
                            target: Box::new(target),
                            name,
                            arguments,
                        },
                        span,
                    );
                }
                let span = target.span.to(name.span);
                self.node(
                    ExprKind::Field {
                        target: Box::new(target),
                        name,
                    },
                    span,
                )
            }
        }
    }

    /// A case behind its dot
    fn case(&mut self, ty: Option<Name>, start: Span) -> Read<Expr> {
        let case = self.name("a case")?;
        let arguments =
            if self.is(Sign::OpenRound) && !self.token().starts_line || self.braces_with_fields() {
                self.arguments()?
            } else {
                Vec::new()
            };
        let span = start.to(self.previous());
        self.node(
            ExprKind::Case {
                ty,
                case,
                arguments,
            },
            span,
        )
    }

    /// `{ name: ` behind the name of a type, as records are written in Rust
    fn braces_with_fields(&self) -> bool {
        self.is(Sign::OpenCurly)
            && matches!(self.peek(1).kind, Kind::Name)
            && self.peek(2).kind == Kind::Sign(Sign::Colon)
    }

    fn arguments(&mut self) -> Read<Vec<Argument>> {
        let open = self.bump();
        let close = if open.kind == Kind::Sign(Sign::OpenCurly) {
            Sign::CloseCurly
        } else {
            Sign::CloseRound
        };
        let mut all = Vec::new();
        self.bracketed(true, |own| {
            while !own.is(close) {
                let named = matches!(own.token().kind, Kind::Name | Kind::BigName | Kind::Word(_));
                let mut name = None;
                match own.peek(1).kind {
                    Kind::Sign(Sign::Colon) if named => {
                        let token = own.bump();
                        name = Some(Name {
                            text: own.slice(token.span).into(),
                            span: token.span,
                        });
                        own.bump();
                    }
                    Kind::Sign(Sign::Equals) if named => {
                        let token = own.bump();
                        let sign = own.bump();
                        let written = own.slice(token.span);
                        own.foreign(
                            sign.span,
                            "a named argument has a colon",
                            format!("write `{written}: ..`"),
                        );
                        name = Some(Name {
                            text: written.into(),
                            span: token.span,
                        });
                    }
                    _ => {}
                }
                all.push(Argument {
                    name,
                    value: own.expr()?,
                });
                if !own.eat(Sign::Comma) {
                    break;
                }
            }
            own.close(close, open.span)
        })?;
        Ok(all)
    }

    fn primary(&mut self) -> Read<Expr> {
        let token = self.token();
        let kind = match token.kind {
            Kind::Real(quantity) => {
                self.bump();
                self.loose_unit(token)?;
                ExprKind::Real(quantity)
            }
            Kind::Whole(count) => {
                self.bump();
                self.loose_unit(token)?;
                ExprKind::Whole(count)
            }
            Kind::Broken => {
                self.bump();
                ExprKind::Broken
            }
            Kind::Word(Word::True | Word::False) => {
                self.bump();
                ExprKind::Bool(token.kind == Kind::Word(Word::True))
            }
            Kind::Text => {
                self.bump();
                ExprKind::Text(self.text_pieces(token.span)?)
            }
            Kind::Name => {
                if let Some(told) = self.foreign_word() {
                    return Err(told);
                }
                self.bump();
                return self.named(token);
            }
            Kind::BigName => {
                self.bump();
                return self.named(token);
            }
            Kind::Sign(Sign::Dot) => {
                self.bump();
                if self.token().kind != Kind::BigName {
                    return Err(self.expected_hint("a case, as in `.Sliding`", Some("a number has a digit before its point, as in 0.5, and a method a value before its dot")));
                }
                return self.case(None, token.span);
            }
            Kind::Sign(Sign::OpenRound) => return self.round(),
            Kind::Sign(Sign::OpenSquare) => {
                self.bump();
                let parts = self.bracketed(true, |own| own.parts(Sign::CloseSquare, token.span))?;
                ExprKind::List(parts)
            }
            Kind::Sign(Sign::OpenCurly) => ExprKind::Block(self.block()?),
            Kind::Word(Word::If) => return self.if_else(),
            Kind::Word(Word::Match) => return self.match_arms(),
            Kind::Word(Word::For) => return self.for_each(),
            Kind::Word(Word::Return) => {
                self.bump();
                let ends = self.token().starts_line
                    || matches!(
                        self.token().kind,
                        Kind::End | Kind::Sign(Sign::CloseCurly | Sign::Semicolon | Sign::Comma)
                    );
                let value = if ends {
                    None
                } else {
                    Some(Box::new(self.expr()?))
                };
                ExprKind::Return(value)
            }
            Kind::Sign(Sign::Bar | Sign::Or) => {
                let hint = match self.name_before_value() {
                    Some(name) => outer_function(name),
                    None => "write a loop: `for x in list { x * 2 }` gives a list, and `for x in list with sum = 0mm { sum + x }` one value".into(),
                };
                return Err(self.foreign(token.span, "there are no closures", hint));
            }
            Kind::Word(Word::Let) => {
                return Err(self.foreign(
                    token.span,
                    "there is no `let` inside of a condition",
                    "write `match value { Some(x) => .., None => .. }`",
                ));
            }
            Kind::Word(Word::Require) => {
                return Err(self.foreign(
                    token.span,
                    "a rule between inputs stands beside them, and not inside of a function",
                    "write `ensure(condition, \"reason\")?` here, or `require` in a line of its own at the outermost level",
                ));
            }
            _ => return Err(self.expected("a value")),
        };
        let span = token.span.to(self.previous());
        self.node(kind, span)
    }

    /// `60 mm` has to be `60mm`
    fn loose_unit(&mut self, number: Token) -> Read<()> {
        let next = self.token();
        if next.starts_line || !matches!(next.kind, Kind::Name | Kind::BigName) {
            return Ok(());
        }
        let Some(unit) = Unit::find(self.slice(next.span)) else {
            return Ok(());
        };
        let hint = format!("write `{}{}`", self.slice(number.span), unit.symbol);
        self.bump();
        self.tell(
            Diagnostic::new(
                Code::MissingUnit,
                number.span.to(next.span),
                "a unit stands right behind its number",
            )
            .hint(hint),
        );
        Err(Told)
    }

    /// A name that may start a call
    fn named(&mut self, token: Token) -> Read<Expr> {
        let name = Name {
            text: self.slice(token.span).into(),
            span: token.span,
        };
        let next = self.token();
        if next.kind == Kind::Sign(Sign::Not)
            && next.span.start == token.span.end
            && matches!(
                self.peek(1).kind,
                Kind::Sign(Sign::OpenRound | Sign::OpenSquare)
            )
        {
            let hint = match &*name.text {
                "vec" => "write the list alone: `[a, b]`",
                "ensure" | "assert" => "write `ensure(condition, \"reason\")?`",
                _ => "`dbg(value)` prints a value, and a text has values inside: \"{width}\"",
            };
            return Err(self.foreign(token.span.to(next.span), "there are no macros", hint));
        }
        if next.kind == Kind::Sign(Sign::FatArrow) && self.in_brackets && token.kind == Kind::Name {
            return Err(self.foreign(
                next.span,
                "there are no closures",
                "write a loop: `for x in list { x * 2 }` gives a list, and `for x in list with sum = 0mm { sum + x }` one value",
            ));
        }
        let braces = token.kind == Kind::BigName && self.braces_with_fields();
        if self.is(Sign::OpenRound) && !next.starts_line || braces {
            let arguments = self.arguments()?;
            let span = token.span.to(self.previous());
            return self.node(ExprKind::Call { name, arguments }, span);
        }
        self.node(ExprKind::Name(name), token.span)
    }

    fn parts(&mut self, close: Sign, open: Span) -> Read<Vec<Expr>> {
        let mut parts = Vec::new();
        while !self.is(close) {
            if close == Sign::CloseSquare && (self.is(Sign::DotDot) || self.is(Sign::ThreeDots)) {
                let span = self.token().span;
                return Err(self.foreign(
                    span,
                    "a list does not take in another one",
                    "put two together with `concat`, as in `[a, b].concat(list)`",
                ));
            }
            parts.push(self.expr()?);
            if self.is_word(Word::For) {
                let span = self.token().span;
                return Err(self.foreign(
                    span,
                    "a loop stands before its value",
                    "write `for x in list { value }`, which gives a list",
                ));
            }
            if !self.eat(Sign::Comma) {
                break;
            }
        }
        self.close(close, open)?;
        Ok(parts)
    }

    fn round(&mut self) -> Read<Expr> {
        let open = self.bump().span;
        let parts = self.bracketed(true, |own| own.parts(Sign::CloseRound, open))?;
        let span = open.to(self.previous());
        match <[Expr; 1]>::try_from(parts) {
            // brackets only group, and the place of the value includes them
            Ok([only]) => self.node(only.kind, span),
            Err(parts) => self.node(ExprKind::Tuple(parts), span),
        }
    }

    fn if_else(&mut self) -> Read<Expr> {
        let start = self.bump().span;
        let condition = self.bracketed(false, Self::expr)?;
        let then = self.block()?;
        let mut otherwise = None;
        if self.eat_word(Word::Else) {
            otherwise = Some(if self.is_word(Word::If) {
                let next = self.deeper(Self::if_else)?;
                let span = next.span;
                Block {
                    statements: Vec::new(),
                    result: Some(Box::new(next)),
                    span,
                }
            } else {
                self.block()?
            });
        }
        let span = start.to(self.previous());
        self.node(
            ExprKind::If {
                condition: Box::new(condition),
                then,
                otherwise,
            },
            span,
        )
    }

    fn match_arms(&mut self) -> Read<Expr> {
        let start = self.bump().span;
        let value = self.bracketed(false, Self::expr)?;
        let open = self.need(Sign::OpenCurly, "and the arms")?;
        let mut arms = Vec::new();
        self.bracketed(false, |own| {
            while !own.is(Sign::CloseCurly) {
                let pattern = own.pattern()?;
                if own.is_word(Word::If) {
                    let span = own.token().span;
                    return Err(own.foreign(
                        span,
                        "an arm has no condition",
                        "write `if` inside of the arm, behind `=>`",
                    ));
                }
                if !own.is(Sign::FatArrow) {
                    return Err(own.expected_hint(
                        "`=>` and the value of the arm",
                        Some("write `.Case => value,`"),
                    ));
                }
                own.bump();
                arms.push(Arm {
                    pattern,
                    value: own.expr()?,
                });
                let next = own.token();
                if own.eat(Sign::Comma) || own.eat(Sign::Semicolon) || next.starts_line {
                    continue;
                }
                // whatever can begin a pattern was meant as the next arm
                if matches!(
                    next.kind,
                    Kind::Sign(Sign::Dot | Sign::FatArrow | Sign::Minus)
                        | Kind::Name
                        | Kind::BigName
                        | Kind::Whole(_)
                        | Kind::Word(Word::True | Word::False | Word::Else)
                ) {
                    return Err(own.expected_hint(
                        "a comma or a new line between two arms",
                        Some("write `,` behind the value of each arm, as in `.Ok(x) => x, .Err(e) => 0mm`"),
                    ));
                }
                break;
            }
            own.close(Sign::CloseCurly, open)
        })?;
        let span = start.to(self.previous());
        self.node(
            ExprKind::Match {
                value: Box::new(value),
                arms,
            },
            span,
        )
    }

    fn for_each(&mut self) -> Read<Expr> {
        let start = self.bump().span;
        let target = self.target()?;
        if !self.eat_word(Word::In) {
            return Err(self.expected_hint(
                "`in` and what to go over",
                Some("write `for i in 0..10 { .. }` or `for x in list { .. }`"),
            ));
        }
        let (source, mut guard, mut state) = self.bracketed(false, |own| {
            let first = own.expr()?;
            let with_end = match own.token().kind {
                Kind::Sign(Sign::DotDot) => Some(false),
                Kind::Sign(Sign::DotDotEquals | Sign::ThreeDots) => Some(true),
                _ => None,
            };
            let source = match with_end {
                Some(with_end) => {
                    own.bump();
                    Series::Range {
                        from: first,
                        to: own.expr()?,
                        with_end,
                    }
                }
                None => Series::List(first),
            };
            Ok((source, None, None))
        })?;
        loop {
            if guard.is_none() && self.eat_word(Word::If) {
                guard = Some(self.bracketed(false, Self::expr)?);
            } else if state.is_none() && self.eat_word(Word::With) {
                const STATE: &str = "a name for the value that goes from round to round";
                if self.is(Sign::OpenRound) {
                    return Err(self.expected_hint(
                        STATE,
                        Some("give all parts one name, and take them apart inside of the loop: `for i in 0..10 with both = start { let (a, b) = both .. }`"),
                    ));
                }
                let name = self.name(STATE)?;
                if !self.is(Sign::Equals) {
                    let hint = format!(
                        "write `with {0} = {0}` to start with the `{0}` from outside of the loop",
                        name.text
                    );
                    return Err(self.expected_hint("`=` and its start", Some(&hint)));
                }
                self.bump();
                state = Some((name, self.bracketed(false, Self::expr)?));
            } else {
                break;
            }
        }
        let body = self.block()?;
        let span = start.to(self.previous());
        self.node(
            ExprKind::For(Box::new(For {
                target,
                source,
                guard,
                state,
                body,
            })),
            span,
        )
    }

    // patterns

    fn pattern(&mut self) -> Read<Pattern> {
        self.deeper(|own| {
            let first = own.single_pattern()?;
            if !own.is(Sign::Bar) {
                return Ok(first);
            }
            let start = first.span;
            let mut all = vec![first];
            while own.eat(Sign::Bar) {
                all.push(own.single_pattern()?);
            }
            Ok(Pattern {
                kind: PatternKind::Either(all),
                span: start.to(own.previous()),
            })
        })
    }

    fn single_pattern(&mut self) -> Read<Pattern> {
        let token = self.token();
        let kind = match token.kind {
            Kind::Name => {
                self.bump();
                let name = Name {
                    text: self.slice(token.span).into(),
                    span: token.span,
                };
                if &*name.text == "case"
                    && matches!(self.token().kind, Kind::Sign(Sign::Dot) | Kind::BigName)
                {
                    return Err(self.foreign(
                        token.span,
                        "an arm has no `case`",
                        "write `.Case => value,`",
                    ));
                }
                if name.is_nothing() {
                    PatternKind::Any
                } else {
                    PatternKind::Name(name)
                }
            }
            Kind::Sign(Sign::Dot) => {
                self.bump();
                self.case_pattern(None)?
            }
            Kind::BigName => {
                let next = self.peek(1).kind;
                if matches!(next, Kind::Sign(Sign::Dot | Sign::Colons)) {
                    let ty = self.name("an enum")?;
                    self.bump();
                    self.case_pattern(Some(ty))?
                } else {
                    self.case_pattern(None)?
                }
            }
            Kind::Word(Word::True | Word::False) => {
                self.bump();
                PatternKind::Bool(token.kind == Kind::Word(Word::True))
            }
            Kind::Word(Word::Else) => {
                return Err(self.foreign(
                    token.span,
                    "an arm for the rest has no `else`",
                    "write `_ => value`",
                ));
            }
            Kind::Whole(value) => {
                self.bump();
                PatternKind::Whole(value)
            }
            Kind::Sign(Sign::Minus) if matches!(self.peek(1).kind, Kind::Whole(_)) => {
                self.bump();
                let Kind::Whole(value) = self.bump().kind else {
                    return Err(Told);
                };
                PatternKind::Whole(-value)
            }
            Kind::Text => {
                self.bump();
                let pieces = self.text_pieces(token.span)?;
                PatternKind::Text(self.plain_letters(
                    pieces,
                    token.span,
                    "a pattern has no values inside of its text",
                    "compare with `if`",
                )?)
            }
            Kind::Broken => {
                self.bump();
                PatternKind::Broken
            }
            Kind::Real(..) => {
                return Err(self.expected_hint(
                    "a pattern",
                    Some("compare sizes with `if`, as in `if width > 80mm { .. } else { .. }`"),
                ));
            }
            _ => return Err(self.expected("a pattern, such as `.Case`, a name or `_`")),
        };
        Ok(Pattern {
            kind,
            span: token.span.to(self.previous()),
        })
    }

    fn case_pattern(&mut self, ty: Option<Name>) -> Read<PatternKind> {
        if self.token().kind != Kind::BigName {
            return Err(self.expected("a case, which starts with a capital letter"));
        }
        let case = self.name("a case")?;
        let open = self.token();
        let close = match open.kind {
            Kind::Sign(Sign::OpenRound) => Sign::CloseRound,
            Kind::Sign(Sign::OpenCurly) => Sign::CloseCurly,
            _ => {
                return Ok(PatternKind::Case {
                    ty,
                    case,
                    parts: Vec::new(),
                    open: false,
                });
            }
        };
        self.bump();
        let (mut parts, mut rest) = (Vec::new(), false);
        while !self.is(close) {
            if self.eat(Sign::DotDot) {
                rest = true;
                self.eat(Sign::Comma);
                break;
            }
            let mut field = None;
            if self.token().kind == Kind::Name && self.peek(1).kind == Kind::Sign(Sign::Colon) {
                field = Some(self.name("a field")?);
                self.bump();
            }
            parts.push(PatternPart {
                field,
                pattern: self.pattern()?,
            });
            if !self.eat(Sign::Comma) {
                break;
            }
        }
        self.close(close, open.span)?;
        Ok(PatternKind::Case {
            ty,
            case,
            parts,
            open: rest,
        })
    }

    // texts

    fn text_pieces(&mut self, span: Span) -> Read<Vec<Piece>> {
        let start = span.start as usize + 1;
        let end = if span.end as usize > start && self.text[..span.end as usize].ends_with('"') {
            span.end as usize - 1
        } else {
            span.end as usize
        };
        let inside = &self.text[start..end];
        let (mut pieces, mut letters) = (Vec::new(), String::new());
        let mut signs = inside.char_indices().peekable();
        while let Some((at, c)) = signs.next() {
            let here = Span::new(start + at, start + at + c.len_utf8());
            match (c, signs.peek().map(|(_, next)| *next)) {
                ('\\', Some(next)) => {
                    signs.next();
                    letters.push(match next {
                        'n' => '\n',
                        't' => '\t',
                        '\\' | '"' | '{' | '}' | '\'' => next,
                        '(' => {
                            return Err(self.foreign(here, "a value in a text stands in curly brackets", "write \"{width}\""));
                        }
                        _ => {
                            let span = Span::new(here.range().start, here.range().end + next.len_utf8());
                            return Err(self.tell(Diagnostic::new(Code::BadTextLiteral, span, format!("`\\{next}` has no meaning in a text")).hint("write `\\\\` for a backslash. The others are `\\n`, `\\t`, `\\\"`, `\\{` and `\\}`")));
                        }
                    });
                }
                ('{', Some('{')) | ('}', Some('}')) => {
                    signs.next();
                    letters.push(c);
                }
                ('$', Some('{')) => {
                    return Err(self.foreign(
                        here,
                        "a value in a text has no `$`",
                        "write \"{width}\", or `\\{` for the bracket itself",
                    ));
                }
                ('{', _) => {
                    let from = at + 1;
                    let mut open = 1;
                    let to = signs.by_ref().find_map(|(at, c)| {
                        open += match c {
                            '{' => 1,
                            '}' => -1,
                            _ => 0,
                        };
                        (open == 0).then_some(at)
                    });
                    let Some(to) = to else {
                        return Err(self.tell(Diagnostic::new(Code::Unclosed, here, "`{` starts a value in a text, and has no `}`").hint("write `\\{` for the bracket itself. A value inside of a text cannot have quotes")));
                    };
                    if !letters.is_empty() {
                        pieces.push(Piece::Letters(std::mem::take(&mut letters)));
                    }
                    pieces.push(Piece::Value(self.inside_text(start + from, start + to)?));
                }
                ('}', _) => {
                    return Err(self.tell(
                        Diagnostic::new(
                            Code::BadTextLiteral,
                            here,
                            "`}` ends a value in a text, and none is open",
                        )
                        .hint("write `\\}` for the bracket itself"),
                    ));
                }
                _ => letters.push(c),
            }
        }
        if !letters.is_empty() || pieces.is_empty() {
            pieces.push(Piece::Letters(letters));
        }
        Ok(pieces)
    }

    /// The value between two brackets of a text
    fn inside_text(&mut self, from: usize, to: usize) -> Read<Expr> {
        let Lexed {
            tokens,
            comments,
            problems,
        } = lex(&self.text[from..to], from);
        let mut inner = Parser {
            text: self.text,
            tokens: &tokens,
            comments: &comments,
            at: 0,
            depth: self.depth + 1,
            in_brackets: true,
            problems,
            generics: Vec::new(),
            range_signs: Vec::new(),
        };
        let value = inner.expr().and_then(|value| {
            if inner.token().kind == Kind::End {
                return Ok(value);
            }
            let hint =
                "a value has no format of its own. Round it first, as in `(x * 10).round() / 10`";
            Err(inner.expected_hint("`}` behind the value", Some(hint)))
        });
        let problems = inner.problems;
        self.problems.extend(problems);
        value
    }
}

/// What to write for a closure with a name
fn outer_function(name: &str) -> String {
    format!("write a function outside of this one: `fn {name}(x: Length) -> Length {{ x * 2 }}`")
}
