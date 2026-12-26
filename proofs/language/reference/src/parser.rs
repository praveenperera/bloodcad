//! From words to the tree

use crate::lexer::{Piece, Refusal, Span, Token, Word, words};
use crate::tree::*;

const RESERVED: [&str; 15] = [
    "let", "fn", "if", "else", "match", "for", "in", "with", "return", "input", "require",
    "struct", "enum", "true", "false",
];

struct Parser {
    tokens: Vec<Token>,
    at: usize,
}

type Parsed<T> = Result<T, Refusal>;

/// Reads a whole file
pub fn parse(text: &str) -> Parsed<File> {
    Parser {
        tokens: words(text)?,
        at: 0,
    }
    .file()
}

impl Parser {
    fn token(&self) -> &Token {
        &self.tokens[self.at]
    }

    fn ahead(&self, count: usize) -> &Token {
        &self.tokens[(self.at + count).min(self.tokens.len() - 1)]
    }

    fn here(&self) -> Span {
        self.token().at
    }

    /// The place of the word before
    fn before(&self) -> Span {
        self.tokens[self.at.saturating_sub(1)].at
    }

    fn next(&mut self) -> Token {
        let token = self.token().clone();
        self.at = (self.at + 1).min(self.tokens.len() - 1);
        token
    }

    fn is(&self, sign: &str) -> bool {
        matches!(&self.token().word, Word::Sign(own) if *own == sign)
    }

    fn is_word(&self, name: &str) -> bool {
        matches!(&self.token().word, Word::Name(own) if own == name)
    }

    fn takes(&mut self, sign: &str) -> bool {
        let found = self.is(sign);
        if found {
            self.next();
        }
        found
    }

    fn takes_word(&mut self, name: &str) -> bool {
        let found = self.is_word(name);
        if found {
            self.next();
        }
        found
    }

    fn wrong<T>(&self, wanted: &str) -> Parsed<T> {
        Err(Refusal::new(
            "unexpected_token",
            self.here(),
            format!("expected {wanted}, found {:?}", self.token().word),
        ))
    }

    fn foreign<T>(&self, why: &str) -> Parsed<T> {
        Err(Refusal::new("foreign_syntax", self.here(), why))
    }

    fn need(&mut self, sign: &str) -> Parsed<Span> {
        if self.is(sign) {
            Ok(self.next().at)
        } else {
            self.wrong(&format!("`{sign}`"))
        }
    }

    fn name(&mut self) -> Parsed<Named> {
        match &self.token().word {
            Word::Name(own) if own == "mut" && matches!(self.ahead(1).word, Word::Name(_)) => {
                self.foreign("nothing changes")
            }
            // it throws a value away, and is no name
            Word::Name(own) if own == "_" => self.wrong("a name"),
            Word::Name(own) if !RESERVED.contains(&own.as_str()) => {
                let name = own.clone();
                Ok((name, self.next().at))
            }
            _ => self.wrong("a name"),
        }
    }

    /// Things between signs, with commas between them and maybe one behind the last
    fn between<T>(
        &mut self,
        close: &str,
        mut one: impl FnMut(&mut Self) -> Parsed<T>,
    ) -> Parsed<(Vec<T>, Span)> {
        let mut all = Vec::new();
        loop {
            self.skip_docs();
            if self.is(close) {
                break;
            }
            all.push(one(self)?);
            self.skip_docs();
            if self.is("=") {
                return self.foreign("a name has a colon behind it");
            }
            if !self.takes(",") && !self.is(close) {
                return self.wrong(&format!("`,` or `{close}`"));
            }
        }
        Ok((all, self.need(close)?))
    }

    fn skip_docs(&mut self) {
        while matches!(self.token().word, Word::Doc(_)) {
            self.next();
        }
    }

    fn file(mut self) -> Parsed<File> {
        let mut file = File::default();
        let mut told = false;
        loop {
            let word = self.token().word.clone();
            match &word {
                Word::End => return Ok(file),
                Word::Doc(text) => {
                    told |= !text.is_empty();
                    self.next();
                    continue;
                }
                Word::Sign(";") => {
                    self.next();
                    continue;
                }
                Word::Name(name) => match name.as_str() {
                    "input" => file.inputs.push(self.input(told)?),
                    "require" => file.rules.push(self.rule()?),
                    "let" => file.values.push(self.binding()?),
                    "fn" => file.functions.push(self.function()?),
                    "struct" => file.records.push(self.record()?),
                    "enum" => file.enums.push(self.choice()?),
                    "test" => self.skip_model_test()?,
                    _ => return self.wrong("an item"),
                },
                _ => return self.wrong("an item"),
            }
            told = false;
            if !self.token().fresh && !self.is(";") && self.token().word != Word::End {
                return self.wrong("the end of the line");
            }
        }
    }

    // Tests describe separate runs. The reference compares ordinary evaluation.
    fn skip_model_test(&mut self) -> Parsed<()> {
        self.next();
        if !matches!(self.token().word, Word::Text(_)) {
            return self.wrong("a test name");
        }
        self.next();
        self.need("{")?;
        while !self.takes("}") {
            if self.token().word == Word::End {
                return self.wrong("`}`");
            }
            self.next();
        }
        Ok(())
    }

    fn input(&mut self, told: bool) -> Parsed<Input> {
        self.next();
        let name = self.name()?;
        self.need(":")?;
        let ty = self.type_name()?;
        self.need("=")?;
        let default = self.expr()?;
        let mut range = None;
        if self.takes_word("in") {
            let low = self.expr()?;
            self.need("..=")?;
            range = Some((low, self.expr()?));
        }
        Ok(Input {
            name,
            told,
            ty,
            default,
            range,
        })
    }

    /// The reason goes nowhere, as only the words of an error have it
    fn rule(&mut self) -> Parsed<Expr> {
        self.next();
        let condition = self.expr()?;
        if self.takes(",") {
            let is_plain = |own: &Piece| matches!(own, Piece::Letters(_));
            match &self.token().word {
                Word::Text(pieces) if pieces.iter().all(is_plain) => self.next(),
                _ => return self.wrong("a text without values inside"),
            };
        }
        if matches!(condition.kind, Kind::Tuple(_)) {
            return self.foreign("a rule has no brackets around it and its reason");
        }
        Ok(condition)
    }

    fn field(&mut self) -> Parsed<(Named, TypeName)> {
        let name = self.name()?;
        self.need(":")?;
        Ok((name, self.type_name()?))
    }

    fn function(&mut self) -> Parsed<Function> {
        self.next();
        let name = self.name()?;
        self.need("(")?;
        let (params, _) = self.between(")", |own| {
            let name = own.name_or_any()?;
            own.need(":")?;
            Ok((name, own.type_name()?))
        })?;
        self.need("->")?;
        let gives = self.type_name()?;
        Ok(Function {
            name,
            params,
            gives,
            body: self.block()?,
        })
    }

    fn record(&mut self) -> Parsed<Record> {
        self.next();
        let name = self.name_or_any()?;
        self.need("{")?;
        let (fields, _) = self.between("}", Self::field)?;
        Ok(Record { name, fields })
    }

    fn choice(&mut self) -> Parsed<Enum> {
        self.next();
        let name = self.name_or_any()?;
        self.need("{")?;
        let (cases, _) = self.between("}", |own| {
            let name = own.name_or_any()?;
            let fields = if own.takes("(") {
                let is_type = matches!(own.token().word, Word::Name(_))
                    && !matches!(own.ahead(1).word, Word::Sign(":"));
                if is_type {
                    // a single value may go without its name
                    let ty = own.type_name()?;
                    own.need(")")?;
                    vec![(("value".into(), ty.at), ty)]
                } else {
                    own.between(")", Self::field)?.0
                }
            } else {
                Vec::new()
            };
            Ok((name, fields))
        })?;
        Ok(Enum { name, cases })
    }

    fn type_name(&mut self) -> Parsed<TypeName> {
        let start = self.here();
        let first = self.one_type()?;
        let mut factors = vec![(first, self.power()?)];
        loop {
            let sign = if self.takes("*") {
                1
            } else if self.takes("/") {
                -1
            } else {
                break;
            };
            let next = self.one_type()?;
            factors.push((next, sign * self.power()?));
        }
        if factors.len() == 1 && factors[0].1 == 1 {
            return Ok(factors.remove(0).0);
        }
        Ok(TypeName {
            at: start.to(self.before()),
            kind: TypeKind::Product(factors),
        })
    }

    fn power(&mut self) -> Parsed<i32> {
        if !self.takes("^") {
            return Ok(1);
        }
        let sign = if self.takes("-") { -1 } else { 1 };
        match self.token().word {
            Word::Whole(own @ 1..=12) => {
                self.next();
                Ok(sign * i32::try_from(own).unwrap_or(1))
            }
            _ => self.wrong("a whole power"),
        }
    }

    fn one_type(&mut self) -> Parsed<TypeName> {
        let start = self.here();
        if self.takes("(") {
            let (mut parts, _) = self.between(")", Self::type_name)?;
            if parts.len() == 1 {
                return Ok(parts.remove(0));
            }
            return Ok(TypeName {
                at: start.to(self.before()),
                kind: TypeKind::Tuple(parts),
            });
        }
        if !matches!(self.token().word, Word::Name(_)) {
            return self.wrong("a type");
        }
        let (name, _) = self.name_or_any()?;
        let inside = if self.takes("<") {
            self.between(">", Self::type_name)?.0
        } else {
            Vec::new()
        };
        Ok(TypeName {
            at: start.to(self.before()),
            kind: TypeKind::Name(name, inside),
        })
    }

    fn block(&mut self) -> Parsed<Block> {
        let start = self.need("{")?;
        let mut steps = Vec::new();
        loop {
            while self.takes(";") || matches!(self.token().word, Word::Doc(_)) {
                self.skip_docs();
            }
            if self.is("}") {
                let end = self.next().at;
                return Ok(Block {
                    at: start.to(end),
                    steps,
                });
            }
            if let Word::Name(own) = &self.token().word
                && ["var", "const", "def", "class", "while", "loop"].contains(&own.as_str())
                && !self.ahead(1).fresh
                && matches!(self.ahead(1).word, Word::Name(_) | Word::Sign("{"))
            {
                return self.foreign("a word of another language");
            }
            steps.push(if self.is_word("let") {
                Step::Let(self.binding()?)
            } else {
                Step::Value(self.expr()?)
            });
            if !self.token().fresh && !self.is(";") && !self.is("}") {
                return self.wrong("the end of the line");
            }
        }
    }

    fn names(&mut self) -> Parsed<(Vec<Named>, bool)> {
        if self.takes("(") {
            return Ok((self.between(")", Self::name_or_any)?.0, true));
        }
        Ok((vec![self.name_or_any()?], false))
    }

    fn name_or_any(&mut self) -> Parsed<Named> {
        if self.is_word("_") {
            return Ok(("_".into(), self.next().at));
        }
        self.name()
    }

    fn binding(&mut self) -> Parsed<Let> {
        self.next();
        let names_start = self.here();
        let (names, apart) = self.names()?;
        let names_at = names_start.to(self.before());
        let ty = if self.takes(":") {
            Some(self.type_name()?)
        } else {
            None
        };
        self.need("=")?;
        Ok(Let {
            names,
            apart,
            names_at,
            ty,
            value: self.expr()?,
        })
    }

    fn expr(&mut self) -> Parsed<Expr> {
        self.skip_docs();
        if self.is_word("return") {
            let start = self.next().at;
            let ends = self.token().fresh || self.is("}") || self.is(",") || self.is(";");
            let value = if ends {
                None
            } else {
                Some(Box::new(self.expr()?))
            };
            return Ok(Expr {
                at: start.to(self.before()),
                kind: Kind::Return(value),
            });
        }
        self.signs(0)
    }

    /// Signs that bind at least as strongly as a level: `||`, `&&`, comparisons, sums, products
    fn signs(&mut self, level: usize) -> Parsed<Expr> {
        const LEVELS: [&[&str]; 5] = [
            &["||"],
            &["&&"],
            &["==", "!=", "<", "<=", ">", ">="],
            &["+", "-"],
            &["*", "/", "%"],
        ];
        const COMPARE: usize = 2;
        let Some(signs) = LEVELS.get(level) else {
            return self.one_with_sign();
        };
        let mut left = self.signs(level + 1)?;
        let mut compared = false;
        loop {
            if self.is("^") {
                return self.foreign("a power");
            }
            let Word::Sign(sign) = self.token().word else {
                return Ok(left);
            };
            if !signs.contains(&sign) {
                return Ok(left);
            }
            if compared && level == COMPARE {
                return self.foreign("comparisons do not chain");
            }
            if sign == "-" && self.token().fresh {
                return self.wrong("a line that does not start with `-`");
            }
            if matches!(self.ahead(1).word, Word::Sign("=")) && level > COMPARE {
                return self.foreign("a changed value");
            }
            self.next();
            let right = self.signs(level + 1)?;
            left = Expr {
                at: left.at.to(right.at),
                kind: Kind::Sign(sign, Box::new(left), Box::new(right)),
            };
            compared = true;
        }
    }

    fn one_with_sign(&mut self) -> Parsed<Expr> {
        let start = self.here();
        let minus = self.is("-");
        if minus || self.is("!") {
            self.next();
            let inner = Box::new(self.one_with_sign()?);
            return Ok(Expr {
                at: start.to(inner.at),
                kind: if minus {
                    Kind::Minus(inner)
                } else {
                    Kind::Not(inner)
                },
            });
        }
        let one = self.one()?;
        self.behind(one)
    }

    /// Fields, calls, places and `?` behind a value
    fn behind(&mut self, mut one: Expr) -> Parsed<Expr> {
        loop {
            let fresh = self.token().fresh;
            if self.is("?") {
                let sign = self.next().at;
                one = Expr {
                    at: one.at.to(sign),
                    kind: Kind::Ask(Box::new(one), sign),
                };
            } else if self.is(".") && !self.begins_arm() {
                self.next();
                if matches!(self.token().word, Word::Whole(_)) {
                    return self.foreign("a tuple is taken apart by `let`");
                }
                let name = self.name_or_any()?;
                if name.0.starts_with(char::is_uppercase) {
                    return Err(Refusal::new(
                        "unexpected_token",
                        name.1,
                        "a call or a field",
                    ));
                }
                if self.is("(") && !self.token().fresh {
                    self.next();
                    let (args, end) = self.between(")", Self::arg)?;
                    one = Expr {
                        at: one.at.to(end),
                        kind: Kind::Call {
                            name,
                            before: Some(Box::new(one)),
                            args,
                        },
                    };
                } else {
                    one = Expr {
                        at: one.at.to(name.1),
                        kind: Kind::Field(Box::new(one), name),
                    };
                }
            } else if self.is("[") && !fresh {
                self.next();
                let place = self.expr()?;
                let end = self.need("]")?;
                one = Expr {
                    at: one.at.to(end),
                    kind: Kind::Place(Box::new(one), Box::new(place)),
                };
            } else {
                return Ok(one);
            }
        }
    }

    /// Whether `.Case(..) =>` stands here, which is the next arm of a match and no field of the value before
    fn begins_arm(&self) -> bool {
        if !matches!(self.ahead(1).word, Word::Name(_)) {
            return false;
        }
        let mut at = 2;
        if matches!(self.ahead(at).word, Word::Sign("(")) {
            let mut depth = 0;
            loop {
                match self.ahead(at).word {
                    Word::Sign("(") => depth += 1,
                    Word::Sign(")") => depth -= 1,
                    Word::End => return false,
                    _ => {}
                }
                at += 1;
                if depth == 0 {
                    break;
                }
            }
        }
        matches!(self.ahead(at).word, Word::Sign("=>" | "|"))
    }

    fn arg(&mut self) -> Parsed<Arg> {
        let named = matches!(self.token().word, Word::Name(_))
            && matches!(self.ahead(1).word, Word::Sign(":"));
        let name = if named {
            let token = self.next();
            let Word::Name(own) = token.word else {
                unreachable!()
            };
            self.next();
            Some((own, token.at))
        } else {
            None
        };
        Ok(Arg {
            name,
            value: self.expr()?,
        })
    }

    fn one(&mut self) -> Parsed<Expr> {
        let start = self.here();
        let word = self.token().word.clone();
        let kind = match word {
            Word::Name(own) if own == "return" => {
                let at = self.expr()?.at;
                return Err(Refusal::new("foreign_syntax", at, "no value to work with"));
            }
            Word::Whole(own) => {
                self.next();
                if self.is_loose_unit() {
                    let at = start.to(self.here());
                    return Err(Refusal::new(
                        "missing_unit",
                        at,
                        "a unit stands right behind",
                    ));
                }
                Kind::Whole(own)
            }
            Word::Number(own) => {
                self.next();
                Kind::Number(own)
            }
            Word::Size(own, unit) => {
                self.next();
                Kind::Size(
                    own,
                    unit.powers,
                    !matches!(unit.factor, crate::units::Factor::Exact(..)),
                )
            }
            Word::Text(pieces) => {
                self.next();
                let part = |piece| match piece {
                    Piece::Letters(own) => Ok(TextPart::Letters(own)),
                    Piece::Value(tokens) => {
                        let mut inner = Self { tokens, at: 0 };
                        let value = inner.expr()?;
                        if inner.token().word != Word::End {
                            return inner.wrong("`}`");
                        }
                        Ok(TextPart::Value(value))
                    }
                };
                Kind::Text(pieces.into_iter().map(part).collect::<Parsed<_>>()?)
            }
            Word::Sign("(") => {
                self.next();
                let (mut all, end) = self.between(")", Self::expr)?;
                if all.len() == 1 {
                    let mut one = all.remove(0);
                    one.at = start.to(end);
                    return Ok(one);
                }
                Kind::Tuple(all)
            }
            Word::Sign("[") => {
                self.next();
                Kind::List(self.between("]", Self::expr)?.0)
            }
            Word::Sign("{") => Kind::Block(self.block()?),
            Word::Sign(".") => {
                self.next();
                let name = self.case_name()?;
                Kind::Case(None, name, self.values()?)
            }
            Word::Name(name) => match name.as_str() {
                "if" => return self.branches(),
                "match" => self.choices()?,
                "for" => Kind::For(Box::new(self.rounds()?)),
                "true" | "false" => {
                    self.next();
                    Kind::Name(name)
                }
                "while" if matches!(self.ahead(1).word, Word::Name(_)) => {
                    return self.foreign("a loop without an end");
                }
                _ => {
                    let own = self.name_or_any()?;
                    let of_type = matches!(&self.ahead(1).word, Word::Name(next)
                        if next.starts_with(char::is_uppercase));
                    if self.is(".") && of_type {
                        self.next();
                        let case = self.name()?;
                        Kind::Case(Some(own), case, self.values()?)
                    } else {
                        match self.values()? {
                            Some(args) => Kind::Call {
                                name: own,
                                before: None,
                                args,
                            },
                            None => Kind::Name(name),
                        }
                    }
                }
            },
            _ => return self.wrong("a value"),
        };
        Ok(Expr {
            at: start.to(self.before()),
            kind,
        })
    }

    fn is_loose_unit(&self) -> bool {
        !self.token().fresh
            && matches!(&self.token().word, Word::Name(own)
                if own != "in" && crate::units::unit(own).is_some())
    }

    fn values(&mut self) -> Parsed<Option<Vec<Arg>>> {
        if self.token().fresh || !self.takes("(") {
            return Ok(None);
        }
        Ok(Some(self.between(")", Self::arg)?.0))
    }

    fn branches(&mut self) -> Parsed<Expr> {
        let start = self.next().at;
        let condition = Box::new(self.expr()?);
        let then = self.block()?;
        let other = if !self.takes_word("else") {
            None
        } else if self.is_word("if") {
            Some(Box::new(self.branches()?))
        } else {
            let block = self.block()?;
            Some(Box::new(Expr {
                at: block.at,
                kind: Kind::Block(block),
            }))
        };
        Ok(Expr {
            at: start.to(self.before()),
            kind: Kind::If(condition, then, other),
        })
    }

    fn choices(&mut self) -> Parsed<Kind> {
        self.next();
        let value = Box::new(self.expr()?);
        self.need("{")?;
        let mut arms = Vec::new();
        loop {
            self.skip_docs();
            if self.takes("}") {
                return Ok(Kind::Match(value, arms));
            }
            let mut patterns = vec![self.pattern()?];
            while self.takes("|") {
                patterns.push(self.pattern()?);
            }
            if self.is_word("if") {
                return self.foreign("an arm has no condition");
            }
            self.need("=>")?;
            arms.push(Arm {
                patterns,
                value: self.expr()?,
            });
            if !self.takes(",") && !self.takes(";") && !self.is("}") && !self.token().fresh {
                return self.wrong("a comma or a new line between two arms");
            }
        }
    }

    fn pattern(&mut self) -> Parsed<Pattern> {
        let start = self.here();
        let word = self.token().word.clone();
        let kind = match word {
            Word::Whole(own) => {
                self.next();
                PatternKind::Whole(own)
            }
            Word::Sign("-") if matches!(self.ahead(1).word, Word::Whole(_)) => {
                self.next();
                let Word::Whole(own) = self.next().word else {
                    return self.wrong("a number");
                };
                PatternKind::Whole(-own)
            }
            Word::Text(pieces) => {
                self.next();
                let [Piece::Letters(own)] = &pieces[..] else {
                    return Err(Refusal::new(
                        "unexpected_token",
                        start,
                        "a value in a pattern",
                    ));
                };
                PatternKind::Text(own.clone())
            }
            Word::Sign(".") => {
                self.next();
                let name = self.case_name()?;
                self.case(None, name)?
            }
            Word::Name(name) => match name.as_str() {
                "_" => {
                    self.next();
                    PatternKind::Any
                }
                "true" | "false" => {
                    self.next();
                    PatternKind::Bool(name == "true")
                }
                _ => {
                    let own = self.name()?;
                    if self.takes(".") {
                        let case = self.name()?;
                        self.case(Some(own), case)?
                    } else if name.starts_with(char::is_uppercase) {
                        self.case(None, own)?
                    } else {
                        PatternKind::Name(name)
                    }
                }
            },
            _ => return self.wrong("a pattern"),
        };
        Ok(Pattern {
            at: start.to(self.before()),
            kind,
        })
    }

    /// The word behind a dot that has nothing in front of it
    fn case_name(&mut self) -> Parsed<Named> {
        let is_case =
            matches!(&self.token().word, Word::Name(own) if own.starts_with(char::is_uppercase));
        if is_case {
            self.name()
        } else {
            self.wrong("a case")
        }
    }

    fn case(&mut self, of: Option<Named>, name: Named) -> Parsed<PatternKind> {
        let mut open = false;
        let parts = if self.takes("(") {
            let mut parts = Vec::new();
            while !self.is(")") {
                if self.takes("..") {
                    open = true;
                } else {
                    let named = matches!(self.token().word, Word::Name(_))
                        && matches!(self.ahead(1).word, Word::Sign(":"));
                    let own = if named {
                        let own = self.name_or_any()?;
                        self.next();
                        Some(own)
                    } else {
                        None
                    };
                    parts.push((own, self.pattern()?));
                }
                if !self.takes(",") && !self.is(")") {
                    return self.wrong("`,` or `)`");
                }
            }
            self.next();
            Some(parts)
        } else {
            None
        };
        Ok(PatternKind::Case {
            of,
            name,
            parts,
            open,
        })
    }

    fn rounds(&mut self) -> Parsed<Loop> {
        self.next();
        let names_start = self.here();
        let (names, apart) = self.names()?;
        let names_at = names_start.to(self.before());
        if !self.takes_word("in") {
            return self.wrong("`in`");
        }
        let first = self.expr()?;
        let over = if self.takes("..=") {
            Over::Range(first, self.expr()?, true)
        } else if self.takes("..") {
            Over::Range(first, self.expr()?, false)
        } else {
            Over::List(first)
        };
        let (mut only, mut with) = (None, None);
        loop {
            if only.is_none() && self.takes_word("if") {
                only = Some(self.expr()?);
            } else if with.is_none() && self.takes_word("with") {
                let name = self.name_or_any()?;
                self.need("=")?;
                with = Some((name, self.expr()?));
            } else {
                break;
            }
        }
        Ok(Loop {
            names,
            apart,
            names_at,
            over,
            only,
            with,
            body: self.block()?,
        })
    }
}

/// A line of the list that `feruscad calls` prints
pub enum Listed {
    /// `polar(radius: Length, angle: Angle) -> Point2`
    Function(String, Vec<(Named, TypeName)>, TypeName),
    /// `Fit.Snug`, or `Joint.Pins(count: Option<Int>)`
    Case(String, String, Vec<(Named, TypeName)>),
    /// `Summary.bodies: Int`
    Field(String, String, TypeName),
    /// `GROUND: Plane`
    Constant(String, TypeName),
}

/// Reads a line of the list that `feruscad calls` prints
pub fn listed(line: &str) -> Parsed<Listed> {
    let mut parser = Parser {
        tokens: words(line)?,
        at: 0,
    };
    // a word of the language can be the name of a parameter there, such as `in` or `with`
    let any_name = |own: &mut Parser| match own.next().word {
        Word::Name(name) => Ok(name),
        _ => own.wrong("a name"),
    };
    let field = |own: &mut Parser| {
        let at = own.here();
        let name = any_name(own)?;
        own.need(":")?;
        Ok(((name, at), own.type_name()?))
    };
    let name = any_name(&mut parser)?;
    if parser.takes(":") {
        return Ok(Listed::Constant(name, parser.type_name()?));
    }
    if parser.takes(".") {
        let inner = any_name(&mut parser)?;
        if parser.takes(":") {
            return Ok(Listed::Field(name, inner, parser.type_name()?));
        }
        let fields = if parser.takes("(") {
            parser.between(")", field)?.0
        } else {
            Vec::new()
        };
        return Ok(Listed::Case(name, inner, fields));
    }
    parser.need("(")?;
    let (params, _) = parser.between(")", field)?;
    parser.need("->")?;
    Ok(Listed::Function(name, params, parser.type_name()?))
}
