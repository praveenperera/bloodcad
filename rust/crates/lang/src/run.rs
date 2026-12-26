//! From a file and the sizes of a caller to a design, or to all that is wrong

use std::io;
use std::panic::resume_unwind;
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use feruscad::{Budget, Design, Input, InputFile, InputValue, Printer};

use crate::check::{InputKind, Program, ProgramInput, check};
use crate::diagnostic::{Code as ErrorCode, Diagnostic};
use crate::host::{ReadFile as ParseFile, raised_problem};
use crate::kinds::{AnyCode, Shared, Variant};
use crate::machine::{Limits, Machine, Raised, Ran, Stop};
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
            Ok((values, inputs, machine)) => {
                let (design, problems, log) = build(&program, job, values, machine);
                outcome.log = log;
                outcome.design = design.map(|own| own.with_inputs(inputs));
                outcome.checked.problems.extend(problems);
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

/// Values for all inputs with the places where they go, and the same for the digest and the report
type Sizes = (Vec<(Variable, AnyCode)>, Vec<Input>, Option<Machine>);

/// The values of all inputs, from the caller or from the model
fn sizes(program: &Program, job: &Job<'_>) -> Result<Sizes, Vec<Diagnostic>> {
    // Use the run's machine for supplied refinements, creating it only when there is work for it.
    let mut machine = None;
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
    let mut inputs = Vec::new();
    for input in &program.inputs {
        let given = job
            .sizes
            .iter()
            .find(|(name, _)| *name == *input.name)
            .map(|(_, value)| value.as_str());
        let text = given.unwrap_or(&input.default);
        let value = match &input.kind {
            InputKind::File(parse) => file(input, parse, given, job)
                .map(|(value, held)| (value, InputValue::File(InputFile::new(text, &held)))),
            _ => input.parse(text),
        };
        let value = value.and_then(|(value, same)| {
            // The checker already validated the default. An override is a new boundary.
            if given.is_some()
                && let Some(refinement) = &input.refinement
            {
                let machine = machine.get_or_insert_with(|| {
                    Machine::new(job.limits, &program.outermost, Some(job.printer.clone()))
                });
                refinement
                    .check_input(&same, machine, input.span)
                    .map_err(|stop| {
                        Box::new(match *stop {
                            Stop::Halt(problem) => problem,
                            Stop::Fail(raised) => told(raised),
                        })
                    })?;
            }
            Ok((value, same))
        });
        match value {
            Ok((value, same)) => {
                values.push((input.variable, value));
                let is_default = given.is_none()
                    || input
                        .parse(&input.default)
                        .is_ok_and(|(_, own)| own == same);
                let own = Input::new(&*input.name, same);
                inputs.push(if is_default { own.as_default() } else { own });
            }
            Err(problem) => problems.push(match given {
                Some(given) => problem.about(format!("{}={given}", input.name)),
                None => *problem,
            }),
        }
    }
    if problems.is_empty() {
        Ok((values, inputs, machine))
    } else {
        Err(problems)
    }
}

/// Reads what the file of an input holds, and gives its bytes beside
fn file(
    input: &ProgramInput,
    parse: &ParseFile,
    given: Option<&str>,
    job: &Job<'_>,
) -> Result<(AnyCode, Vec<u8>), Box<Diagnostic>> {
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
    let value = parse(&bytes).map_err(|fault| {
        let raised = Raised::new(crate::machine::Cause::Step(fault), input.span);
        let mut problem = raised_problem(&raised);
        problem.message = format!(
            "the file of `{}` is no {}: {}",
            input.name, input.ty, problem.message
        );
        Box::new(problem)
    })?;
    Ok((value, bytes))
}

type Log = Vec<(Span, String)>;

/// Runs a model. There is a design unless one of the problems is an error
fn build(
    program: &Program,
    job: &Job<'_>,
    values: Vec<(Variable, AnyCode)>,
    machine: Option<Machine>,
) -> (Option<Design>, Vec<Diagnostic>, Log) {
    let mut machine = machine
        .unwrap_or_else(|| Machine::new(job.limits, &program.outermost, Some(job.printer.clone())));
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
    let (design, ending, ran) = match (made, kept) {
        (Some(Err(problem)), _) => (None, Some(*problem), Ran::UpToAnError),
        (_, Err(fault)) => {
            let raised = Raised::new(crate::machine::Cause::Step(fault), program.build_span);
            (None, Some(raised_problem(&raised)), Ran::UpToAnError)
        }
        (Some(Ok((design, lost))), Ok(())) => (Some(design), lost, Ran::Through),
        (None, Ok(())) => unreachable!("the budget runs its work"),
    };
    let problems: Vec<Diagnostic> = ending.into_iter().chain(machine.unanswered(ran)).collect();
    let is_good = !problems.iter().any(Diagnostic::is_error);
    (design.filter(|_| is_good), problems, machine.into_log())
}

/// The design that `build` returns, with the problem of a fit or a requirement that it lacks
fn steps(
    program: &Program,
    values: Vec<(Variable, AnyCode)>,
    machine: &mut Machine,
) -> Result<(Design, Option<Diagnostic>), Box<Diagnostic>> {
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
        let asks = std::mem::take(&mut machine.asks);
        let lost = asks.lost(&design, machine, program.build_span);
        return Ok((design, lost.map_err(ended)?));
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
