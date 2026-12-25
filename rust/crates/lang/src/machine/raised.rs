//! Failures, followed from the step that had one to whoever answers for it
//!
//! The checker refuses a failure that no line reads, and it cannot see a line that does not run: a `?` in the other branch, a loop
//! without rounds, or `all[1]?` beside a failed `all[0]`. So the machine knows who has each failure, and a run ends with a warning for
//! each one that nobody answered

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::fmt;
use std::rc::Rc;

use bloodcad::Fault;

use super::made::Text;
use super::{Flow, Machine, Stop};
use crate::diagnostic::{Code as ErrorCode, Diagnostic};
use crate::hint::without_noise;
use crate::kinds::Variant;
use crate::source::Span;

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
    /// The model has it as a `Fault`, or gave it up by a name with `_`. So it has heard of it
    Model,
    /// It lies in a `Result` that nobody has looked into
    Value,
    /// It is on its way out of a function, whose caller gets it as a `Result` again
    Stop,
}

/// One failure, which all copies of its value share
struct Failure {
    cause: Cause,
    holder: Cell<Holder>,
    is_printed: Cell<bool>,
    is_listed: Cell<bool>,
    // the way to the place where it became a value last, which is where an answer is missing
    way: RefCell<Calls>,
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
                is_printed: Cell::new(false),
                is_listed: Cell::new(false),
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
    pub fn into_value(self, machine: &mut Machine, span: Span) -> Flow<Variant> {
        self.failure.holder.set(Holder::Value);
        self.failure.way.replace(Rc::clone(&self.calls));
        if !self.failure.is_listed.replace(true) {
            // the list of them grows like one of the model
            machine.elements(1, span)?;
            machine.failures.add(&self);
        }
        Ok(Variant::of(Variant::ERR, self))
    }

    /// The end of the function that runs
    pub fn into_stop(self) -> Box<Stop> {
        self.failure.holder.set(Holder::Stop);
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
    listed: Vec<Raised>,
    next_look: usize,
}

/// What a run has to say of one place
struct Place<'f> {
    first: &'f Raised,
    count: usize,
}

impl Failures {
    fn add(&mut self, own: &Raised) {
        if self.listed.len() >= self.next_look.max(FEW) {
            // one with an answer comes back only through somebody who still has it
            self.listed.retain(|own| {
                own.failure.holder.get() == Holder::Value || Rc::strong_count(&own.failure) > 1
            });
            self.next_look = self.listed.len() * 2;
        }
        self.listed.push(own.clone());
    }

    /// A warning for each place whose failures nobody answered, in the order of the text
    pub fn unanswered(&self) -> Vec<Diagnostic> {
        let mut places: BTreeMap<Span, Place<'_>> = BTreeMap::new();
        for own in &self.listed {
            if own.failure.holder.get() == Holder::Value {
                let place = places.entry(own.span).or_insert(Place {
                    first: own,
                    count: 0,
                });
                place.count += 1;
            }
        }
        let mut told: Vec<Diagnostic> = places.values().take(MOST_TOLD).map(Place::told).collect();
        if let Some(span) = places.keys().nth(MOST_TOLD) {
            let more = places.len() - MOST_TOLD;
            let message = format!("steps at {more} more places failed, and nothing answered them");
            told.push(
                Diagnostic::new(ErrorCode::UnansweredFailure, *span, message)
                    .hint("the first of these places is this one")
                    .warning(),
            );
        }
        told
    }
}

impl Place<'_> {
    fn told(&self) -> Diagnostic {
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
        let message = format!("this step failed, and {answer}: {reason}{more}");
        let mut problem = Diagnostic::new(ErrorCode::UnansweredFailure, self.first.span, message)
            .hint("write `?` behind it on every way, `match` it, or give it a name with `_` in front if a failure does not matter")
            .warning();
        for (function, call) in self.first.failure.way.borrow().iter() {
            problem = problem.note(*call, format!("in `{function}`, called here"));
        }
        problem
    }
}
