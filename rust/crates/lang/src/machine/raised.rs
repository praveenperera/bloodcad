//! Failures, followed from the step that had one to whoever answers for it
//!
//! The checker refuses a failure that no line reads, and it cannot see a line that does not run: a `?` in the other branch, a loop
//! without rounds, or `all[1]?` beside a failed `all[0]`. So the machine knows who has each failure, and a run ends with a problem for
//! each one that nobody answered: an error for a check such as `ensure`, which has nothing else to tell than that the model is wrong,
//! and a warning for a step that would have made a value, as a model may try several and need one

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::fmt;
use std::rc::Rc;

use feruscad::Fault;

use super::made::Text;
use super::{Flow, Machine, Stop};
use crate::diagnostic::{Code as ErrorCode, Diagnostic};
use crate::hint::without_noise;
use crate::kinds::Variant;
use crate::source::Span;
use crate::types::Type;

#[cfg(test)]
mod tests;

/// The most places that a run tells one by one
const MOST_TOLD: usize = 20;

/// With fewer failures than this, a look through all of them saves nothing
const FEW: usize = 1024;

/// What a fault is about
pub enum Cause {
    /// A step of the SDK gave nothing
    Step(Fault),
    /// The model refused something by itself
    Own(Text),
}

/// What is wrong, for a person to read
impl fmt::Display for Cause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Step(fault) => write!(f, "{}: {}", fault.subject, fault.reason),
            Self::Own(reason) => f.write_str(reason.letters()),
        }
    }
}

/// The functions around a step with the places of their calls, the innermost first
type Calls = Rc<[(Rc<str>, Span)]>;

/// Who has a failure, and so who has to answer for it
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Holder {
    /// The model has it as a `Fault`, or gave it up by a name such as `_other`. So it has heard of it
    Model,
    /// It lies in a `Result` that nobody has looked into, since the run gave out this number
    Value { since: u64 },
    /// It is on its way out of a function, whose caller gets it as a `Result` again. The number stays if it had one
    Stop { since: Option<u64> },
}

/// What a `Result` with a failure would hold without it
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wanted {
    /// A value. Another step may have made the one that the model needs
    Value,
    /// Nothing, as with `ensure`. So the failure is all that there is to know
    Nothing,
}

impl Wanted {
    /// By the type of the value
    pub fn of(ty: &Type) -> Self {
        match ty {
            Type::Nothing => Self::Nothing,
            _ => Self::Value,
        }
    }
}

/// How far a run came
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ran {
    /// To its end, so no line behind can answer a failure
    Through,
    /// To a step that ended it
    UpToAnError,
}

/// One failure, which all copies of its value share
struct Failure {
    cause: Cause,
    holder: Cell<Holder>,
    // of the `Result` that it became a value in last
    wanted: Cell<Wanted>,
    is_printed: Cell<bool>,
    // the way to the place where it became a value last, which is where an answer is missing
    way: RefCell<Calls>,
}

impl Failure {
    /// Whether it needs an answer since this number, also while it is on its way to a caller
    fn waits_since(&self, number: u64) -> bool {
        match self.holder.get() {
            Holder::Model => false,
            Holder::Value { since } => since == number,
            Holder::Stop { since } => since == Some(number),
        }
    }
}

/// A fault with the places in the source that led to it
#[derive(Clone)]
pub struct Raised {
    failure: Rc<Failure>,
    /// The call that failed
    pub span: Span,
    /// The way that it took
    pub calls: Calls,
}

impl Raised {
    /// A fault of the call at a place
    pub fn new(cause: Cause, span: Span) -> Self {
        let calls: Calls = [].into();
        Self {
            failure: Rc::new(Failure {
                cause,
                holder: Cell::new(Holder::Model),
                wanted: Cell::new(Wanted::Value),
                is_printed: Cell::new(false),
                way: RefCell::new(Rc::clone(&calls)),
            }),
            span,
            calls,
        }
    }

    /// What went wrong
    pub fn cause(&self) -> &Cause {
        &self.failure.cause
    }

    /// The same as the caller of a function sees it
    pub fn through(self, function: &Rc<str>, call: Span) -> Self {
        let calls = self
            .calls
            .iter()
            .cloned()
            .chain([(Rc::clone(function), call)])
            .collect();
        Self { calls, ..self }
    }

    /// The `Err` of a `Result`. Whoever gets it has to answer for it, also where a line before had looked at the fault
    pub fn into_value(self, wanted: Wanted, machine: &mut Machine, span: Span) -> Flow<Variant> {
        let since = match self.failure.holder.get() {
            Holder::Value { since } | Holder::Stop { since: Some(since) } => since,
            Holder::Model | Holder::Stop { since: None } => {
                // the list of them grows like one of the model
                machine.elements(1, span)?;
                machine.failures.add(&self)
            }
        };
        self.failure.holder.set(Holder::Value { since });
        self.failure.wanted.set(wanted);
        self.failure.way.replace(Rc::clone(&self.calls));
        Ok(Variant::of(Variant::ERR, self))
    }

    /// The end of the function that runs
    pub fn into_stop(self) -> Box<Stop> {
        let since = match self.failure.holder.get() {
            Holder::Value { since } => Some(since),
            Holder::Stop { since } => since,
            Holder::Model => None,
        };
        self.failure.holder.set(Holder::Stop { since });
        Box::new(Stop::Fail(self))
    }

    /// The model has looked at it, or has said that it does not matter
    pub fn mark_answered(&self) {
        self.failure.holder.set(Holder::Model);
    }

    /// `dbg` has shown it, which answers nothing
    pub fn mark_printed(&self) {
        self.failure.is_printed.set(true);
    }
}

/// The failures of a run that may still need an answer
#[derive(Default)]
pub struct Failures {
    // by their numbers, as the list is thinned out from time to time. One that had an answer and came back is in it anew
    listed: Vec<(u64, Raised)>,
    count: u64,
    next_look: usize,
}

/// What a run has to say of one place
struct Place<'f> {
    first: &'f Raised,
    count: usize,
}

/// The places with failures of one kind, in the order of the text
#[derive(Default)]
struct Told<'f>(BTreeMap<Span, Place<'f>>);

impl Failures {
    /// Puts one in the list, and gives the number that its holder has from now on
    fn add(&mut self, own: &Raised) -> u64 {
        if self.listed.len() >= self.next_look.max(FEW) {
            self.listed
                .retain(|(since, own)| own.failure.waits_since(*since));
            self.next_look = self.listed.len() * 2;
        }
        let since = self.count;
        self.listed.push((since, own.clone()));
        self.count += 1;
        since
    }

    /// How many a run had so far
    pub fn count(&self) -> u64 {
        self.count
    }

    /// Forgets those behind the first ones, except the one that comes out of the function that made them
    pub fn keep_first(&mut self, count: u64, out: &Raised) {
        let start = self.listed.partition_point(|(since, _)| *since < count);
        let mut coming_out = None;
        for (since, own) in self.listed.drain(start..) {
            if !own.failure.waits_since(since) {
                continue;
            }
            if Rc::ptr_eq(&own.failure, &out.failure) {
                coming_out = Some((since, own));
            } else {
                // whoever has its fault from before may make a `Result` of it again, which then counts anew
                own.mark_answered();
            }
        }
        self.listed.extend(coming_out);
    }

    /// A problem for each place whose failures nobody answered. Those of checks come first, and are errors if the run came to its end:
    /// before that, a line that did not run any more could have answered them
    pub fn unanswered(&self, ran: Ran) -> Vec<Diagnostic> {
        let (mut checks, mut steps) = (Told::default(), Told::default());
        for (since, own) in &self.listed {
            if own.failure.holder.get() != (Holder::Value { since: *since }) {
                continue;
            }
            match (own.failure.wanted.get(), ran) {
                (Wanted::Nothing, Ran::Through) => checks.add(own),
                _ => steps.add(own),
            }
        }
        let checks = checks.problems(
            ErrorCode::UnansweredCheck,
            "check",
            "write `?` behind it, so that the run ends there and says why. If it counts only on some way, as inside of an `if`, make it there. A name such as `_fits` says that it does not matter, which `_` alone does not",
        );
        let steps = steps.problems(
            ErrorCode::UnansweredFailure,
            "step",
            "write `?` behind it on every way, `match` it, or give it a name such as `_other` if a failure does not matter, which `_` alone does not say",
        );
        checks.chain(steps.map(Diagnostic::warning)).collect()
    }
}

impl<'f> Told<'f> {
    fn add(&mut self, own: &'f Raised) {
        let new = Place {
            first: own,
            count: 0,
        };
        self.0.entry(own.span).or_insert(new).count += 1;
    }

    /// One for each of the first places, and one for all others together
    fn problems(
        &self,
        code: ErrorCode,
        what: &'static str,
        hint: &'static str,
    ) -> impl Iterator<Item = Diagnostic> {
        let first = self.0.values().take(MOST_TOLD);
        let first = first.map(move |place| place.told(code, what).hint(hint));
        let rest = self.0.keys().nth(MOST_TOLD).map(|span| {
            let more = self.0.len() - MOST_TOLD;
            let message =
                format!("{what}s at {more} more places failed, and nothing answered them");
            Diagnostic::new(code, *span, message).hint("the first of these places is this one")
        });
        first.chain(rest)
    }
}

impl Place<'_> {
    fn told(&self, code: ErrorCode, what: &str) -> Diagnostic {
        let reason = without_noise(&self.first.cause().to_string());
        let answer = if self.first.failure.is_printed.get() {
            "it was printed, but never answered"
        } else {
            "nothing answered it"
        };
        let more = match self.count - 1 {
            0 => String::new(),
            1 => ". The same place failed once more".to_string(),
            more => format!(". The same place failed {more} more times"),
        };
        let message = format!("this {what} failed, and {answer}: {reason}{more}");
        let mut problem = Diagnostic::new(code, self.first.span, message);
        for (function, call) in self.first.failure.way.borrow().iter() {
            problem = problem.note(*call, format!("in `{function}`, called here"));
        }
        problem
    }
}
