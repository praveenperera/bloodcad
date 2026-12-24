//! What a running model has: its variables, its budget and its ways to stop

mod made;

use std::fmt;
use std::rc::Rc;
use std::time::{Duration, Instant};

use bloodcad::{Fault, Printer};

use crate::diagnostic::{Code as ErrorCode, Diagnostic};
use crate::kinds::Banks;
use crate::place::Places;
use crate::source::Span;

pub use self::made::{Elements, GrowingList, GrowingText, Text};

/// The value of a step, or why there is none
pub type Flow<T> = Result<T, Box<Stop>>;

/// Why a step has no value
pub enum Stop {
    /// `?` met a fault. It ends the function, whose caller gets it as `Err`
    Fail(Raised),
    /// The whole run ends. A model cannot catch it
    Halt(Diagnostic),
}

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
            Self::Own(reason) => f.write_str(reason),
        }
    }
}

/// A fault with the places in the source that led to it
#[derive(Clone)]
pub struct Raised {
    /// What went wrong
    pub cause: Rc<Cause>,
    /// The call that failed
    pub span: Span,
    /// The functions around it with the places of their calls, the innermost first
    pub calls: Rc<[(Rc<str>, Span)]>,
}

impl Raised {
    /// A fault of the call at a place
    pub fn new(cause: Cause, span: Span) -> Self {
        Self {
            cause: Rc::new(cause),
            span,
            calls: [].into(),
        }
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
}

/// How much a run may use. Every limit ends in an error of its own
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Calls and rounds of loops
    pub steps: u64,
    /// Elements of all lists together that a run makes
    pub elements: u64,
    /// Characters of all texts together that a run makes
    pub letters: u64,
    /// Triangles of any one solid
    pub triangles: usize,
    /// Time for all of it, geometry included
    pub time: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            steps: 2_000_000,
            elements: 1_000_000,
            letters: 10_000_000,
            triangles: 4_000_000,
            time: Duration::from_secs(120),
        }
    }
}

/// A running model
pub struct Machine {
    /// Variables of the function that runs
    pub frame: Banks,
    /// Inputs and values of the outermost level
    pub globals: Banks,
    /// The printer of the caller. What is known while a file is checked has none
    pub printer: Option<Printer>,
    log: Vec<(Span, String)>,
    limits: Limits,
    left: Limits,
    end: Instant,
}

impl Machine {
    /// Before its first step
    pub fn new(limits: Limits, globals: &Places, printer: Option<Printer>) -> Self {
        let end = Instant::now() + limits.time;
        Self {
            frame: Banks::default(),
            globals: globals.empty(),
            printer,
            log: Vec::new(),
            limits,
            left: limits,
            end,
        }
    }

    /// Runs with another frame in the place of this one
    pub fn within<T>(&mut self, frame: Banks, run: impl FnOnce(&mut Self) -> T) -> T {
        let before = std::mem::replace(&mut self.frame, frame);
        let result = run(self);
        self.frame = before;
        result
    }

    /// Prints a line for `dbg`, and pays for its letters
    pub fn print(&mut self, line: String, span: Span) -> Flow<()> {
        self.letters(line.len(), span)?;
        self.log.push((span, line));
        Ok(())
    }

    /// What `dbg` printed
    pub fn into_log(self) -> Vec<(Span, String)> {
        self.log
    }

    /// Pays for a call or a round of a loop
    pub fn step(&mut self, span: Span) -> Flow<()> {
        let Some(left) = self.left.steps.checked_sub(1) else {
            let message = format!("the model takes more than {} steps", self.limits.steps);
            return halt(
                Diagnostic::new(ErrorCode::TooManySteps, span, message)
                    .hint("make the ranges of the loops around this place smaller"),
            );
        };
        self.left.steps = left;
        // reading the clock costs more than a step
        if left % 1024 == 0 && Instant::now() > self.end {
            let message = format!("the model takes more than {} s", self.limits.time.as_secs());
            return halt(
                Diagnostic::new(ErrorCode::TooManySteps, span, message)
                    .hint("make the ranges of the loops around this place smaller"),
            );
        }
        Ok(())
    }

    /// Pays for new elements. A list does this by itself, so it is only for what else holds elements
    pub fn elements(&mut self, count: usize, span: Span) -> Flow<()> {
        let Some(left) = self.left.elements.checked_sub(count as u64) else {
            let message = format!(
                "the lists of the model have more than {} elements in all",
                self.limits.elements
            );
            return halt(
                Diagnostic::new(ErrorCode::ListTooLong, span, message)
                    .hint("make the ranges of the loops around this place smaller"),
            );
        };
        self.left.elements = left;
        Ok(())
    }

    /// Pays for new letters of a text
    fn letters(&mut self, count: usize, span: Span) -> Flow<()> {
        let Some(left) = self.left.letters.checked_sub(count as u64) else {
            let message = format!(
                "the texts of the model have more than {} letters in all",
                self.limits.letters
            );
            return halt(
                Diagnostic::new(ErrorCode::TextTooLong, span, message)
                    .hint("a loop makes its text longer in each round. Give it fewer rounds"),
            );
        };
        self.left.letters = left;
        Ok(())
    }
}

/// Ends the run
pub fn halt<T>(problem: Diagnostic) -> Flow<T> {
    Err(Box::new(Stop::Halt(problem)))
}

/// Refuses a number without a finite value, so that every number of a model is one
pub fn finite(value: f64, span: Span) -> Flow<f64> {
    if value.is_finite() {
        return Ok(value);
    }
    halt(
        Diagnostic::new(ErrorCode::NotFinite, span, "this has no finite value, as after a division by zero")
            .mismatch("a finite number", if value.is_nan() { "an undefined one" } else { "an infinite one" })
            .hint("check the sizes that it comes from with `ensure(count > 0, \"reason\")?` before this step"),
    )
}

/// Refuses a whole number that a `Number` could not hold exactly
pub fn whole(value: Option<i64>, span: Span) -> Flow<i64> {
    let most = crate::lexer::MOST_INT;
    match value.filter(|value| value.unsigned_abs() <= most.unsigned_abs()) {
        Some(value) => Ok(value),
        None => halt(
            Diagnostic::new(
                ErrorCode::WholeTooLarge,
                span,
                format!("a whole number goes up to {most}"),
            )
            .hint("compute with fractions, as in `x * 1.0`"),
        ),
    }
}
