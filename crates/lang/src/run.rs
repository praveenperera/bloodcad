//! From a file and the sizes of a caller to a design, or to all that is wrong

use std::fmt;
use std::io;
use std::panic::resume_unwind;
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use feruscad::{Budget, Design, FaultCode, Input, InputFile, InputValue, Printer};

use crate::check::{InputKind, Program, ProgramInput, ProgramRule, Unfit, Violation, check, judge};
use crate::diagnostic::{Code as ErrorCode, Diagnostic, span_json};
use crate::host::{ReadFile as ParseFile, raised_problem};
use crate::json::Json;
use crate::kinds::{AnyCode, Shared, Variant};
use crate::machine::{Limits, Machine, Raised, Ran, Stop};
use crate::nearest::nearest;
use crate::place::{Step, Variable};
use crate::sdk;
use crate::source::{Source, Span};
mod optimize;
pub use optimize::{OptimizeError, optimize};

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

/// What the values of some inputs have to keep to together, for a caller to read
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputRule {
    /// The condition in one line, as the model writes it
    pub text: String,
    /// Why it has to hold
    pub reason: Option<String>,
    /// The names of what it reads, each once
    pub inputs: Vec<String>,
    /// Where the condition stands
    pub span: Span,
}

impl InputRule {
    /// For programs
    pub fn to_json(&self, source: &Source) -> Json {
        Json::Object(self.fields(source))
    }

    fn fields(&self, source: &Source) -> Vec<(&'static str, Json)> {
        let inputs = self.inputs.iter().map(|name| name.as_str().into());
        vec![
            ("text", self.text.as_str().into()),
            ("reason", Json::text_or_null(self.reason.as_deref())),
            ("inputs", Json::List(inputs.collect())),
            ("span", span_json(source, self.span)),
        ]
    }
}

/// As the model has it, in one line
impl fmt::Display for InputRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "require {}", self.text)?;
        match &self.reason {
            Some(reason) => write!(f, ", {reason:?}"),
            None => Ok(()),
        }
    }
}

/// A rule that the sizes of a run do not keep to
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputRuleViolation {
    /// The rule
    pub rule: InputRule,
    /// What the rule reads and what it was, as the caller would write it
    pub values: Vec<(String, String)>,
}

impl InputRuleViolation {
    /// For programs: the rule, and the values that break it
    pub fn to_json(&self, source: &Source) -> Json {
        let values = self.values.iter().map(|(name, value)| {
            Json::Object(vec![
                ("name", name.as_str().into()),
                ("value", value.as_str().into()),
            ])
        });
        let mut fields = self.rule.fields(source);
        fields.push(("values", Json::List(values.collect())));
        Json::Object(fields)
    }
}

/// What a file declares, and what is wrong with it
#[derive(Clone, Debug, Default)]
pub struct Checked {
    /// The first lines of the file
    pub about: String,
    /// What the caller may change. Empty if the file has errors
    pub inputs: Vec<InputInfo>,
    /// What the values of the inputs have to keep to together. Empty if the file has errors
    pub rules: Vec<InputRule>,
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
    /// The rules that the sizes break. If there are any, nothing of the model has run, and the problems tell of the same rules
    pub violations: Vec<InputRuleViolation>,
    /// What `dbg` printed, with the places of the calls
    pub log: Vec<(Span, String)>,
    /// How long reading and checking the text took
    pub check_time: Duration,
    /// How long the model ran
    pub run_time: Duration,
}

/// The result of a build before design verification
#[derive(Debug)]
pub enum BuildOutcome<'a, D = &'a Design> {
    /// The design to verify
    Design(D),
    /// The inputs broke these rules before the model ran
    BrokenRules(&'a [InputRuleViolation]),
    /// A definite model or geometry refusal
    Refused(&'a Diagnostic),
    /// The run gave no definite answer, for example because an input was missing
    Incomplete(&'a [Diagnostic]),
}

impl Diagnostic {
    /// Whether a limit, missing file or undecided geometry prevented a definite answer
    pub fn is_incomplete(&self) -> bool {
        match self.code {
            ErrorCode::TooManySteps
            | ErrorCode::TooMuchMemory
            | ErrorCode::ListTooLong
            | ErrorCode::TextTooLong
            | ErrorCode::TooDeep
            | ErrorCode::MissingFile => true,
            ErrorCode::Geometry => {
                let code = self.code_text();
                let fault = FaultCode::ALL.iter().find(|fault| fault.as_str() == code);
                matches!(
                    fault,
                    None | Some(
                        FaultCode::OverBudget
                            | FaultCode::Unclear
                            | FaultCode::Undecided
                            | FaultCode::Tangled
                            | FaultCode::NotExact
                    )
                )
            }
            _ => false,
        }
    }
}

impl<'a, D> BuildOutcome<'a, D> {
    fn classify(
        design: Option<D>,
        rules: &'a [InputRuleViolation],
        problems: &'a [Diagnostic],
    ) -> Self {
        if !rules.is_empty() {
            return Self::BrokenRules(rules);
        }
        let mut errors = problems.iter().filter(|problem| problem.is_error());
        match (errors.next(), errors.next()) {
            (None, _) => design.map_or(Self::Incomplete(problems), Self::Design),
            (Some(problem), None)
                if matches!(problem.code, ErrorCode::Refused | ErrorCode::Geometry)
                    && problem.argument.is_none()
                    && !problem.is_incomplete() =>
            {
                Self::Refused(problem)
            }
            _ => Self::Incomplete(problems),
        }
    }
}

impl Outcome {
    /// Borrows the design or the reason there is no design to verify
    pub fn result(&self) -> BuildOutcome<'_> {
        BuildOutcome::classify(
            self.design.as_ref(),
            &self.violations,
            &self.checked.problems,
        )
    }

    /// Moves a successful design to the verifier and leaves diagnostics and input rules in place
    pub fn take_result(&mut self) -> BuildOutcome<'_, Design> {
        BuildOutcome::classify(self.design.take(), &self.violations, &self.checked.problems)
    }
}

/// Checks a model without running it
pub fn check_only(source: &Source) -> Checked {
    on_big_stack(|| {
        let report = check(source, &sdk::registry());
        checked(report.program.as_ref(), report.problems)
    })
}

/// Checks a model and these sizes without running it. Inputs without one of these sizes are not looked at, so nothing is said about
/// the file of a default, or about a rule, which needs the sizes of all inputs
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
        if let Some(Err(problems)) = report
            .program
            .map(|own| self::sizes(&own, &[], &job, OverrideFiles::Caller))
        {
            let given = problems
                .told
                .into_iter()
                .filter(|own| own.argument.is_some());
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
        let duration = start.elapsed();
        let checked = checked(report.program.as_ref(), report.problems);
        let mut outcome = match report.program {
            Some(program) => evaluate(&program, job, checked, OverrideFiles::Caller),
            None => empty(checked),
        };
        outcome.check_time = duration;
        outcome
    })
}

fn empty(checked: Checked) -> Outcome {
    Outcome {
        checked,
        design: None,
        violations: Vec::new(),
        log: Vec::new(),
        check_time: Duration::ZERO,
        run_time: Duration::ZERO,
    }
}

pub(crate) fn evaluate(
    program: &Program,
    job: &Job<'_>,
    checked: Checked,
    files: OverrideFiles,
) -> Outcome {
    let start = Instant::now();
    let mut outcome = empty(checked);
    match sizes(program, &program.rules, job, files) {
        Ok((values, inputs, machine)) => {
            let remaining = Job {
                limits: Limits {
                    time: job.limits.time.saturating_sub(start.elapsed()),
                    ..job.limits
                },
                printer: job.printer.clone(),
                ..*job
            };
            let (design, problems, log) = build(program, &remaining, values, machine);
            outcome.log = log;
            outcome.design = design.map(|own| own.with_inputs(inputs));
            outcome.checked.problems.extend(problems);
        }
        Err(refusal) => {
            outcome.checked.problems.extend(refusal.told);
            let violations = refusal.broken.into_iter();
            outcome.violations = violations.map(|own| violation(program, own)).collect();
        }
    }
    outcome.run_time = start.elapsed();
    outcome
}

pub(crate) fn on_big_stack<T: Send>(work: impl FnOnce() -> T + Send) -> T {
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

pub(crate) fn checked(program: Option<&Program>, problems: Vec<Diagnostic>) -> Checked {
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
        rules: program.rules.iter().map(|own| rule(program, own)).collect(),
        problems,
    }
}

fn rule(program: &Program, own: &ProgramRule) -> InputRule {
    let name = |at: &usize| program.inputs[*at].name.to_string();
    InputRule {
        text: own.text.clone(),
        reason: own.reason.clone(),
        inputs: own.inputs.iter().map(name).collect(),
        span: own.span,
    }
}

/// Where a run resolves file input overrides.
pub(crate) enum OverrideFiles {
    Caller,
    Model,
}

fn violation(program: &Program, own: Violation) -> InputRuleViolation {
    let written = |(name, value): (Rc<str>, String)| (name.to_string(), value);
    InputRuleViolation {
        rule: rule(program, &program.rules[own.rule]),
        values: own.values.into_iter().map(written).collect(),
    }
}

/// Why the sizes of a caller do not get as far as the model
pub(crate) struct Refusal {
    pub(crate) told: Vec<Diagnostic>,
    // the rules among what is told
    pub(crate) broken: Vec<Violation>,
}

impl From<Vec<Diagnostic>> for Refusal {
    fn from(told: Vec<Diagnostic>) -> Self {
        let broken = Vec::new();
        Self { told, broken }
    }
}

/// Values for all inputs with the places where they go, and the same for the digest and the report
pub(crate) type Sizes = (Vec<(Variable, AnyCode)>, Vec<Input>, Option<Machine>);

/// The values of all inputs, from the caller or from the model, if they keep to these rules
pub(crate) fn sizes(
    program: &Program,
    rules: &[ProgramRule],
    job: &Job<'_>,
    override_files: OverrideFiles,
) -> Result<Sizes, Refusal> {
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
    let given = |input: &ProgramInput| {
        let given = job.sizes.iter().find(|(name, _)| *name == *input.name);
        given.map(|(_, value)| value.as_str())
    };
    let written = |input: &ProgramInput| match input.kind {
        InputKind::File(_) => None,
        _ => Some(input.parse(given(input).unwrap_or(&input.default))),
    };
    let written: Vec<_> = program.inputs.iter().map(written).collect();
    // a file can hold a whole solid, so none is read for sizes that do not go together
    if problems.is_empty() && !written.iter().flatten().any(Result::is_err) {
        let known = written.iter().map(|value| value.as_ref()?.as_ref().ok());
        let known: Vec<_> = known.map(Option::<&_>::cloned).collect();
        judge(rules, &program.inputs, &known, &program.outermost).map_err(|unfit| match unfit {
            Unfit::NoAnswer(problems) => problems.into(),
            Unfit::Broken(broken) => Refusal {
                told: broken.iter().map(|own| own.problem(rules)).collect(),
                broken,
            },
        })?;
    }
    let mut values = Vec::new();
    let mut inputs = Vec::new();
    for (input, written) in program.inputs.iter().zip(written) {
        let given = given(input);
        let value = match (&input.kind, written) {
            (InputKind::File(parse), _) => {
                let text = given.unwrap_or(&input.default);
                let name = match (given, &override_files) {
                    (Some(path), OverrideFiles::Caller) => FileName::OfCaller(path),
                    (Some(path), OverrideFiles::Model) => FileName::OfModel(path),
                    (None, _) => FileName::OfModel(&input.default),
                };
                file(input, parse, name, job)
                    .map(|(value, held)| (value, InputValue::File(InputFile::new(text, &held))))
            }
            (_, Some(written)) => written,
            (_, None) => unreachable!("only the value of a file is not known yet"),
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
        Err(problems.into())
    }
}

/// Reads what the file of an input holds, and gives its bytes beside
fn file(
    input: &ProgramInput,
    parse: &ParseFile,
    name: FileName<'_>,
    job: &Job<'_>,
) -> Result<(AnyCode, Vec<u8>), Box<Diagnostic>> {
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
pub(crate) fn build(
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
