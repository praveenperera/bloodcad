//! From a text to all that a run says

use std::collections::BTreeSet;

use std::rc::Rc;

use crate::answer::{Answer, Case, Problem};
use crate::check::check;
use crate::code::{Input, Program};
use crate::eval::{Machine, Stop};
use crate::host::Host;
use crate::lexer::{self, Refusal, Span, Word};
use crate::parser::parse;
use crate::shapes::{Thing, Verdict};
use crate::show;
use crate::types::{PLAIN, Ty};
use crate::units::{self, NUMBER};
use crate::value::Value;

/// How much an answer says
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// All of it
    Whole,
    /// It took for granted that calls of the product go well which it cannot work out. A fault of one of those would end
    /// the run earlier
    Guessed,
    /// It met a choice that depends on such a call, and stopped there. What it says up to there holds
    Stopped,
}

/// An answer of this evaluator
#[derive(Clone, Debug)]
pub struct Told {
    /// What the run says
    pub answer: Answer,
    /// How far that goes
    pub reach: Reach,
    /// What the design has to hold, with what a report has to say about it
    pub asked: Vec<(String, Verdict)>,
    /// Whether the check lets it run
    pub runs: bool,
    /// Steps, elements and letters that the run used
    pub used: [u64; 3],
    /// Whether those depend on something that this evaluator cannot know
    pub rough: bool,
    /// The inputs that are numbers, with their types: the default, and the range
    pub inputs: Vec<Asked>,
    /// The calls of the product whose value it cannot know
    pub open: BTreeSet<(usize, usize)>,
    /// `ensure` calls whose condition it cannot know
    pub open_checks: BTreeSet<(usize, usize)>,
    /// Whether the program declares a `File` or `Font` input
    pub has_file_input: bool,
    /// Exact, rough and unknown pieces for each `dbg` line in `answer.log`
    pub log_pieces: Vec<Vec<show::Piece>>,
}

/// An input that is a number, as the program has it
#[derive(Clone, Debug)]
pub struct Asked {
    /// Its name
    pub name: String,
    /// What it is
    pub ty: Ty,
    /// The value in the program
    pub default: f64,
    /// Both ends of its range
    pub range: Option<(f64, f64)>,
}

fn problem(own: &Refusal, error: bool) -> Problem {
    Problem {
        error,
        code: own.code.into(),
        start: own.at.start,
        end: own.at.end,
        size: None,
        message: own.why.clone(),
    }
}

/// Runs a program
///
/// The tree of a deep program needs a large stack, which the caller has to have. See [`on_large_stack`]
pub fn ask(case: &Case, host: &Host) -> Told {
    let mut told = Told {
        answer: Answer::default(),
        reach: Reach::Whole,
        asked: Vec::new(),
        runs: false,
        used: [0; 3],
        rough: false,
        inputs: Vec::new(),
        open: BTreeSet::new(),
        open_checks: BTreeSet::new(),
        has_file_input: false,
        log_pieces: Vec::new(),
    };
    let file = match parse(&case.text) {
        Ok(file) => file,
        Err(refused) => {
            told.answer.problems.push(problem(&refused, true));
            return told;
        }
    };
    let (program, warnings) = check(&case.text, &file, host);
    let warnings = warnings.iter().map(|own| problem(own, false));
    told.answer.problems.extend(warnings);
    let program = match program {
        Ok(program) => program,
        Err(refused) => {
            let refused = refused.iter().map(|own| problem(own, true));
            told.answer.problems.extend(refused);
            return told;
        }
    };
    told.has_file_input = program
        .inputs
        .iter()
        .any(|own| matches!(&own.ty, Ty::Shape(name) if name == "File" || name == "Font"));
    let mut machine = Machine::new(&program, case.limits);
    let inputs = match inputs(&program, &case.sizes, &mut told.inputs) {
        Ok(inputs) => inputs,
        Err(problems) => {
            told.answer.problems.extend(problems);
            return told;
        }
    };
    told.runs = true;
    let end = machine.take(inputs).and_then(|()| machine.run());
    told.used = machine.used;
    told.rough = machine.rough;
    told.open = std::mem::take(&mut machine.open);
    told.open_checks = std::mem::take(&mut machine.open_checks);
    if machine.guessed {
        told.reach = Reach::Guessed;
    }
    let log = std::mem::take(&mut machine.log).into_iter();
    for (at, text, pieces) in log {
        told.answer.log.push((at.start, at.end, text));
        told.log_pieces.push(pieces);
    }
    // a design does not come out of a failed check. A run that ends by something else has its error already
    let ends = end.is_ok();
    for (start, end, is_check) in machine.unanswered() {
        let error = is_check && ends;
        told.answer.problems.push(Problem {
            error,
            code: if error {
                "unanswered_check"
            } else {
                "unanswered_failure"
            }
            .into(),
            start,
            end,
            size: None,
            message: "nobody answers for this failure".into(),
        });
    }
    let is_refused = told.answer.problems.iter().any(|own| own.error);
    let mut refuse = |code: String, at: Span, message: String| {
        told.answer.problems.push(Problem {
            error: true,
            code,
            start: at.start,
            end: at.end,
            size: None,
            message,
        });
    };
    match end {
        Ok(_) if is_refused => {}
        Ok(design) => {
            told.answer.made = true;
            if let Value::Thing(own) = design
                && let Thing::Design(own) = &*own
            {
                told.answer.parts.clone_from(&own.parts);
                told.asked.clone_from(&own.asked);
            }
        }
        Err(Stop::Fault(own)) => {
            let reason = own.reason.as_deref().unwrap_or_default();
            refuse(small(&own.code), own.at, reason.into());
        }
        Err(Stop::End(code, at)) => refuse(code.into(), at, String::new()),
        Err(Stop::CannotTell(_)) => told.reach = Reach::Stopped,
        Err(Stop::Return(_)) => unreachable!("a value outside of functions returns nothing"),
    }
    told
}

/// Does something with room for deep trees
///
/// # Panics
///
/// Panics when the system gives no thread, or when the work panics
pub fn on_large_stack<T: Send>(work: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|scope| {
        let thread = std::thread::Builder::new()
            .stack_size(1 << 30)
            .spawn_scoped(scope, work)
            .expect("a thread");
        match thread.join() {
            Ok(own) => own,
            Err(own) => std::panic::resume_unwind(own),
        }
    })
}

/// `NothingLeft` as an error writes it
fn small(code: &str) -> String {
    let mut own = String::new();
    for letter in code.chars() {
        if letter.is_uppercase() && !own.is_empty() {
            own.push('_');
        }
        own.extend(letter.to_lowercase());
    }
    own
}

/// The value of each input: the default, or what the caller says
fn inputs(
    program: &Program,
    sizes: &[String],
    asked: &mut Vec<Asked>,
) -> Result<Vec<Value>, Vec<Problem>> {
    let mut problems = Vec::new();
    let mut machine = Machine::new(program, crate::answer::Limits::default());
    let mut values = Vec::new();
    let mut ranges = Vec::new();
    for own in &program.inputs {
        let mut work = |node| match machine.value(node, &mut Vec::new()) {
            Ok(own) => own,
            Err(Stop::End(code, at)) => {
                problems.push(problem(&Refusal::new(code, at, ""), true));
                Value::Unknown
            }
            Err(_) => Value::Unknown,
        };
        let default = work(&own.default);
        let range = own
            .range
            .as_ref()
            .map(|(low, high)| (work(low), work(high)));
        if let Some((low, high)) = &range
            && let (Some(low), Some(high)) = (measure(low), measure(high))
        {
            let is_negative =
                own.ty == Ty::Text && matches!(range, Some((Value::Whole(low, _), _)) if low < 0);
            let (first, last) = own.range.as_ref().expect("it has a range");
            if low > high || is_negative {
                let at = first.at.to(last.at);
                problems.push(problem(&Refusal::new("bad_input", at, "no range"), true));
            } else if !is_inside(&default, &range) {
                let at = own.default.at;
                problems.push(problem(&Refusal::new("bad_input", at, "outside"), true));
            }
        }
        if (own.ty == Ty::Int || own.ty.powers().is_some())
            && let Some(default) = measure(&default)
        {
            let range = range.as_ref();
            asked.push(Asked {
                name: own.name.clone(),
                ty: own.ty.clone(),
                default,
                range: range.and_then(|(low, high)| Some((measure(low)?, measure(high)?))),
            });
        }
        values.push(default);
        ranges.push(range);
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    // a model that breaks its own rules is refused whatever the caller says
    judge(program, &values, "bad_rule")?;
    let mut given = vec![false; values.len()];
    for size in sizes {
        let (name, text) = size.split_once('=').unwrap_or((size, ""));
        let mut refuse = |code: &str, has_name: bool| {
            problems.push(Problem {
                error: true,
                code: code.into(),
                start: 0,
                end: 0,
                size: has_name.then(|| size.clone()),
                message: String::new(),
            });
        };
        let Some(at) = program.inputs.iter().position(|own| own.name == name) else {
            refuse("unknown_size", false);
            continue;
        };
        if std::mem::replace(&mut given[at], true) {
            refuse("duplicate_argument", false);
            continue;
        }
        match written(text, &program.inputs[at], program) {
            Ok(own) if is_inside(&own, &ranges[at]) => values[at] = own,
            Ok(_) => refuse("size_out_of_range", true),
            Err(code) => refuse(code, true),
        }
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    judge(program, &values, "broken_rule")?;
    Ok(values)
}

/// Holds the rules against the inputs. One without an answer counts only if none is broken
fn judge(program: &Program, values: &[Value], code: &'static str) -> Result<(), Vec<Problem>> {
    let (mut broken, mut unanswered) = (Vec::new(), Vec::new());
    for rule in &program.rules {
        let mut machine = Machine::new(program, crate::answer::Limits::default());
        machine.inputs = values.to_vec();
        match machine.value(rule, &mut Vec::new()) {
            Ok(Value::Bool(false)) => {
                broken.push(problem(
                    &Refusal::new(code, rule.at, "a rule is broken"),
                    true,
                ));
            }
            Err(Stop::End(code, at)) => {
                unanswered.push(problem(
                    &Refusal::new(code, at, "a rule has no answer"),
                    true,
                ));
            }
            _ => {}
        }
    }
    let told = if broken.is_empty() {
        unanswered
    } else {
        broken
    };
    if told.is_empty() { Ok(()) } else { Err(told) }
}

/// What a range counts: the size, or the letters of a text
pub fn measure(value: &Value) -> Option<f64> {
    match value {
        Value::Whole(own, _) => Some(*own as f64),
        Value::Size(own, _, _) => Some(*own),
        Value::Text(own, _) => Some(own.chars().count() as f64),
        _ => None,
    }
}

fn is_inside(value: &Value, range: &Option<(Value, Value)>) -> bool {
    let Some((low, high)) = range else {
        return true;
    };
    match (measure(value), measure(low), measure(high)) {
        (Some(own), Some(low), Some(high)) => low <= own && own <= high,
        _ => true,
    }
}

/// A size as the caller writes it: a number with its unit, a word, or the letters of a text as they are
fn written(text: &str, input: &Input, program: &Program) -> Result<Value, &'static str> {
    const UNREADABLE: &str = "unreadable_size";
    match &input.ty {
        Ty::Text => return Ok(Value::text(text)),
        Ty::Shape(_) => return Ok(Value::Unknown),
        Ty::Bool => {
            return match text {
                "true" => Ok(Value::Bool(true)),
                "false" => Ok(Value::Bool(false)),
                _ => Err(UNREADABLE),
            };
        }
        Ty::Enum(which) => {
            let cases = program.enums[*which].cases.iter();
            let wanted = text.strip_prefix('.').unwrap_or(text).to_lowercase();
            let mut cases = cases.map(|own| own.name.to_lowercase());
            let case = cases.position(|own| own == wanted).ok_or(UNREADABLE)?;
            return Ok(Value::Case(*which, case, Rc::new(Vec::new())));
        }
        _ => {}
    }
    number(text, &input.ty)
}

/// A number or a quantity as the caller writes it
pub fn number(text: &str, ty: &Ty) -> Result<Value, &'static str> {
    const UNREADABLE: &str = "unreadable_size";
    let (sign, rest) = match text.strip_prefix('-') {
        Some(rest) => (-1.0, rest),
        None => (1.0, text),
    };
    if rest.contains('_') {
        return Err(UNREADABLE);
    }
    // a space may stand before the unit here
    let rest: String = rest.split(' ').collect();
    let words = lexer::words(&rest).map_err(|_| UNREADABLE)?;
    let words: Vec<&Word> = words
        .iter()
        .map(|own| &own.word)
        .filter(|own| !matches!(own, Word::End))
        .collect();
    let (count, powers, rough) = match words[..] {
        [Word::Whole(own)] => {
            if *ty == Ty::Int {
                return Ok(Value::Whole(if sign < 0.0 { -*own } else { *own }, false));
            }
            (*own as f64, NUMBER, false)
        }
        [Word::Number(own)] => (*own, NUMBER, false),
        [Word::Size(own, unit)] => (
            *own,
            unit.powers,
            !matches!(unit.factor, units::Factor::Exact(..)),
        ),
        _ => return Err(UNREADABLE),
    };
    let own = match ty {
        Ty::Int => return Err(UNREADABLE),
        own if *own == PLAIN => NUMBER,
        own => own.powers().ok_or(UNREADABLE)?,
    };
    if own == powers || (powers == NUMBER && count == 0.0) {
        Ok(Value::Size(sign * count + 0.0, own, rough))
    } else if powers == NUMBER && units::KINDS.iter().any(|kind| kind.1 == own) {
        Err("missing_unit")
    } else {
        Err("unit_mismatch")
    }
}
