//! What the sizes of a caller have to keep to together
//!
//! A rule is known before anything is built, so it reads inputs and nothing that a run of the model would have to make first

use std::rc::Rc;

use feruscad::InputValue;

use super::input::DECLARATION;
use super::{Checker, Faults, GlobalItem, InputKind, ProgramInput, Told, core};
use crate::diagnostic::{Code as ErrorCode, Diagnostic};
use crate::host::raised_problem;
use crate::kinds::{AnyCode, Code, Kind};
use crate::lexer::lex;
use crate::machine::{Flow, Machine, Stop};
use crate::place::{Places, framed};
use crate::source::Span;
use crate::syntax::{Argument, Expr, ExprKind, Name, Piece, Rule};
use crate::types::Type;
use crate::visible::with_codes;

/// Functions of the language that turn plain values into one and never fail with a `Result`
const PLAIN: [&str; 24] = [
    "abs", "min", "max", "clamp", "sqrt", "squared", "cubed", "hypot", "atan2", "floor", "ceil",
    "round", "pow", "exp", "ln", "div", "asin", "acos", "atan", "sin", "cos", "tan", "radians",
    "len",
];

const WHAT_FITS: &str = "a rule has inputs, plain values, signs such as `*`, `<=` and `&&`, and functions of numbers such as `min`. For anything else write `ensure(condition, \"reason\")?` in `build`";

/// The inputs that a rule reads, each where it stands first
pub(super) type Reads = Vec<(usize, Span)>;

/// A condition on the sizes of a caller
#[derive(Clone)]
pub struct ProgramRule {
    /// The condition in one line, as the model writes it
    pub text: String,
    /// Why it has to hold
    pub reason: Option<String>,
    /// Where the condition stands
    pub span: Span,
    /// The places of what it reads in the inputs of the program, each once
    pub inputs: Vec<usize>,
    holds: Code<bool>,
}

/// Why sizes do not get as far as the model
pub enum Unfit {
    /// Rules that do not hold
    Broken(Vec<Violation>),
    /// No rule is broken, and some have no answer, as after a division by zero. That is a mistake in the model
    NoAnswer(Vec<Diagnostic>),
}

/// A rule that does not hold, with the values of what it reads
pub struct Violation {
    /// Its place in the rules of the program
    pub rule: usize,
    /// Names and values as a caller would write them
    pub values: Vec<(Rc<str>, String)>,
}

impl Violation {
    /// What to tell the caller
    pub fn problem(&self, rules: &[ProgramRule]) -> Diagnostic {
        let hint = format!("change {}, or the rule in the model", self.names());
        self.told(&rules[self.rule], ErrorCode::BrokenRule, "these sizes")
            .hint(hint)
    }

    fn told(&self, rule: &ProgramRule, code: ErrorCode, who: &str) -> Diagnostic {
        let reason = rule.reason.as_ref();
        let reason = reason.map_or(String::new(), |reason| format!(": {reason}"));
        let message = format!("{who} break the rule `{}`{reason}", rule.text);
        let mut problem = Diagnostic::new(code, rule.span, message);
        problem.found = Some(with_values(&self.values));
        problem
    }

    fn names(&self) -> String {
        let names: Vec<String> = self
            .values
            .iter()
            .map(|(name, _)| format!("`{name}`"))
            .collect();
        names.join(" or ")
    }
}

fn with_values(values: &[(Rc<str>, String)]) -> String {
    let all: Vec<String> = values
        .iter()
        .map(|(name, value)| format!("{name}={}", with_codes(value)))
        .collect();
    all.join(", ")
}

/// Holds all rules against the value of each input, before the model runs. A rule without an answer matters only if no other one is
/// broken, so that `require count > 0` can stand guard over a division in the next line
pub fn judge(
    rules: &[ProgramRule],
    inputs: &[ProgramInput],
    values: &[Option<(AnyCode, InputValue)>],
    outermost: &Places,
) -> Result<(), Unfit> {
    let (mut broken, mut unanswered) = (Vec::new(), Vec::new());
    for (at, rule) in rules.iter().enumerate() {
        let read = || rule.inputs.iter().map(|own| (&inputs[*own], &values[*own]));
        let shown = || {
            read()
                .filter_map(|(input, value)| {
                    Some((Rc::clone(&input.name), value.as_ref()?.1.to_string()))
                })
                .collect::<Vec<_>>()
        };
        let mut machine = Machine::new(DECLARATION, outermost, None);
        let answer = read()
            .filter_map(|(input, value)| input.variable.takes(value.as_ref()?.0.clone()))
            .try_for_each(|step| step(&mut machine))
            .and_then(|()| -> Flow<bool> { rule.holds.run(&mut machine) });
        match answer {
            Ok(true) => {}
            Ok(false) => broken.push(Violation {
                rule: at,
                values: shown(),
            }),
            Err(stop) => {
                let problem = match *stop {
                    Stop::Halt(problem) => problem,
                    Stop::Fail(raised) => raised_problem(&raised),
                };
                let place = format!("in this rule, with {}", with_values(&shown()));
                unanswered.push(problem.note(rule.span, place));
            }
        }
    }
    if !broken.is_empty() {
        return Err(Unfit::Broken(broken));
    }
    if !unanswered.is_empty() {
        return Err(Unfit::NoAnswer(unanswered));
    }
    Ok(())
}

impl Checker<'_> {
    /// The inputs that a rule reads, unless there is something in it that no rule can have
    pub(super) fn rule_reads(&mut self, rule: &Rule) -> Result<Reads, Told> {
        let mut reads = Vec::new();
        self.rule_part(&rule.condition, &mut reads)?;
        Ok(reads)
    }

    fn rule_part(&mut self, expr: &Expr, reads: &mut Reads) -> Result<(), Told> {
        let what = match &expr.kind {
            ExprKind::Broken => return Err(Told),
            ExprKind::Real(_) | ExprKind::Whole(_) | ExprKind::Bool(_) => return Ok(()),
            ExprKind::Text(pieces) => {
                if !pieces.iter().any(|piece| matches!(piece, Piece::Value(_))) {
                    return Ok(());
                }
                "a text with values inside"
            }
            ExprKind::Case { arguments, .. } if arguments.is_empty() => return Ok(()),
            ExprKind::Name(name) => return self.rule_name(name, reads),
            ExprKind::Unary(_, value) => return self.rule_part(value, reads),
            ExprKind::Binary { left, right, .. } => {
                let left = self.rule_part(left, reads);
                return self.rule_part(right, reads).and(left);
            }
            ExprKind::Call { name, arguments } => {
                self.rule_call(name)?;
                return self.rule_parts(arguments, reads);
            }
            ExprKind::Method {
                target,
                name,
                arguments,
            } => {
                // the first step of a chain that no rule can have says enough
                self.rule_part(target, reads)?;
                self.rule_call(name)?;
                return self.rule_parts(arguments, reads);
            }
            ExprKind::Case { .. } => "a case with values inside",
            ExprKind::Field { .. } => "a field",
            ExprKind::Index { .. } | ExprKind::List(_) => "a list",
            ExprKind::Tuple(_) => "a point or a tuple",
            ExprKind::Try { value, .. } => {
                self.rule_part(value, reads)?;
                "a step that can fail"
            }
            ExprKind::If { .. } => {
                return Err(self.not_in_rule(
                    expr.span,
                    "an `if`",
                    "write `!lid || height > 5mm` for what has to hold only with a lid",
                ));
            }
            ExprKind::Match { .. } => "a `match`",
            ExprKind::For(_) => "a loop",
            ExprKind::Block(_) => "a block",
            ExprKind::Return(_) => "a `return`",
        };
        Err(self.not_in_rule(expr.span, what, WHAT_FITS))
    }

    fn rule_parts(&mut self, arguments: &[Argument], reads: &mut Reads) -> Result<(), Told> {
        let mut all = Ok(());
        for argument in arguments {
            // each one is looked at, so that all mistakes are told at once
            all = self.rule_part(&argument.value, reads).and(all);
        }
        all
    }

    fn rule_name(&mut self, name: &Name, reads: &mut Reads) -> Result<(), Told> {
        let what = format!("`{}`", name.text);
        match self.globals.get(&name.text).map(|global| &global.item) {
            Some(GlobalItem::Input(at)) => {
                let at = *at;
                if !reads.iter().any(|(own, _)| *own == at) {
                    reads.push((at, name.span));
                }
                Ok(())
            }
            Some(GlobalItem::Let(binding)) => {
                let value = self.slice(binding.value.span);
                let hint = if value.len() <= 40 && !value.contains('\n') {
                    format!(
                        "a rule reads inputs alone. Write the value of `{}` in its place, which is `{value}`",
                        name.text
                    )
                } else {
                    WHAT_FITS.into()
                };
                Err(self.not_in_rule(name.span, &format!("the `let` {what}"), &hint))
            }
            None if &*name.text == "printer"
                || &*name.text == "None"
                || self.registry.constant_named(&name.text).is_some() =>
            {
                Err(self.not_in_rule(name.span, &what, WHAT_FITS))
            }
            // the types come next, and tell what is like it
            None => Ok(()),
        }
    }

    fn rule_call(&mut self, name: &Name) -> Result<(), Told> {
        let own = &*name.text;
        let of_model = self.functions.contains(&name.text) || self.types.contains(&name.text);
        let is_known = core::find(own).is_some()
            || self.registry.named(own).next().is_some()
            || matches!(own, "Some" | "Ok" | "Err" | "dbg");
        if of_model || is_known && !PLAIN.contains(&own) {
            let what = format!("`{own}(..)`");
            return Err(self.not_in_rule(name.span, &what, WHAT_FITS));
        }
        Ok(())
    }

    fn not_in_rule(&mut self, span: Span, what: &str, hint: &str) -> Told {
        let message = format!("a rule is known before the model runs, and cannot have {what}");
        self.tell(Diagnostic::new(ErrorCode::BadRule, span, message).hint(hint))
    }

    /// Checks a rule whose parts are all allowed
    pub(super) fn rule(&mut self, rule: &Rule, reads: Reads) -> Result<ProgramRule, Told> {
        let condition = &rule.condition;
        for (at, span) in &reads {
            // the declaration has told what is wrong with it
            let input = self.inputs[*at].as_ref().ok_or(Told)?;
            if matches!(input.kind, InputKind::File(_)) {
                let what = format!("the file `{}`", input.name);
                return Err(self.not_in_rule(*span, &what, WHAT_FITS));
            }
        }
        let (code, body) = self.in_body(Faults::EndTheRun, |own| {
            own.value_of(condition, &Type::Truth, "a rule")
        });
        let holds = bool::known(framed(code.ok_or(Told)?, body.places)).ok_or(Told)?;
        if reads.is_empty() {
            let message = "this rule reads no input, so no caller can keep to it or break it";
            let problem = Diagnostic::new(ErrorCode::BadRule, condition.span, message);
            return Err(
                self.tell(problem.hint("compare inputs, as in `require diameter > 2 * wall`"))
            );
        }
        Ok(ProgramRule {
            text: self.in_one_line(condition.span),
            reason: rule.reason.clone(),
            span: condition.span,
            inputs: reads.into_iter().map(|(at, _)| at).collect(),
            holds,
        })
    }

    /// The text of a place without its comments and line breaks
    fn in_one_line(&self, span: Span) -> String {
        let text = self.slice(span);
        let comments = lex(text, 0).comments.into_iter().rev();
        let text = comments.fold(text.to_string(), |mut text, comment| {
            text.replace_range(comment.span.range(), "");
            text
        });
        let lines: Vec<&str> = text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect();
        lines.join(" ")
    }

    /// Refuses a model that breaks its own rules before a caller changes anything
    pub(super) fn defaults_keep(&mut self, rules: &[ProgramRule], inputs: &[ProgramInput]) {
        let values: Vec<_> = inputs
            .iter()
            .map(|input| input.parse(&input.default).ok())
            .collect();
        let told: Vec<Diagnostic> = match judge(rules, inputs, &values, &self.global_places) {
            Ok(()) => return,
            Err(Unfit::NoAnswer(problems)) => problems,
            Err(Unfit::Broken(broken)) => broken
                .iter()
                .map(|own| {
                    let hint = format!("change the default of {}, or the rule", own.names());
                    own.told(&rules[own.rule], ErrorCode::BadRule, "the defaults")
                        .hint(hint)
                })
                .collect(),
        };
        self.problems.extend(told);
    }
}
