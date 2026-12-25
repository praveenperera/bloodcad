//! What a running model has: its variables, its budget and its ways to stop

mod made;
mod raised;
mod real;

use std::time::{Duration, Instant};

use bloodcad::Printer;

use crate::asks::Asks;
use crate::diagnostic::{Code as ErrorCode, Diagnostic};
use crate::hint::said_here;
use crate::kinds::Banks;
use crate::place::Places;
use crate::source::Span;

pub use self::made::{Elements, GrowingList, GrowingText, Shared, Text};
pub use self::raised::{Cause, Failures, Raised, Ran, Wanted};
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
    /// solids, maps and files. Another run in the same process counts as well, and where the system does not tell, there is no limit.
    /// The run looks at it between its steps, so it can stand above by what the last one makes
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
    pub printer: Option<Shared<Printer>>,
    /// The fits and requirements that it made
    pub asks: Asks,
    failures: Failures,
    log: Vec<(Span, String)>,
    limits: Limits,
    left: Limits,
    end: Instant,
    memory: Memory,
}

/// How many fits, requirements and failures a run had at some step
#[derive(Clone, Copy, Debug)]
pub struct Marks {
    asks: usize,
    failures: u64,
}

/// What the process takes, looked at from time to time
struct Memory {
    before: u64,
    most: u64,
    next_look: Instant,
}

impl Memory {
    /// A look takes some microseconds, so there is some time between two of them
    const LONGEST: Duration = Duration::from_millis(10);
    /// Less than this would cost more than it tells
    const SHORTEST: Duration = Duration::from_micros(100);
    /// Bytes in a millisecond, more than one thread can fill anew. So the steps up to the next look cannot fill what is left, other than
    /// one that makes more by itself, or what fits in the shortest time
    const FASTEST: u64 = 20_000_000;

    fn new(now: Instant, most: u64) -> Self {
        Self {
            before: Self::taken(),
            most,
            next_look: now + Self::until_next(most),
        }
    }

    /// How long a run may go on before the next look, with so much left
    fn until_next(left: u64) -> Duration {
        Duration::from_micros(left / (Self::FASTEST / 1000)).clamp(Self::SHORTEST, Self::LONGEST)
    }

    fn taken() -> u64 {
        memory_stats::memory_stats().map_or(0, |own| own.physical_mem as u64)
    }

    /// Whether it is time for a look and more came since the start than the run may take
    fn is_over(&mut self, now: Instant) -> bool {
        if now < self.next_look {
            return false;
        }
        let taken = Self::taken().saturating_sub(self.before);
        self.next_look = now + Self::until_next(self.most.saturating_sub(taken));
        taken > self.most
    }
}

impl Machine {
    /// Before its first step
    pub fn new(limits: Limits, globals: &Places, printer: Option<Printer>) -> Self {
        let now = Instant::now();
        Self {
            frame: Banks::default(),
            globals: globals.empty(),
            printer: printer.map(Shared::new),
            asks: Asks::default(),
            failures: Failures::default(),
            log: Vec::new(),
            limits,
            left: limits,
            end: now + limits.time,
            memory: Memory::new(now, limits.memory),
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

    /// What the run has to come back to, up to here
    pub fn marks(&self) -> Marks {
        Marks {
            asks: self.asks.count(),
            failures: self.failures.count(),
        }
    }

    /// Forgets the fits, requirements and failures since then, as the function that made them ended with this failure. Nothing else comes
    /// out of it, so nobody has them any more, and the model goes on as if it had not tried
    pub fn forget(&mut self, since: Marks, out: &Raised) {
        self.asks.keep_first(since.asks);
        self.failures.keep_first(since.failures, out);
    }

    /// A problem for each place whose failures nobody answered
    pub fn unanswered(&self, ran: Ran) -> Vec<Diagnostic> {
        self.failures.unanswered(ran)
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
    pub fn look(&mut self, span: Span) -> Flow<()> {
        let now = Instant::now();
        if now > self.end {
            let message = format!("the model takes more than {} s", self.limits.time.as_secs());
            // the start is the one that the SDK has, so both name the same way to ask for more
            let hint = said_here(
                "give the run more time, or make the ranges of the loops around this place smaller",
            );
            return halt(Diagnostic::new(ErrorCode::TooManySteps, span, message).hint(hint));
        }
        if self.memory.is_over(now) {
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
