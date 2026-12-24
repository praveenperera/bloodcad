//! From a file and the sizes of a caller to a design, or to all that is wrong

use std::io;
use std::panic::resume_unwind;
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use bloodcad::{Budget, Design, Printer};
use sha2::{Digest as _, Sha256};

use crate::check::{InputKind, Program, ProgramInput, check};
use crate::diagnostic::{Code as ErrorCode, Diagnostic};
use crate::host::{ReadFile as ParseFile, raised_problem};
use crate::kinds::{AnyCode, Shared, Variant};
use crate::machine::{Limits, Machine, Raised, Stop};
use crate::nearest::nearest;
use crate::place::{Step, Variable};
use crate::sdk;
use crate::source::{Source, Span};

/// The code of a checked program lies in itself as deep as its expressions, and so do its steps while it runs. The system only
/// hands out what is used
const STACK: usize = 512 << 20;

/// A path of a file that an input names
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileName<'a> {
    /// The model names it, seen from its own folder
    OfModel(&'a str),
    /// The caller names it, seen from the folder where they are
    OfCaller(&'a str),
}

/// Reads a file that an input names
pub type ReadFile<'a> = &'a (dyn Fn(FileName<'_>) -> io::Result<Vec<u8>> + Sync);

/// What a run gets from its caller
pub struct Job<'a> {
    /// The model
    pub source: &'a Source,
    /// Names and values of inputs, as in `width=80mm`
    pub sizes: &'a [(String, String)],
    /// The printer in use
    pub printer: Printer,
    /// How much the run may use
    pub limits: Limits,
    /// Reads the files that inputs name
    pub read: ReadFile<'a>,
}

/// An input of a model, for a caller to read
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputInfo {
    /// Its name
    pub name: String,
    /// What it is for
    pub doc: String,
    /// Its type as the model names it
    pub ty: String,
    /// Its value unless the caller gives another, as the caller would write it
    pub default: String,
    /// The lowest and the highest value
    pub range: Option<(String, String)>,
    /// The names to choose from
    pub choices: Vec<String>,
    /// Values at the edges of what it takes, as the caller would write them. A file has none
    pub edges: Vec<String>,
}

/// What a file declares, and what is wrong with it
#[derive(Clone, Debug, Default)]
pub struct Checked {
    /// The first lines of the file
    pub about: String,
    /// What the caller may change. Empty if the file has errors
    pub inputs: Vec<InputInfo>,
    /// Errors and warnings, in the order of the text
    pub problems: Vec<Diagnostic>,
}

impl Checked {
    /// Whether an error keeps the model from running
    pub fn is_refused(&self) -> bool {
        self.problems.iter().any(Diagnostic::is_error)
    }
}

/// A run with everything that it leaves behind
#[derive(Clone, Debug)]
pub struct Outcome {
    /// What the file declares, with the problems of the run behind those of the text
    pub checked: Checked,
    /// What the model made, unless there are errors
    pub design: Option<Design>,
    /// What `dbg` printed, with the places of the calls
    pub log: Vec<(Span, String)>,
    /// How long reading and checking the text took
    pub check_time: Duration,
    /// How long the model ran
    pub run_time: Duration,
}

/// Checks a model without running it
pub fn check_only(source: &Source) -> Checked {
    on_big_stack(|| {
        let report = check(source, &sdk::registry());
        checked(report.program.as_ref(), report.problems)
    })
}

/// Checks a model and these sizes without running it. Inputs without one of these sizes are not looked at, so nothing is said about
/// the file of a default
pub fn check_sizes(source: &Source, sizes: &[(String, String)], read: ReadFile<'_>) -> Checked {
    on_big_stack(|| {
        let report = check(source, &sdk::registry());
        let mut checked = checked(report.program.as_ref(), report.problems);
        let job = Job {
            source,
            sizes,
            printer: Printer::unmeasured(),
            limits: Limits::default(),
            read,
        };
        if let Some(Err(problems)) = report.program.map(|own| self::sizes(&own, &job)) {
            let given = problems.into_iter().filter(|own| own.argument.is_some());
            checked.problems.extend(given);
        }
        checked
    })
}

/// Checks a model, and runs it if nothing is wrong
pub fn run(job: &Job<'_>) -> Outcome {
    on_big_stack(|| {
        let start = Instant::now();
        let report = check(job.source, &sdk::registry());
        let mut outcome = Outcome {
            checked: checked(report.program.as_ref(), report.problems),
            design: None,
            log: Vec::new(),
            check_time: start.elapsed(),
            run_time: Duration::ZERO,
        };
        let Some(program) = report.program else {
            return outcome;
        };
        let start = Instant::now();
        match sizes(&program, job) {
            Ok((values, texts)) => {
                let (made, unanswered, log) = build(&program, job, values);
                outcome.log = log;
                match made {
                    Ok(design) => outcome.design = Some(design.with_inputs(texts)),
                    Err(problem) => outcome.checked.problems.push(problem),
                }
                outcome.checked.problems.extend(unanswered);
            }
            Err(problems) => outcome.checked.problems.extend(problems),
        }
        outcome.run_time = start.elapsed();
        outcome
    })
}

fn on_big_stack<T: Send>(work: impl FnOnce() -> T + Send) -> T {
    thread::scope(|scope| {
        let worker = thread::Builder::new()
            .stack_size(STACK)
            .spawn_scoped(scope, work);
        match worker.map(thread::ScopedJoinHandle::join) {
            Ok(Ok(result)) => result,
            Ok(Err(panic)) => resume_unwind(panic),
            Err(error) => panic!("the system gives no thread: {error}"),
        }
    })
}

fn checked(program: Option<&Program>, problems: Vec<Diagnostic>) -> Checked {
    let Some(program) = program else {
        return Checked {
            problems,
            ..Checked::default()
        };
    };
    let info = |input: &ProgramInput| InputInfo {
        name: input.name.to_string(),
        doc: input.doc.clone(),
        ty: input.ty.clone(),
        default: input.default.clone(),
        range: input.range(),
        choices: input.choices().iter().map(Rc::to_string).collect(),
        edges: input.edges(),
    };
    Checked {
        about: program.about.clone(),
        inputs: program.inputs.iter().map(info).collect(),
        problems,
    }
}

/// Values for all inputs with the places where they go, and the same as texts for the digest
type Sizes = (Vec<(Variable, AnyCode)>, Vec<(String, String)>);

/// The values of all inputs, from the caller or from the model
fn sizes(program: &Program, job: &Job<'_>) -> Result<Sizes, Vec<Diagnostic>> {
    let mut problems = Vec::new();
    for (at, (name, value)) in job.sizes.iter().enumerate() {
        let argument = format!("{name}={value}");
        if !program.inputs.iter().any(|input| *input.name == **name) {
            let names = || program.inputs.iter().map(|input| &*input.name);
            let hint = match nearest(name, names()) {
                Some(near) => format!("write {near}={value}"),
                None if program.inputs.is_empty() => {
                    "leave it out, or add `input` lines to the model".to_string()
                }
                None => format!("the inputs are {}", names().collect::<Vec<_>>().join(", ")),
            };
            let problem = Diagnostic::new(
                ErrorCode::UnknownSize,
                Span::default(),
                format!("the model has no input `{name}`"),
            );
            problems.push(problem.about(argument).hint(hint));
        } else if job.sizes[..at].iter().any(|(other, _)| other == name) {
            let problem = Diagnostic::new(
                ErrorCode::DuplicateArgument,
                Span::default(),
                format!("`{name}` is given twice"),
            );
            problems.push(problem.about(argument).hint("leave one of them out"));
        }
    }
    let mut values = Vec::new();
    let mut texts = Vec::new();
    for input in &program.inputs {
        let given = job
            .sizes
            .iter()
            .find(|(name, _)| *name == *input.name)
            .map(|(_, value)| value.as_str());
        let text = given.unwrap_or(&input.default);
        let value = match &input.kind {
            InputKind::File(parse) => file(input, parse, given, job)
                .map(|(value, digest)| (value, format!("{text} {digest}"))),
            _ => input.parse(text),
        };
        match value {
            Ok((value, same)) => {
                values.push((input.variable, value));
                texts.push((input.name.to_string(), same));
            }
            Err(problem) => problems.push(match given {
                Some(given) => problem.about(format!("{}={given}", input.name)),
                None => *problem,
            }),
        }
    }
    if problems.is_empty() {
        Ok((values, texts))
    } else {
        Err(problems)
    }
}

/// Reads what the file of an input holds, and gives the digest of its bytes beside, since the same path can hold other ones later
fn file(
    input: &ProgramInput,
    parse: &ParseFile,
    given: Option<&str>,
    job: &Job<'_>,
) -> Result<(AnyCode, String), Box<Diagnostic>> {
    let name = given.map_or(FileName::OfModel(&input.default), FileName::OfCaller);
    let bytes = (job.read)(name).map_err(|error| {
        let (path, from) = match name {
            FileName::OfModel(path) => (path, "from the folder of the model"),
            FileName::OfCaller(path) => (path, "from the folder where the command runs"),
        };
        let problem = Diagnostic::new(
            ErrorCode::MissingFile,
            input.span,
            format!("the file of `{}` cannot be read: {error}", input.name),
        );
        let hint = format!("the path goes {from}. Write {}=path/to/file", input.name);
        Box::new(
            problem
                .mismatch(format!("a file for a {}", input.ty), path)
                .hint(hint),
        )
    })?;
    let digest = format!("sha256:{:x}", Sha256::digest(&bytes));
    let value = parse(&bytes).map_err(|fault| {
        let raised = Raised::new(crate::machine::Cause::Step(fault), input.span);
        let mut problem = raised_problem(&raised);
        problem.message = format!(
            "the file of `{}` is no {}: {}",
            input.name, input.ty, problem.message
        );
        Box::new(problem)
    })?;
    Ok((value, digest))
}

type Log = Vec<(Span, String)>;

fn build(
    program: &Program,
    job: &Job<'_>,
    values: Vec<(Variable, AnyCode)>,
) -> (Result<Design, Diagnostic>, Vec<Diagnostic>, Log) {
    let printer = Some(job.printer.clone());
    let mut machine = Machine::new(job.limits, &program.outermost, printer);
    let budget = Budget::new()
        .time(job.limits.time)
        .triangles(job.limits.triangles);
    let mut made = None;
    // a call that uses the budget up has ended the run with its place already, so what the budget says is only for a step that
    // no call belongs to
    let kept = budget.run(|| {
        made = Some(steps(program, values, &mut machine));
        Ok(())
    });
    let design = match (made, kept) {
        (Some(Err(problem)), _) => Err(*problem),
        (_, Err(fault)) => Err(raised_problem(&Raised::new(
            crate::machine::Cause::Step(fault),
            program.build_span,
        ))),
        (Some(Ok(design)), Ok(())) => Ok(design),
        (None, Ok(())) => unreachable!("the budget runs its work"),
    };
    (design, machine.unanswered(), machine.into_log())
}

fn steps(
    program: &Program,
    values: Vec<(Variable, AnyCode)>,
    machine: &mut Machine,
) -> Result<Design, Box<Diagnostic>> {
    let ended = |stop: Box<Stop>| {
        Box::new(match *stop {
            Stop::Halt(problem) => problem,
            Stop::Fail(raised) => told(raised),
        })
    };
    // a value of another kind than its input stays out, and whoever reads the input then ends the run
    let inputs: Vec<Step> = values
        .into_iter()
        .filter_map(|(variable, value)| variable.takes(value))
        .collect();
    for step in inputs.iter().chain(&program.globals) {
        step(machine).map_err(ended)?;
    }
    let made = program.build.run(machine).map_err(ended)?;
    if made.tag == Variant::OK {
        let design: Shared<Design> = made.only().map_err(ended)?;
        // with nobody else who has it, it is moved out and not copied
        drop(made);
        let design = design.into_inner();
        return match machine.asks.lost(&design) {
            Some(problem) => Err(Box::new(problem)),
            None => Ok(design),
        };
    }
    // nobody in the file calls `build`
    let mut raised: Raised = made.only().map_err(ended)?;
    raised.calls = raised.calls[..raised.calls.len().saturating_sub(1)].into();
    Err(Box::new(told(raised)))
}

/// The failure that ended the run. The caller hears of it, so it needs no other answer
fn told(raised: Raised) -> Diagnostic {
    raised.mark_answered();
    raised_problem(&raised)
}
