//! Sizes that a caller may change

use std::rc::Rc;
use std::time::Duration;

use feruscad::{Budget, InputValue};
use feruscad_units::{Dimension, ParseError, Quantity};

use super::{Checker, Faults, Told, usual_unit};
use crate::diagnostic::{Code as ErrorCode, Diagnostic};
use crate::host::ReadFile;
use crate::kinds::{AnyCode, Code, Kind, Text, Variant};
use crate::machine::{Limits, Machine, Ran, Real, Stop};
use crate::nearest::nearest;
use crate::place::{Places, Variable, framed};
use crate::source::Span;
use crate::syntax::{Expr, ExprKind, Input};
use crate::types::{Refinement, Type};
use crate::visible::{Unseen, unseen, with_codes};

/// More characters than any text on a part has
const MOST_LETTERS: usize = 10_000;

/// What the default, an end of a range or a rule may use, which are known without a run of the model
pub(super) const DECLARATION: Limits = Limits {
    steps: 100_000,
    elements: 100_000,
    letters: 1_000_000,
    triangles: 100_000,
    memory: 1_000_000_000,
    time: Duration::from_secs(10),
};

/// What an input takes from its caller. Its values have passed the range
#[derive(Clone)]
pub enum InputKind {
    /// A quantity, or a number with a fraction, between two values
    Real(Dimension, Real, Real),
    /// A whole number between two values
    Whole(i64, i64),
    /// `true` or `false`
    Truth,
    /// A text with so many characters
    Text(usize, usize),
    /// One of these names
    Choice(Vec<(Rc<str>, AnyCode)>),
    /// The path of a file that this reads
    File(ReadFile),
}

/// A size of a model that a caller may change
#[derive(Clone)]
pub struct ProgramInput {
    /// Its name
    pub name: Rc<str>,
    /// What it is for
    pub doc: String,
    /// Its type as the model names it
    pub ty: String,
    /// Its value unless the caller gives another, as the caller would write it
    pub default: String,
    /// Where it is declared
    pub span: Span,
    pub(crate) kind: InputKind,
    pub(crate) refinement: Option<Rc<Refinement>>,
    pub(crate) variable: Variable,
}

impl ProgramInput {
    /// Both ends of its range, as a caller would write them
    pub fn range(&self) -> Option<(String, String)> {
        let real =
            |value: Real, dimension: Dimension| Quantity::new(value.get(), dimension).to_string();
        match &self.kind {
            InputKind::Real(dimension, low, high) => {
                Some((real(*low, *dimension), real(*high, *dimension)))
            }
            InputKind::Whole(low, high) => Some((low.to_string(), high.to_string())),
            InputKind::Text(low, high) => {
                Some((format!("{low} characters"), format!("{high} characters")))
            }
            _ => None,
        }
    }

    /// Values at the edges of what it takes, as a caller would write them. A file has none
    pub fn edges(&self) -> Vec<String> {
        match &self.kind {
            InputKind::Real(..) | InputKind::Whole(..) => self
                .range()
                .map_or(Vec::new(), |(low, high)| vec![low, high]),
            InputKind::Truth => vec!["false".into(), "true".into()],
            // as many characters as it takes, from the ones that it has
            InputKind::Text(low, high) => {
                // one that begins with blanks would have a low end that only has blanks
                let own = match self.default.trim() {
                    "" => "M",
                    own => own,
                };
                [low, high]
                    .map(|count| own.chars().cycle().take(*count).collect())
                    .into()
            }
            InputKind::Choice(names) => names.iter().map(|(name, _)| name.to_string()).collect(),
            InputKind::File(_) => Vec::new(),
        }
    }

    /// The names to choose from, if it is a choice
    pub fn choices(&self) -> Vec<Rc<str>> {
        match &self.kind {
            InputKind::Choice(names) => names.iter().map(|(name, _)| Rc::clone(name)).collect(),
            _ => Vec::new(),
        }
    }

    /// Reads the text of a caller by the declared type and range. Gives the value, and what the report keeps of it, where `6cm`
    /// and `60mm` are the same size
    pub(crate) fn parse(&self, text: &str) -> Result<(AnyCode, InputValue), Box<Diagnostic>> {
        let name = &self.name;
        let bad = |expected: String, hint: String| {
            let text = with_codes(text);
            let message = format!("{name}={text} is no {}", self.ty);
            let problem = Diagnostic::new(ErrorCode::UnreadableSize, self.span, message);
            Box::new(problem.mismatch(expected, text).hint(hint))
        };
        let outside = |low: String, high: String| {
            let text = with_codes(text);
            let message = format!("{name}={text} is outside of its range");
            let problem = Diagnostic::new(ErrorCode::SizeOutOfRange, self.span, message);
            let hint =
                format!("take a value from {low} to {high}, or change the range in the model");
            Box::new(
                problem
                    .mismatch(format!("{low} to {high}"), text)
                    .hint(hint),
            )
        };
        let ends = || self.range().unwrap_or_default();
        match &self.kind {
            InputKind::Real(dimension, low, high) => {
                let unit = usual_unit(*dimension).unwrap_or("");
                let expected = format!("{}, as in {}", self.ty, self.default);
                let quantity = Quantity::parse(text).map_err(|error| {
                    let hint = match error {
                        ParseError::NoSuchUnit(_)
                        | ParseError::NotANumber
                        | ParseError::TooLarge => format!("{error}. Write {name}={}", self.default),
                    };
                    bad(expected.clone(), hint)
                })?;
                let Some(value) = Real::finite(quantity.value) else {
                    return Err(bad(expected, format!("write {name}={}", self.default)));
                };
                let zero = quantity.value == 0.0 && quantity.dimension.is_none();
                if quantity.dimension != *dimension && !zero {
                    let code = if quantity.dimension.is_none() {
                        ErrorCode::MissingUnit
                    } else {
                        ErrorCode::UnitMismatch
                    };
                    let hint = if quantity.dimension.is_none() {
                        format!("write {name}={text}{unit}")
                    } else {
                        format!("write {name}={}", self.default)
                    };
                    let mut problem = bad(self.ty.clone(), hint);
                    problem.found = Some(quantity.dimension.to_string());
                    problem.code = code;
                    return Err(problem);
                }
                if !(*low..=*high).contains(&value) {
                    let (low, high) = ends();
                    return Err(outside(low, high));
                }
                // a bare zero has the dimension of the input, and a zero has no sign
                let same = Quantity::new(value.get(), *dimension);
                Ok((Kind::any(Code::constant(value)), InputValue::Quantity(same)))
            }
            InputKind::Whole(low, high) => {
                let value: i64 = text.trim().parse().map_err(|_| {
                    bad(
                        "a whole number".into(),
                        format!("write {name}={}", self.default),
                    )
                })?;
                if !(*low..=*high).contains(&value) {
                    return Err(outside(low.to_string(), high.to_string()));
                }
                Ok((Kind::any(Code::constant(value)), InputValue::Count(value)))
            }
            InputKind::Truth => {
                let is_on = match text.trim() {
                    "true" | "on" | "yes" => true,
                    "false" | "off" | "no" => false,
                    _ => {
                        return Err(bad(
                            "true or false".into(),
                            format!("write {name}=true or {name}=false"),
                        ));
                    }
                };
                Ok((Kind::any(Code::constant(is_on)), InputValue::Switch(is_on)))
            }
            InputKind::Text(low, high) => {
                // a caller cannot see why a text with a hidden character is too long, so this comes first
                let hint = match unseen(text) {
                    Some(Unseen::Hidden { place, character }) => {
                        let code = u32::from(character);
                        Some(format!(
                            "character {place}, U+{code:04X}, cannot be shown. Leave it out"
                        ))
                    }
                    Some(Unseen::Blank) if *low > 0 => Some("it has only blanks".into()),
                    Some(Unseen::Blank) | None => None,
                };
                if let Some(hint) = hint {
                    return Err(bad("one line of characters that show".into(), hint));
                }
                let count = text.chars().count();
                if !(*low..=*high).contains(&count) {
                    let mut problem = outside(format!("{low}"), format!("{high} characters"));
                    problem.found = Some(format!("{count} characters"));
                    return Err(problem);
                }
                let (letters, span) = (text.to_string(), self.span);
                let code = Code::new(move |machine| Text::new(machine, &letters, span));
                Ok((Kind::any(code), InputValue::Text(text.into())))
            }
            InputKind::Choice(names) => {
                let text = text.trim().trim_start_matches('.');
                let exact = names.iter().find(|(own, _)| **own == *text);
                let found =
                    exact.or_else(|| names.iter().find(|(own, _)| own.eq_ignore_ascii_case(text)));
                found
                    .map(|(own, code)| (code.clone(), InputValue::Choice(own.to_string())))
                    .ok_or_else(|| {
                        let all = names
                            .iter()
                            .map(|(own, _)| own.to_string())
                            .collect::<Vec<_>>()
                            .join(", ");
                        let hint = match nearest(text, names.iter().map(|(own, _)| &**own)) {
                            Some(near) => format!("write {name}={near}"),
                            None => format!("write one of {all}"),
                        };
                        bad(format!("one of {all}"), hint)
                    })
            }
            InputKind::File(_) => Err(bad("a file".into(), "name the path of a file".into())),
        }
    }
}

impl Checker<'_> {
    /// Reads the declaration of an input. Its default and its range are values that need nothing else, so they are known now
    pub(super) fn input(
        &mut self,
        syntax: &Input,
        ty: &Type,
        variable: Variable,
    ) -> Result<ProgramInput, Told> {
        let (default, kind) = self.default_and_kind(syntax, ty)?;
        let input = ProgramInput {
            name: Rc::clone(&syntax.name.text),
            doc: syntax.doc.clone(),
            ty: ty.to_string(),
            default,
            span: syntax.name.span,
            kind,
            refinement: match ty {
                Type::Refined(own) => Some(Rc::clone(own)),
                _ => None,
            },
            variable,
        };
        // a choice has its default from its cases, and a file is read when the model runs
        if matches!(input.kind, InputKind::Choice(_) | InputKind::File(_)) {
            return Ok(input);
        }
        if let Err(mut problem) = input.parse(&input.default) {
            problem.span = syntax.default.span;
            let is_outside = problem.code == ErrorCode::SizeOutOfRange;
            problem.code = ErrorCode::BadInput;
            problem.message = format!("the default of `{}` is no {}", input.name, input.ty);
            if is_outside {
                problem.message =
                    format!("the default of `{}` is outside of its range", input.name);
                problem.hint = Some("move the default into the range, or widen the range".into());
            }
            return Err(self.tell(*problem));
        }
        Ok(input)
    }

    fn default_and_kind(&mut self, syntax: &Input, ty: &Type) -> Result<(String, InputKind), Told> {
        if syntax.doc.is_empty() {
            let name = &syntax.name.text;
            let problem = Diagnostic::new(
                ErrorCode::BadInput,
                syntax.name.span,
                format!("`{name}` has no text that says what it is for"),
            );
            self.tell(
                problem.hint("put a line above it, such as `/// Outside, from left to right`"),
            );
        }
        let mut choices: Vec<(Rc<str>, AnyCode)> = Vec::new();
        if let Type::Enum(choice) = ty
            && choice.cases.iter().all(|case| case.fields.is_empty())
        {
            choices.extend(choice.cases.iter().enumerate().map(|(tag, case)| {
                let value = Variant {
                    tag,
                    fields: Default::default(),
                };
                (Rc::clone(&case.name), Kind::any(Code::constant(value)))
            }));
        }
        // an enum of the SDK without values inside came with its cases above
        let made: Vec<_> = self.registry.cases_of(ty).collect();
        let is_plain = made.iter().all(|case| case.parameters.is_empty());
        for case in made
            .into_iter()
            .filter(|_| is_plain && !matches!(ty, Type::Enum(_)))
        {
            choices.extend(
                (case.make)(Vec::new(), syntax.name.span).map(|code| (case.name.into(), code)),
            );
        }
        if !choices.is_empty() {
            self.no_range(syntax)?;
            self.constant_of(&syntax.default, ty)?;
            let written = match &syntax.default.kind {
                ExprKind::Case { case, .. } => Some(case),
                ExprKind::Field { name, .. } => Some(name),
                _ => None,
            };
            let named = written.filter(|own| choices.iter().any(|(name, _)| *name == own.text));
            let Some(default) = named.map(|own| own.text.to_string()) else {
                let problem = Diagnostic::new(
                    ErrorCode::BadInput,
                    syntax.default.span,
                    "the default of a choice is the name of one case",
                );
                let first = &choices[0].0;
                return Err(self.tell(problem.hint(format!("write a case, such as `.{first}`"))));
            };
            return Ok((default, InputKind::Choice(choices)));
        }
        if let Some(read) = self.registry.file_reader(ty).cloned() {
            self.no_range(syntax)?;
            let path = self.constant_of(&syntax.default, &Type::Text)?;
            let path: Text = self.computed(path, syntax.default.span)?;
            return Ok((path.letters().to_string(), InputKind::File(read)));
        }
        let base = ty.base();
        let kind = match base {
            Type::Truth => {
                self.no_range(syntax)?;
                InputKind::Truth
            }
            Type::Whole => {
                let (low, high) = self.ends(syntax, base)?;
                InputKind::Whole(low, high)
            }
            // a speed has no unit that a caller could write
            Type::Quantity(dimension)
                if dimension.is_none() || usual_unit(*dimension).is_some() =>
            {
                let (low, high) = self.ends(syntax, base)?;
                InputKind::Real(*dimension, low, high)
            }
            Type::Text => {
                let (low, high): (i64, i64) = self.ends(syntax, &Type::Whole)?;
                let count = |end: i64| usize::try_from(end).ok().filter(|end| *end <= MOST_LETTERS);
                let (Some(low), Some(high)) = (count(low), count(high)) else {
                    let place = syntax
                        .range
                        .as_ref()
                        .map_or(syntax.default.span, |(low, high)| low.span.to(high.span));
                    let problem = Diagnostic::new(
                        ErrorCode::BadInput,
                        place,
                        "the range of a Text counts its characters",
                    )
                    .mismatch(format!("0 to {MOST_LETTERS}"), format!("{low} to {high}"));
                    return Err(self.tell(problem.hint(
                        "write the fewest and the most characters that work, such as `in 1..=20`",
                    )));
                };
                InputKind::Text(low, high)
            }
            _ => {
                let problem = Diagnostic::new(
                    ErrorCode::BadInput,
                    syntax.ty.span,
                    "a caller cannot write a value of this type",
                )
                .mismatch(
                    "a quantity, Number, Int, Bool, Text, Font, File, or an enum without values inside",
                    ty.to_string(),
                );
                return Err(self
                    .tell(problem.hint("take its parts as inputs, and make the value from them")));
            }
        };
        let code = self.constant_of(&syntax.default, ty)?;
        let default = match base {
            Type::Text => self
                .computed::<Text>(code, syntax.default.span)?
                .letters()
                .to_string(),
            Type::Quantity(dimension) => {
                let value: Real = self.computed(code, syntax.default.span)?;
                Quantity::new(value.get(), *dimension).to_string()
            }
            Type::Whole => self.computed::<i64>(code, syntax.default.span)?.to_string(),
            _ => self
                .computed::<bool>(code, syntax.default.span)?
                .to_string(),
        };
        Ok((default, kind))
    }

    fn no_range(&mut self, syntax: &Input) -> Result<(), Told> {
        let Some((low, high)) = &syntax.range else {
            return Ok(());
        };
        let problem = Diagnostic::new(
            ErrorCode::BadInput,
            low.span.to(high.span),
            "this type has no range",
        );
        Err(self.tell(problem.hint("leave out `in` and what follows")))
    }

    fn ends<K: Kind + PartialOrd>(&mut self, syntax: &Input, ty: &Type) -> Result<(K, K), Told> {
        let Some((low, high)) = &syntax.range else {
            let example = match ty {
                Type::Quantity(dimension) => usual_unit(*dimension).unwrap_or(""),
                _ => "",
            };
            let end = syntax.default.span.after();
            let problem = Diagnostic::new(
                ErrorCode::BadInput,
                end,
                format!("`{}` has no range", syntax.name.text),
            )
            .mismatch("`in low..=high`", "nothing");
            return Err(self.tell(problem.hint(format!("write `in 1{example}..=100{example}` with the smallest and the largest value that work. For a Text they count characters"))));
        };
        let codes = (self.constant_of(low, ty), self.constant_of(high, ty));
        let ends: (K, K) = (
            self.computed(codes.0?, low.span)?,
            self.computed(codes.1?, high.span)?,
        );
        if ends.0 > ends.1 {
            let problem = Diagnostic::new(
                ErrorCode::BadInput,
                low.span.to(high.span),
                "the range ends before it starts",
            );
            return Err(self.tell(problem.hint("write the smaller value first")));
        }
        Ok(ends)
    }

    /// A value that needs neither inputs nor variables, as a caller could write it
    fn constant_of(&mut self, expr: &Expr, ty: &Type) -> Result<AnyCode, Told> {
        let (code, body) = self.in_body(Faults::EndTheRun, |own| {
            own.constant = Some("the declaration of an input");
            let base = ty.base();
            let value = own.expr(expr, Some(base)).ok()?;
            let code = own.fitted(&value, expr, base, "the input")?;
            match ty {
                Type::Refined(refinement) if &value.ty != ty => refinement.checked(code, expr.span),
                _ => Some(code),
            }
        });
        Ok(framed(code.ok_or(Told)?, body.places))
    }

    fn computed<K: Kind>(&mut self, code: AnyCode, span: Span) -> Result<K, Told> {
        let code = K::known(code).ok_or(Told)?;
        let mut value = None;
        let mut machine = Machine::new(DECLARATION, &Places::default(), None);
        let kept = Budget::new()
            .time(DECLARATION.time)
            .triangles(DECLARATION.triangles)
            .run(|| {
                value = Some(code.run(&mut machine));
                Ok(())
            });
        let ran = match &value {
            Some(Ok(_)) => Ran::Through,
            _ => Ran::UpToAnError,
        };
        for problem in machine.unanswered(ran) {
            if problem.is_error() {
                return Err(self.tell(problem));
            }
            let _ = self.tell(problem);
        }
        // the caller reads the declarations before any run, so nobody would see the line
        if let Some((place, _)) = machine.into_log().first() {
            let problem = Diagnostic::new(
                ErrorCode::BadInput,
                *place,
                "`dbg` prints nothing for the default or the range of an input",
            );
            return Err(
                self.tell(problem.hint("leave out `dbg` here, and print the input in `build`"))
            );
        }
        let refused = |reason: String| Diagnostic::new(ErrorCode::BadInput, span, reason);
        match (value, kept) {
            (Some(Err(stop)), _) => Err(self.tell(match *stop {
                Stop::Halt(problem) => problem,
                Stop::Fail(raised) => refused(raised.cause().to_string()),
            })),
            (_, Err(fault)) => Err(self.tell(refused(fault.to_string()))),
            (Some(Ok(value)), Ok(())) => Ok(value),
            (None, Ok(())) => unreachable!("the budget runs its work"),
        }
    }
}
