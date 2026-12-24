//! What a running model has: its variables, its budget and its ways to stop

mod made;
mod real;

use std::fmt;
use std::rc::Rc;
use std::time::{Duration, Instant};

use bloodcad::{Fault, Printer};

use crate::asks::Asks;
use crate::diagnostic::{Code as ErrorCode, Diagnostic};
use crate::kinds::Banks;
use crate::place::Places;
use crate::source::Span;

pub use self::made::{Elements, GrowingList, GrowingText, Text};
pub use self::real::Real;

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
            Self::Own(reason) => f.write_str(reason.letters()),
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
    /// Bytes that the process takes while the run goes on, over what it had before
    ///
    /// Lists, texts and triangles have limits of their own. This one is for everything together, as a loop can keep any number of
    /// solids, maps and files. Another run in the same process counts as well, and where the system does not tell, there is no limit
    pub memory: u64,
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
            memory: 4_000_000_000,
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
    /// The fits and requirements that it made
    pub asks: Asks,
    log: Vec<(Span, String)>,
    limits: Limits,
    left: Limits,
    end: Instant,
    memory: Memory,
}

/// What the process takes, looked at from time to time
struct Memory {
    before: u64,
    next_look: Instant,
}

impl Memory {
    /// A look takes some microseconds. In the time between two of them, a run can fill some hundred megabytes at most
    const BETWEEN_LOOKS: Duration = Duration::from_millis(10);

    fn new(now: Instant) -> Self {
        Self {
            before: Self::taken(),
            next_look: now + Self::BETWEEN_LOOKS,
        }
    }

    fn taken() -> u64 {
        memory_stats::memory_stats().map_or(0, |own| own.physical_mem as u64)
    }

    /// How much came since the start, if it is time for a look
    fn look(&mut self, now: Instant) -> Option<u64> {
        if now < self.next_look {
            return None;
        }
        self.next_look = now + Self::BETWEEN_LOOKS;
        Some(Self::taken().saturating_sub(self.before))
    }
}

impl Machine {
    /// Before its first step
    pub fn new(limits: Limits, globals: &Places, printer: Option<Printer>) -> Self {
        let now = Instant::now();
        Self {
            frame: Banks::default(),
            globals: globals.empty(),
            printer,
            asks: Asks::default(),
            log: Vec::new(),
            limits,
            left: limits,
            end: now + limits.time,
            memory: Memory::new(now),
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
        self.steps(1, span)
    }

    /// Pays for a call of the SDK, which can take any time and memory
    pub fn call(&mut self, span: Span) -> Flow<()> {
        self.steps(1, span)?;
        self.look(span)
    }

    /// Pays for going through so many letters or elements
    fn walk(&mut self, count: usize, span: Span) -> Flow<()> {
        // the work of one step goes through about that many, and many short walks are work as well
        self.steps(count.div_ceil(64) as u64, span)
    }

    fn steps(&mut self, count: u64, span: Span) -> Flow<()> {
        let before = self.left.steps;
        let Some(left) = before.checked_sub(count) else {
            let message = format!("the model takes more than {} steps", self.limits.steps);
            return halt(
                Diagnostic::new(ErrorCode::TooManySteps, span, message)
                    .hint("make the ranges of the loops around this place smaller"),
            );
        };
        self.left.steps = left;
        // reading the clock costs more than a step
        if before / 1024 != left / 1024 {
            self.look(span)?;
        }
        Ok(())
    }

    /// Ends the run if its time or its memory is used up
    fn look(&mut self, span: Span) -> Flow<()> {
        let now = Instant::now();
        if now > self.end {
            let message = format!("the model takes more than {} s", self.limits.time.as_secs());
            return halt(
                Diagnostic::new(ErrorCode::TooManySteps, span, message)
                    .hint("make the ranges of the loops around this place smaller"),
            );
        }
        if self
            .memory
            .look(now)
            .is_some_and(|taken| taken > self.limits.memory)
        {
            let message = format!(
                "the model takes more than {} MB of memory",
                self.limits.memory / 1_000_000
            );
            return halt(
                Diagnostic::new(ErrorCode::TooMuchMemory, span, message).hint(
                    "keep fewer or smaller solids, maps and files in the lists around this place",
                ),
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
