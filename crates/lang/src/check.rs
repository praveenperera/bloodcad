//! The syntax tree to a checked program
//!
//! Every expression gets its type here and turns into [`Code`] of that type. Items are looked at when something first needs them,
//! so their order does not matter, and one that needs itself is found

mod call;
mod choose;
mod core;
mod expr;
mod fit;
mod input;
mod model_tests;
mod named;
mod operator;
mod pattern;
mod refined;
mod rule;
mod show;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::rc::Rc;
use std::slice;

use feruscad::Design;
use feruscad_units::{Dimension, Unit};

pub use self::call::habit;
pub use self::core::{CORE, CoreFunction};
pub use self::input::{InputKind, ProgramInput};
use self::named::Declared;
pub use self::rule::{ProgramRule, Unfit, Violation, judge};

use crate::asks::given_up;
use crate::diagnostic::{Code as ErrorCode, Diagnostic, Severity};
use crate::host::{Parameter, Registry};
use crate::kinds::{AnyCode, Code, Kind, KindId, Shared, Variant, each};
use crate::lexer::{Kind as LexedKind, Sign, Word, lex};
use crate::machine::{Flow, Machine};
use crate::nearest::nearest;
use crate::place::{Place, Places, Step, Variable, framed};
use crate::source::{Source, Span};
use crate::syntax::{Binding, Field, File, Function, Item, Name, Target, TypeKind, TypeName};
use crate::types::{Choice, MustUse, Record, Type};

/// Functions that call each other, from the first to the last
const MOST_CALLS: u32 = 50;

/// The problem is told already
#[derive(Clone, Copy, Debug)]
pub struct Told;

/// An expression with its type. It has no code if a part of it has a problem that is told already
#[derive(Clone)]
struct Typed {
    ty: Type,
    code: Option<AnyCode>,
}

type Checked = Result<Typed, Told>;

impl Typed {
    fn new<K: Kind>(ty: Type, code: Code<K>) -> Self {
        Self {
            ty,
            code: Some(K::any(code)),
        }
    }

    /// A type alone, after a problem
    fn told(ty: Type) -> Self {
        Self { ty, code: None }
    }

    /// A numeric operation works on the scalar and gives a base type
    fn into_base(mut self) -> Self {
        if let Type::Refined(own) = &self.ty {
            self.ty = own.base.clone();
        }
        self
    }

    /// The code as it is typed. The kinds of the types make sure that it has this one
    fn code<K: Kind>(&self) -> Option<Code<K>> {
        self.code.clone().and_then(K::known)
    }
}

/// Steps before a value, and the variables that end with it
#[derive(Default)]
struct Steps {
    run: Vec<Step>,
    kept: Vec<Variable>,
    // a step has no code because of a problem
    broken: bool,
}

impl Steps {
    /// Gives a variable its value
    fn store(&mut self, code: Option<AnyCode>, variable: Variable) {
        let Some(step) = code.and_then(|code| variable.takes(code)) else {
            self.broken = true;
            return;
        };
        self.run.push(step);
        self.kept.push(variable);
    }

    /// Runs a step whose value nobody takes
    fn drop_value(&mut self, code: Option<AnyCode>) {
        let Some(code) = code else {
            self.broken = true;
            return;
        };
        self.run
            .push(each!(code, value => Rc::new(move |machine: &mut Machine| {
                value.run(machine)?;
                Ok(())
            })));
    }

    /// Runs all of it around something, whose variables lose their values after it
    fn around<T>(
        &self,
        machine: &mut Machine,
        run: impl FnOnce(&mut Machine) -> Flow<T>,
    ) -> Flow<T> {
        for step in &self.run {
            step(machine)?;
        }
        let value = run(machine)?;
        for variable in &self.kept {
            variable.clear(machine);
        }
        Ok(value)
    }

    /// The value behind the steps
    fn before(self, value: Option<AnyCode>) -> Option<AnyCode> {
        let value = value.filter(|_| !self.broken)?;
        if self.run.is_empty() {
            return Some(value);
        }
        Some(
            each!(value, value => Kind::any(Code::new(move |machine| self.around(machine, |machine| value.run(machine))))),
        )
    }
}

/// A variable of a function
struct Local {
    name: Rc<str>,
    span: Span,
    // none if its value has a problem that is told already
    value: Option<(Type, Variable)>,
    used: bool,
    if_unread: IfUnread,
}

/// What to say about a name that nothing reads
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IfUnread {
    /// Somebody meant to read it
    Tell,
    /// A `let` gives it. In a loop it may have been meant for the value outside, which stays as it is
    TellOfLet,
    /// It is part of the shape of a function, so it matters only if a call hands on what has to be used
    TellParameter,
    /// Nobody was to read it
    Nothing,
}

/// What a function can do with a fault
#[derive(Clone, Debug)]
enum Faults {
    /// It gives a `Result`, so `?` hands them on
    HandedOn,
    /// It gives a plain value
    NotAllowed(Rc<str>, Span),
    /// The outermost level, where a fault ends the run
    EndTheRun,
}

/// A loop that is being checked
#[derive(Clone, Copy)]
struct Loop {
    /// Where its own names begin in the locals
    start: usize,
    /// Its text up to its `with` or its body
    head: Span,
    /// Whether it hands a value on already
    has_state: bool,
}

/// The function that is being checked
struct Body {
    locals: Vec<Local>,
    // where each open block begins in `locals`
    blocks: Vec<usize>,
    // the loops around, the innermost last
    loops: Vec<Loop>,
    // each variable has a place that no other one gets, also after its block, so this is the frame of a call
    places: Places,
    faults: Faults,
    // the longest chain of calls from here
    calls: u32,
    // a value of the outermost level that it reads, also through the functions that it calls
    outside: Option<Rc<str>>,
}

impl Body {
    fn new(faults: Faults) -> Self {
        Self {
            locals: Vec::new(),
            blocks: vec![0],
            loops: Vec::new(),
            places: Places::default(),
            faults,
            calls: 0,
            outside: None,
        }
    }
}

/// How far an item is
enum Progress<T> {
    Waiting,
    Active,
    Done(Result<T, Told>),
}

/// A function that is checked
#[derive(Clone)]
struct ReadyFunction {
    code: Option<AnyCode>,
    // where the body looks for its parameters, in their order
    parameters: Vec<Place>,
    frame: Places,
    calls: u32,
    // a value of the outermost level that it reads
    outside: Option<Rc<str>>,
}

/// What a function takes and gives
#[derive(Clone)]
struct Signature {
    parameters: Rc<[Parameter]>,
    result: Type,
}

/// A value of the outermost level that is checked
#[derive(Clone)]
struct ReadyGlobal {
    ty: Type,
    variable: Variable,
    calls: u32,
}

struct FunctionItem {
    syntax: Rc<Function>,
    signature: Option<Result<Signature, Told>>,
    progress: Progress<ReadyFunction>,
}

enum GlobalItem {
    Input(usize),
    Let(Rc<Binding>),
}

struct Global {
    item: GlobalItem,
    span: Span,
    used: bool,
    progress: Progress<ReadyGlobal>,
}

struct TypeItem {
    span: Span,
    syntax: Option<Item>,
    progress: Progress<Type>,
    // the parts that some place of the model reads, by case and field. A struct is its own only case. Nothing if no place looks
    // into a value of it, so that whoever drops such a value is to blame, and not the declaration
    read: Option<BTreeSet<(usize, usize)>>,
}

/// A model that is ready to run
pub struct Program {
    /// What the file makes
    pub about: String,
    /// The sizes that a caller may change
    pub inputs: Vec<ProgramInput>,
    /// What their values have to keep to together, in the order of the text
    pub rules: Vec<ProgramRule>,
    pub(crate) tests: Vec<crate::model_tests::Case>,
    /// The places for inputs and values of the outermost level
    pub(crate) outermost: Places,
    /// Gives the values of the outermost level theirs, in an order that works, once the inputs have theirs
    pub(crate) globals: Vec<Step>,
    /// Builds the design
    pub(crate) build: Code<Variant>,
    /// The name of the function that does
    pub(crate) build_span: Span,
}

/// What a check found
pub struct Report {
    /// The program, if nothing is wrong with it
    pub program: Option<Program>,
    /// Errors and warnings which counts inputs in the order of the text
    pub problems: Vec<Diagnostic>,
}

/// Reads and checks a model
pub fn check(source: &Source, registry: &Registry) -> Report {
    check_with_ranges(source, registry, None)
}

pub(crate) fn check_with_ranges(
    source: &Source,
    registry: &Registry,
    ranges: Option<&mut crate::ranges::scalar::ScalarSyntax>,
) -> Report {
    let parsed = crate::parser::parse(source);
    let mut checker = Checker {
        source,
        registry,
        ranges,
        functions: Declared::default(),
        globals: Declared::default(),
        types: Declared::default(),
        input_items: Vec::new(),
        inputs: Vec::new(),
        global_places: Places::default(),
        global_steps: Vec::new(),
        path: Vec::new(),
        constant: None,
        body: Body::new(Faults::EndTheRun),
        problems: parsed.problems,
    };
    // names that a broken piece of the text declares are not known here, and that says nothing. `_` declares none
    let broken = !checker.problems.is_empty();
    let program = checker.file(parsed.file, broken);
    let mut problems = checker.problems;
    if broken {
        let lost = declared(source);
        problems.retain(|problem| {
            let is_lost = lost.contains(source.slice(problem.span));
            !is_lost
                || !matches!(
                    problem.code,
                    ErrorCode::UnknownName | ErrorCode::UnknownCall | ErrorCode::UnknownType
                )
        });
    }
    // a piece with a problem of its own may be the one that reads a name
    let is_unread = |problem: &Diagnostic| {
        matches!(problem.code, ErrorCode::MustBeUsed | ErrorCode::LostChange)
    };
    if problems.iter().any(|own| own.is_error() && !is_unread(own)) {
        problems.retain(|problem| !is_unread(problem));
    }
    problems.sort_by_key(|problem| (problem.span, problem.severity == Severity::Warning));
    problems.dedup();
    let refused = problems
        .iter()
        .any(|problem| problem.severity == Severity::Error);
    if program.is_none() && !refused {
        // a place that gives up has to say why, so this is a mistake in the checker
        let message = "the checker found no way through this file, and no reason for that";
        let problem = Diagnostic::new(ErrorCode::Internal, Span::default(), message);
        problems
            .push(problem.hint("this is a mistake in FerusCAD. Please report it with the file"));
    }
    if refused {
        // what nobody reads is worth a look once the rest holds
        problems.retain(|problem| problem.code != ErrorCode::UnusedBinding);
    }
    Report {
        program: program.filter(|_| !refused),
        problems,
    }
}

/// All names that some place of the text declares, also in pieces that could not be read
fn declared(source: &Source) -> BTreeSet<&str> {
    let tokens = lex(source.text(), 0).tokens;
    let mut names = BTreeSet::new();
    let mut takes = false;
    for token in &tokens {
        match token.kind {
            LexedKind::Word(
                Word::Let
                | Word::Fn
                | Word::Input
                | Word::Struct
                | Word::Enum
                | Word::For
                | Word::With,
            ) => takes = true,
            LexedKind::Name if token.starts_line && source.slice(token.span) == "type" => {
                takes = true;
            }
            LexedKind::Name | LexedKind::BigName if takes => {
                let name = source.slice(token.span);
                if name != "_" {
                    _ = names.insert(name);
                }
            }
            // `let (a, b) = ..`, and the parameters of a function
            LexedKind::Sign(Sign::Equals | Sign::OpenCurly) | LexedKind::Word(_) => takes = false,
            _ => {}
        }
    }
    names
}

struct Checker<'a> {
    ranges: Option<&'a mut crate::ranges::scalar::ScalarSyntax>,
    source: &'a Source,
    registry: &'a Registry,
    functions: Declared<FunctionItem>,
    globals: Declared<Global>,
    types: Declared<TypeItem>,
    input_items: Vec<Rc<crate::syntax::Input>>,
    inputs: Vec<Option<ProgramInput>>,
    // places in the bank of the outermost level
    global_places: Places,
    global_steps: Vec<Step>,
    // the items that wait for the one that is being checked, with the places where they need the next one
    path: Vec<(Rc<str>, Span)>,
    // what an expression belongs to that may not depend on anything
    constant: Option<&'static str>,
    body: Body,
    problems: Vec<Diagnostic>,
}

impl Checker<'_> {
    fn tell(&mut self, problem: Diagnostic) -> Told {
        self.problems.push(problem);
        Told
    }

    fn slice(&self, span: Span) -> &str {
        self.source.slice(span)
    }

    // items

    fn file(&mut self, file: File, broken: bool) -> Option<Program> {
        let mut functions = Vec::new();
        let mut names = Vec::new();
        let mut rules = Vec::new();
        let mut tests = Vec::new();
        for item in file.items {
            match &item {
                Item::Function(function) => {
                    let name = Rc::clone(&function.name.text);
                    let own = FunctionItem {
                        syntax: Rc::clone(function),
                        signature: None,
                        progress: Progress::Waiting,
                    };
                    if let Some(first) = self.types.get(&name)
                        && matches!(first.syntax, Some(Item::Refined(_)))
                    {
                        self.duplicate(&function.name, first.span);
                    } else if matches!(&*name, "dbg" | "Some" | "Ok" | "Err") {
                        // these take a value of any type, which no function of a model can
                        let problem = Diagnostic::new(
                            ErrorCode::DuplicateName,
                            function.name.span,
                            format!("`{name}` is a part of the language"),
                        );
                        self.tell(problem.hint("choose another name"));
                    } else if let Some(first) = self.functions.get(&name) {
                        let span = first.syntax.name.span;
                        self.duplicate(&function.name, span);
                    } else {
                        self.functions.insert(Rc::clone(&name), own);
                        functions.push(name);
                    }
                }
                Item::Input(input) => {
                    let global = GlobalItem::Input(self.input_items.len());
                    self.input_items.push(Rc::clone(input));
                    self.inputs.push(None);
                    self.add_global(&input.name, global, &mut names);
                }
                Item::Require(rule) => rules.push(Rc::clone(rule)),
                Item::Let(binding) => match &binding.target {
                    Target::Name(name) => {
                        self.add_global(name, GlobalItem::Let(Rc::clone(binding)), &mut names)
                    }
                    Target::Parts(_, span) => {
                        self.tell(
                            Diagnostic::new(
                                ErrorCode::UnexpectedToken,
                                *span,
                                "a value of the outermost level has one name",
                            )
                            .hint("write one `let` for each part"),
                        );
                    }
                },
                Item::Struct(own) => self.add_type(&own.name.clone(), item),
                Item::Enum(own) => self.add_type(&own.name.clone(), item),
                Item::Refined(own) => self.add_type(&own.name.clone(), item),
                Item::Test(_) => {
                    if let Item::Test(case) = item {
                        tests.push(case);
                    }
                }
            }
        }
        let types: Vec<Rc<str>> = self.types.names().cloned().collect();
        for name in types {
            let _ = self.model_type(&name, Span::default());
        }
        for (name, span) in names {
            let _ = self.global_item(&name, span, false);
        }
        for name in functions {
            let span = self.functions[&name].syntax.name.span;
            let _ = self.function_ready(&name, span);
        }
        // what a rule reads is no size of the design yet, so the inputs that nothing else reads are looked for first
        let ruled: Vec<_> = rules.iter().map(|rule| self.rule_reads(rule)).collect();
        for global in self.globals.values().filter(|global| !global.used) {
            let name = self.source.slice(global.span);
            if let Progress::Done(Ok(ready)) = &global.progress
                && let Some(what) = ready.ty.must_use()
                && !name.starts_with('_')
            {
                let problem = unread_value(what, name, global.span, &ready.ty);
                self.problems.push(problem);
                continue;
            }
            let what = if matches!(global.item, GlobalItem::Input(_)) {
                "the input"
            } else {
                ""
            };
            let in_rule = matches!(global.item, GlobalItem::Input(at)
                if ruled.iter().flatten().any(|reads| reads.iter().any(|(own, _)| *own == at)));
            let nothing = if in_rule {
                "nothing but a rule"
            } else {
                "nothing"
            };
            let problem = Diagnostic::new(
                ErrorCode::UnusedBinding,
                global.span,
                format!("{nothing} reads {what} `{name}`").replace("  ", " "),
            );
            if !name.starts_with('_') {
                self.problems
                    .push(problem.warning().hint("use it, leave it out, or write `_`"));
            }
        }
        let rules: Vec<_> = rules
            .iter()
            .zip(ruled)
            .map(|(rule, reads)| self.rule(rule, reads?))
            .collect();
        self.check_tests(&tests);
        if let Some(ranges) = &mut self.ranges {
            ranges.build = self
                .functions
                .get("build")
                .map(|item| Rc::clone(&item.syntax));
        }
        let build = self.build(broken);
        self.unread_fields();
        let inputs: Option<Vec<ProgramInput>> =
            std::mem::take(&mut self.inputs).into_iter().collect();
        let rules: Result<Vec<ProgramRule>, Told> = rules.into_iter().collect();
        if let (Some(inputs), Ok(rules)) = (&inputs, &rules) {
            self.defaults_keep(rules, inputs);
        }
        Some(Program {
            about: file.about,
            inputs: inputs?,
            rules: rules.ok()?,
            tests,
            outermost: std::mem::take(&mut self.global_places),
            globals: std::mem::take(&mut self.global_steps),
            build: build?,
            build_span: self.functions.get("build")?.syntax.name.span,
        })
    }

    fn duplicate(&mut self, name: &Name, first: Span) {
        let problem = Diagnostic::new(
            ErrorCode::DuplicateName,
            name.span,
            format!("there are two things named `{}`", name.text),
        );
        self.tell(
            problem
                .note(first, "the first one")
                .hint("rename one of them"),
        );
    }

    fn add_global(&mut self, name: &Name, item: GlobalItem, names: &mut Vec<(Rc<str>, Span)>) {
        if let Some(first) = self.globals.get(&name.text) {
            let span = first.span;
            return self.duplicate(name, span);
        }
        if &*name.text == "printer" {
            self.tell(
                Diagnostic::new(
                    ErrorCode::DuplicateName,
                    name.span,
                    "`printer` is the printer of the caller",
                )
                .hint("choose another name"),
            );
            return;
        }
        names.push((Rc::clone(&name.text), name.span));
        let global = Global {
            item,
            span: name.span,
            used: false,
            progress: Progress::Waiting,
        };
        self.globals.insert(Rc::clone(&name.text), global);
    }

    fn add_type(&mut self, name: &Name, item: Item) {
        if let Some(first) = self.types.get(&name.text) {
            let span = first.span;
            return self.duplicate(name, span);
        }
        if matches!(item, Item::Refined(_))
            && let Some(function) = self.functions.get(&name.text)
        {
            self.duplicate(name, function.syntax.name.span);
        }
        if Type::plain_names().any(|own| own == &*name.text)
            || self.registry.type_named(&name.text).is_some()
        {
            self.tell(
                Diagnostic::new(
                    ErrorCode::DuplicateName,
                    name.span,
                    format!("`{}` is a type of the language", name.text),
                )
                .hint("choose another name"),
            );
            // where the model writes the name it means its own type, so nothing else is wrong
        }
        let own = TypeItem {
            span: name.span,
            syntax: Some(item),
            progress: Progress::Waiting,
            read: None,
        };
        self.types.insert(Rc::clone(&name.text), own);
    }

    /// `build` as code that gives a `Result<Design>`
    fn build(&mut self, broken: bool) -> Option<Code<Variant>> {
        let design = <Design as crate::host::Given>::ty();
        let Some(item) = self.functions.get("build") else {
            if !broken {
                let end = Span::new(self.source.text().len(), self.source.text().len());
                self.tell(
                    Diagnostic::new(ErrorCode::NoBuild, end, "the model has no `build`")
                        .hint("add `fn build() -> Result<Design> { .. }`"),
                );
            }
            return None;
        };
        let name = item.syntax.name.span;
        let Some(Ok(signature)) = item.signature.clone() else {
            return None;
        };
        let fallible = design.clone().result();
        if !signature.parameters.is_empty()
            || signature.result != fallible && signature.result != design
        {
            let found = format!(
                "a function with {} parameters that gives {}",
                signature.parameters.len(),
                signature.result
            );
            let problem = Diagnostic::new(
                ErrorCode::NoBuild,
                name,
                "`build` takes nothing and gives the design",
            )
            .mismatch("fn build() -> Result<Design>", found);
            self.tell(
                problem.hint(
                    "sizes come from `input`s, which every function can read. So can `printer`",
                ),
            );
            return None;
        }
        let call = self
            .call_function(&"build".into(), &signature, Vec::new(), name)
            .ok()?
            .code?;
        if signature.result == design {
            return Some(
                <Shared<Design>>::known(call)?.map(|design| Variant::of(Variant::OK, design)),
            );
        }
        Variant::known(call)
    }

    /// Runs with another function in the middle, and gives back what it learned about that one
    fn in_body<T>(&mut self, faults: Faults, run: impl FnOnce(&mut Self) -> T) -> (T, Body) {
        let before = std::mem::replace(&mut self.body, Body::new(faults));
        let constant = self.constant.take();
        let result = run(self);
        self.close_block_from(0);
        self.constant = constant;
        let own = std::mem::replace(&mut self.body, before);
        (result, own)
    }

    /// Notes that the code at a place reads a value of the outermost level, which the declaration of an input cannot do
    fn reads(&mut self, what: &Rc<str>, span: Span) -> Result<(), Told> {
        let Some(declaration) = self.constant else {
            self.body.outside.get_or_insert_with(|| Rc::clone(what));
            return Ok(());
        };
        let message = format!("{declaration} is a plain value, and cannot depend on `{what}`");
        let problem = Diagnostic::new(ErrorCode::BadInput, span, message);
        Err(self.tell(
            problem.hint("write the value itself. Sizes that follow from others are a `let`"),
        ))
    }

    /// Notes that an item needs one with a chain of calls this long
    fn needs(&mut self, calls: u32, name: &str, span: Span) -> Result<(), Told> {
        self.body.calls = self.body.calls.max(calls);
        if self.body.calls > MOST_CALLS || self.path.len() > MOST_CALLS as usize {
            let problem = Diagnostic::new(
                ErrorCode::TooDeep,
                span,
                format!(
                    "`{name}` starts a chain of more than {MOST_CALLS} calls inside of each other"
                ),
            );
            return Err(self.tell(problem.hint("compute the value in the caller, and pass it on")));
        }
        Ok(())
    }

    fn needs_itself(&mut self, name: &Rc<str>, span: Span) -> Told {
        let start = self
            .path
            .iter()
            .position(|(own, _)| own == name)
            .unwrap_or(0);
        let problem = Diagnostic::new(ErrorCode::Recursion, span, format!("`{name}` needs itself"));
        let round: Vec<_> = self.path[start..].iter().skip(1).cloned().collect();
        let problem = round.into_iter().fold(problem, |problem, (next, place)| {
            problem.note(place, format!("which needs `{next}` here"))
        });
        self.tell(problem.hint("go over a range or a list instead, which has an end: `for i in 0..10 with sum = 0mm { sum + step }`"))
    }

    fn signature(&mut self, name: &Rc<str>) -> Result<Signature, Told> {
        let item = &self.functions[name];
        if let Some(signature) = &item.signature {
            return signature.clone();
        }
        let syntax = Rc::clone(&item.syntax);
        let signature = self.read_signature(&syntax);
        if let Some(item) = self.functions.get_mut(name) {
            item.signature = Some(signature.clone());
        }
        signature
    }

    fn read_signature(&mut self, syntax: &Function) -> Result<Signature, Told> {
        let mut parameters: Vec<Parameter> = Vec::new();
        let mut told = None;
        for field in &syntax.parameters {
            if let Some(first) = first_field(&syntax.parameters, field) {
                self.duplicate(&field.name, first);
            }
            match self.type_named(&field.ty) {
                Ok(ty) => parameters.push(Parameter {
                    name: Rc::clone(&field.name.text),
                    ty,
                    name_needed: false,
                }),
                Err(own) => told = Some(own),
            }
        }
        let result = match &syntax.result {
            Some(result) => self.type_named(result)?,
            None => return Err(Told),
        };
        told.map_or(
            Ok(Signature {
                parameters: parameters.into(),
                result,
            }),
            Err,
        )
    }

    /// Checks a function, unless that is done
    fn function_ready(&mut self, name: &Rc<str>, span: Span) -> Result<ReadyFunction, Told> {
        match &self.functions[name].progress {
            Progress::Done(ready) => return ready.clone(),
            Progress::Active => return Err(self.needs_itself(name, span)),
            Progress::Waiting => {}
        }
        let syntax = Rc::clone(&self.functions[name].syntax);
        self.set_function(name, Progress::Active);
        self.path.push((Rc::clone(name), span));
        let ready = self.signature(name).map(|signature| {
            let faults = match &signature.result {
                Type::Result(_) => Faults::HandedOn,
                _ => Faults::NotAllowed(
                    Rc::clone(name),
                    syntax
                        .result
                        .as_ref()
                        .map_or(syntax.name.span, |ty| ty.span),
                ),
            };
            let too_deep = self.path.len() > MOST_CALLS as usize;
            let ((code, parameters), body) = self.in_body(faults, |own| {
                if too_deep {
                    _ = own.needs(0, name, span);
                    return (None, Vec::new());
                }
                let parameters = signature.parameters.iter().zip(&syntax.parameters);
                let parameters = parameters.map(|(parameter, field)| {
                    own.declare(&field.name, &parameter.ty, IfUnread::TellParameter)
                });
                let parameters = parameters.collect();
                (
                    own.function_body(&syntax.body, &signature.result),
                    parameters,
                )
            });
            ReadyFunction {
                code,
                parameters,
                frame: body.places,
                calls: body.calls + 1,
                outside: body.outside,
            }
        });
        self.path.pop();
        self.set_function(name, Progress::Done(ready.clone()));
        ready
    }

    fn set_function(&mut self, name: &Rc<str>, progress: Progress<ReadyFunction>) {
        if let Some(item) = self.functions.get_mut(name) {
            item.progress = progress;
        }
    }

    /// Checks an input or a value of the outermost level, unless that is done
    fn global_item(&mut self, name: &Rc<str>, span: Span, used: bool) -> Result<ReadyGlobal, Told> {
        let Some(own) = self.globals.get_mut(name) else {
            return Err(Told);
        };
        own.used |= used;
        match &own.progress {
            Progress::Done(ready) => return ready.clone(),
            Progress::Active => return Err(self.needs_itself(name, span)),
            Progress::Waiting => {}
        }
        own.progress = Progress::Active;
        let (item, own_span) = (
            std::mem::replace(&mut own.item, GlobalItem::Input(0)),
            own.span,
        );
        self.path.push((Rc::clone(name), span));
        let ready = match &item {
            GlobalItem::Input(at) => self.input_ready(*at),
            GlobalItem::Let(binding) => {
                let too_deep = self.path.len() > MOST_CALLS as usize;
                let (value, body) = self.in_body(Faults::EndTheRun, |own| {
                    if too_deep {
                        own.needs(0, name, span)?;
                    }
                    own.binding_value(binding)
                });
                value.map(|value| {
                    if let Some(ranges) = &mut self.ranges {
                        ranges.globals.push(Rc::clone(binding));
                    }
                    let variable = self.outermost(&value.ty);
                    let code = value
                        .code
                        .map(|code| given_up(name, &value.ty, code, own_span));
                    let code = code.map(|code| framed(code, body.places));
                    // without a step there is a problem, and nothing runs
                    self.global_steps
                        .extend(code.and_then(|code| variable.takes(code)));
                    ReadyGlobal {
                        ty: value.ty,
                        variable,
                        calls: body.calls + 1,
                    }
                })
            }
        };
        self.path.pop();
        if let Some(own) = self.globals.get_mut(name) {
            own.progress = Progress::Done(ready.clone());
            own.item = item;
            own.span = own_span;
        }
        ready
    }

    /// A place at the outermost level
    fn outermost(&mut self, ty: &Type) -> Variable {
        Variable::Outermost(self.global_places.next(ty.kind()))
    }

    fn input_ready(&mut self, at: usize) -> Result<ReadyGlobal, Told> {
        let syntax = Rc::clone(&self.input_items[at]);
        let ty = self.type_named(&syntax.ty)?;
        let variable = self.outermost(&ty);
        if let Ok(input) = self.input(&syntax, &ty, variable) {
            self.inputs[at] = Some(input);
        }
        Ok(ReadyGlobal {
            ty,
            variable,
            calls: 0,
        })
    }

    // types

    /// Refuses a type that is too large to walk
    fn in_bounds(&mut self, ty: &Type, span: Span) -> Result<(), Told> {
        if !ty.is_too_large() {
            return Ok(());
        }
        let message = format!(
            "this holds more than {} values side by side, or more than {} inside of each other",
            Type::MOST_PARTS,
            Type::MOST_DEPTH
        );
        Err(self.tell(
            Diagnostic::new(ErrorCode::TooDeep, span, message)
                .hint("put many of a kind into a list, and hand what does not belong together on by itself"),
        ))
    }

    fn type_named(&mut self, name: &TypeName) -> Result<Type, Told> {
        let ty = self.any_type(name)?;
        self.in_bounds(&ty, name.span)?;
        Ok(ty)
    }

    fn any_type(&mut self, name: &TypeName) -> Result<Type, Told> {
        match &name.kind {
            TypeKind::Broken => Err(Told),
            TypeKind::Named(own, parts) => self.plain_type(own, parts),
            TypeKind::Tuple(parts) => {
                let parts: Vec<Type> = parts
                    .iter()
                    .map(|part| self.type_named(part))
                    .collect::<Result<_, _>>()?;
                Ok(if parts.is_empty() {
                    Type::Nothing
                } else {
                    Type::Tuple(parts.into())
                })
            }
            TypeKind::Power(ty, power) => {
                let dimension = self.dimension_named(ty)?;
                self.combined(name.span, dimension.power(*power))
            }
            TypeKind::Product(a, b) => {
                let (a, b) = (self.dimension_named(a)?, self.dimension_named(b)?);
                self.combined(name.span, a.times(b))
            }
            TypeKind::Quotient(a, b) => {
                let (a, b) = (self.dimension_named(a)?, self.dimension_named(b)?);
                self.combined(name.span, a.over(b))
            }
        }
    }

    fn combined(
        &mut self,
        span: Span,
        dimension: Result<Dimension, feruscad_units::TooManyPowers>,
    ) -> Result<Type, Told> {
        dimension.map(Type::Quantity).map_err(|error| {
            self.tell(Diagnostic::new(
                ErrorCode::UnitMismatch,
                span,
                error.to_string(),
            ))
        })
    }

    fn dimension_named(&mut self, name: &TypeName) -> Result<Dimension, Told> {
        let ty = self.type_named(name)?;
        ty.dimension().ok_or_else(|| {
            let problem = Diagnostic::new(
                ErrorCode::TypeMismatch,
                name.span,
                format!("{ty} is no quantity"),
            );
            self.tell(problem.mismatch("a quantity, such as Length", ty.to_string()))
        })
    }

    fn plain_type(&mut self, name: &Name, parts: &[TypeName]) -> Result<Type, Told> {
        let own: &str = &name.text;
        let takes = match own {
            "List" | "Option" => 1..=1,
            // the fault is part of it, and may be written as in Rust
            "Result" => 1..=2,
            _ => 0..=0,
        };
        if !takes.contains(&parts.len()) {
            let hint = if takes == (0..=0) {
                format!("write `{own}`")
            } else {
                format!("write `{own}<Length>`, or another type inside")
            };
            let problem = Diagnostic::new(
                ErrorCode::UnknownType,
                name.span,
                format!("`{own}` has {} types inside", takes.start()),
            );
            return Err(self.tell(
                problem
                    .mismatch(takes.start().to_string(), parts.len().to_string())
                    .hint(hint),
            ));
        }
        if let Some(simple) = Type::simple(own) {
            return Ok(simple);
        }
        match parts {
            [] => {}
            [part] => {
                let part = self.type_named(part)?;
                return Ok(match own {
                    "List" => part.list(),
                    "Option" => part.option(),
                    _ => part.result(),
                });
            }
            [part, error, ..] => {
                let (part, fault) = (self.type_named(part)?, self.type_named(error)?);
                if fault != Type::Geometry(KindId::Fault) {
                    let problem = Diagnostic::new(
                        ErrorCode::TypeMismatch,
                        error.span,
                        "every failure is a Fault",
                    )
                    .mismatch("Fault", fault.to_string());
                    return Err(self.tell(problem.hint(format!("write `Result<{part}>`. A case of your own can be the value: an enum, or an `Option`"))));
                }
                return Ok(part.result());
            }
        }
        if self.types.contains(&name.text) {
            return self.model_type(&name.text, name.span);
        }
        if own == "Fault" {
            return Ok(Type::Geometry(KindId::Fault));
        }
        if let Some(ty) = self.registry.type_named(own) {
            return Ok(ty);
        }
        Err(self.unknown_type(name))
    }

    fn unknown_type(&mut self, name: &Name) -> Told {
        let own: &str = &name.text;
        let known = match own.to_lowercase().as_str() {
            "f64" | "f32" | "float" | "double" => Some("Number"),
            "i64" | "i32" | "u64" | "u32" | "usize" | "integer" | "count" => Some("Int"),
            "str" | "string" | "&str" => Some("Text"),
            "boolean" => Some("Bool"),
            "vec" | "array" => Some("List"),
            "mm" | "distance" => Some("Length"),
            "deg" | "degrees" | "radians" => Some("Angle"),
            "vec2" | "v2" | "point" | "position" => Some("Point2"),
            "vec3" | "v3" | "vector" => Some("Point3"),
            "error" => Some("Fault"),
            "shape" | "body" | "part" | "geometry" | "mesh" => Some("Solid"),
            "sketch" | "profile" | "face" => Some("Drawing"),
            "self" => None,
            _ => {
                let geometry: Vec<String> =
                    self.registry.types().map(|ty| ty.to_string()).collect();
                let known = geometry
                    .iter()
                    .map(String::as_str)
                    .chain(self.types.names().map(|name| &**name));
                let found = nearest(
                    own,
                    known.chain(Type::plain_names().map(|name| -> &str { name })),
                )
                .map(str::to_string);
                let hint = found.map(|found| format!("write `{found}`"));
                let mut problem = Diagnostic::new(
                    ErrorCode::UnknownType,
                    name.span,
                    format!("there is no type `{own}`"),
                );
                problem.hint = hint.or_else(|| Some("declare it with `struct` or `enum`, or take one of Length, Angle, Number, Int, Bool, Text, Point2, Point3, List<..>, Solid, Drawing".into()));
                return self.tell(problem);
            }
        };
        let mut problem = Diagnostic::new(
            ErrorCode::UnknownType,
            name.span,
            format!("there is no type `{own}`"),
        );
        problem.hint = known.map(|known| match known {
            "Number" => {
                "write `Length` or `Angle` for a size, and `Number` for a plain factor".to_string()
            }
            other => format!("write `{other}`"),
        });
        self.tell(problem)
    }

    fn model_type(&mut self, name: &Rc<str>, span: Span) -> Result<Type, Told> {
        let Some(item) = self.types.get_mut(name) else {
            return Err(Told);
        };
        let syntax = match &item.progress {
            Progress::Done(ty) => return ty.clone(),
            Progress::Active => {
                let problem =
                    Diagnostic::new(ErrorCode::Recursion, span, format!("`{name}` holds itself"));
                return Err(
                    self.tell(problem.hint("give it a list of values that are another type"))
                );
            }
            Progress::Waiting => item.syntax.take(),
        };
        let declared = item.span;
        item.progress = Progress::Active;
        let ty = match &syntax {
            Some(Item::Refined(own)) => self.refinement(own),
            Some(Item::Struct(own)) => self.record(own).map(|record| Type::Struct(Rc::new(record))),
            Some(Item::Enum(own)) => {
                let mut cases: Vec<Rc<Record>> = Vec::new();
                let mut told = None;
                for case in &own.cases {
                    let first = own
                        .cases
                        .iter()
                        .find(|other| other.name.text == case.name.text);
                    if let Some(first) = first.filter(|first| first.name.span != case.name.span) {
                        self.duplicate(&case.name, first.name.span);
                    }
                    match self.record(case) {
                        Ok(case) => cases.push(Rc::new(case)),
                        Err(own) => told = Some(own),
                    }
                }
                if own.cases.is_empty() {
                    let problem = Diagnostic::new(
                        ErrorCode::NoCases,
                        own.name.span,
                        format!("`{name}` has no cases, so it has no values"),
                    );
                    told = Some(self.tell(problem.hint("write `enum Side { Left, Right }`")));
                }
                told.map_or_else(
                    || {
                        Ok(Type::Enum(Rc::new(Choice {
                            name: Rc::clone(&own.name.text),
                            cases,
                        })))
                    },
                    Err,
                )
            }
            _ => Err(Told),
        };
        let ty = ty.and_then(|ty| self.in_bounds(&ty, declared).map(|()| ty));
        if let Some(item) = self.types.get_mut(name) {
            item.progress = Progress::Done(ty.clone());
            item.syntax = syntax;
        }
        ty
    }

    /// Notes that the model looks into a value of a type, and which of its parts it reads there
    fn looks_into(&mut self, ty: &Type, case: usize, fields: impl IntoIterator<Item = usize>) {
        let name = match ty {
            Type::Struct(record) => &record.name,
            Type::Enum(choice) => &choice.name,
            _ => return,
        };
        if let Some(item) = self.types.get_mut(name) {
            let read = item.read.get_or_insert_default();
            read.extend(fields.into_iter().map(|field| (case, field)));
        }
    }

    /// Tells about fields that have to be used and that no place of the model reads, while others of the same value are read
    fn unread_fields(&mut self) {
        for item in self.types.values() {
            let (Some(read), Progress::Done(Ok(ty)), Some(syntax)) =
                (&item.read, &item.progress, &item.syntax)
            else {
                continue;
            };
            let (records, written) = match (ty, syntax) {
                (Type::Struct(own), Item::Struct(syntax)) => {
                    (slice::from_ref(own), slice::from_ref(&**syntax))
                }
                (Type::Enum(own), Item::Enum(syntax)) => (&*own.cases, &*syntax.cases),
                _ => continue,
            };
            for (case, (record, written)) in records.iter().zip(written).enumerate() {
                for (at, ((name, ty), field)) in
                    record.fields.iter().zip(&written.fields).enumerate()
                {
                    if let Some(what) = ty.must_use()
                        && !name.starts_with('_')
                        && !read.contains(&(case, at))
                    {
                        let problem = unread_field(what, &record.name, name, field.name.span, ty);
                        self.problems.push(problem);
                    }
                }
            }
        }
    }

    fn record(&mut self, own: &crate::syntax::Struct) -> Result<Record, Told> {
        let mut fields: Vec<(Rc<str>, Type)> = Vec::new();
        let mut told = None;
        for field in &own.fields {
            if let Some(first) = first_field(&own.fields, field) {
                self.duplicate(&field.name, first);
            }
            match self.type_named(&field.ty) {
                Ok(ty) => fields.push((Rc::clone(&field.name.text), ty)),
                Err(own) => told = Some(own),
            }
        }
        told.map_or(Ok(Record::new(Rc::clone(&own.name.text), fields)), Err)
    }

    // variables

    /// Gives a value a name of the model, which may say that nobody has to use the value
    fn keep(&mut self, name: &Name, value: Typed, steps: &mut Steps) -> Variable {
        let variable = Variable::Local(self.declare(name, &value.ty, IfUnread::Tell));
        let code = value
            .code
            .map(|code| given_up(&name.text, &value.ty, code, name.span));
        steps.store(code, variable);
        variable
    }

    /// Keeps a value that has no name in the model, for steps that read it. It gets a place in the frame alone, so no name of the model,
    /// whatever its letters, can lead to it
    fn keep_hidden(&mut self, value: Typed, steps: &mut Steps) -> Variable {
        let variable = Variable::Local(self.body.places.next(value.ty.kind()));
        steps.store(value.code, variable);
        variable
    }

    /// Makes a variable known, and gives the place where its value goes
    fn declare(&mut self, name: &Name, ty: &Type, if_unread: IfUnread) -> Place {
        let place = self.body.places.next(ty.kind());
        let value = Some((ty.clone(), Variable::Local(place)));
        self.add_local(name, value, if_unread);
        place
    }

    /// Makes a variable known whose value has a problem
    fn declare_broken(&mut self, name: &Name) {
        self.add_local(name, None, IfUnread::Nothing);
    }

    fn add_local(&mut self, name: &Name, value: Option<(Type, Variable)>, if_unread: IfUnread) {
        if name.is_nothing() {
            return;
        }
        self.body.locals.push(Local {
            name: Rc::clone(&name.text),
            span: name.span,
            value,
            used: false,
            if_unread: if name.text.starts_with('_') {
                IfUnread::Nothing
            } else {
                if_unread
            },
        });
    }

    /// Runs inside of a block of its own, whose variables end with it
    fn in_block<T>(&mut self, run: impl FnOnce(&mut Self) -> T) -> T {
        let start = self.body.locals.len();
        self.body.blocks.push(start);
        let result = run(self);
        self.close_block_from(start);
        self.body.blocks.pop();
        result
    }

    fn close_block_from(&mut self, start: usize) {
        let ended = self.body.locals.split_off(start);
        for local in &ended {
            if local.used || local.if_unread == IfUnread::Nothing {
                continue;
            }
            if let Some((ty, _)) = &local.value
                && let Some(what) = ty.must_use()
            {
                let tell = match local.if_unread {
                    IfUnread::TellParameter => unread_parameter,
                    _ => unread_value,
                };
                let problem = tell(what, &local.name, local.span, ty);
                self.problems.push(problem);
                continue;
            }
            if local.if_unread == IfUnread::TellParameter {
                continue;
            }
            if let Some(problem) = self.lost_change(local) {
                self.problems.push(problem);
                continue;
            }
            let problem = Diagnostic::new(
                ErrorCode::UnusedBinding,
                local.span,
                format!("nothing reads `{}`", local.name),
            )
            .warning();
            self.problems
                .push(problem.hint("use it, leave it out, or write `_`"));
        }
    }

    /// The problem of a `let` in a loop that has the name of a value outside, and that nothing reads. In other languages it would change
    /// that value, and here the files would come out without the change
    fn lost_change(&self, local: &Local) -> Option<Diagnostic> {
        if local.if_unread != IfUnread::TellOfLet {
            return None;
        }
        let around = self.body.loops.last()?;
        let has_name = |all: &[Local]| all.iter().any(|own| own.name == local.name);
        let (outside, inside) = self.body.locals.split_at(around.start);
        let is_known = has_name(outside) || self.globals.contains(&local.name);
        if !is_known || has_name(inside) {
            return None;
        }
        let name = &local.name;
        let head = self.slice(around.head);
        let head = if head.len() > 60 || head.contains('\n') {
            "for x in list"
        } else {
            head
        };
        let hint = if around.has_state {
            format!(
                "a loop hands one value on, so give it both as one: `with both = (.., {name})`, and take them apart in its body"
            )
        } else {
            format!(
                "hand it from round to round: `{head} with {name} = {name} {{ .. }}`, with the new one in the last line"
            )
        };
        let problem = Diagnostic::new(
            ErrorCode::LostChange,
            local.span,
            format!(
                "this is a new `{name}` in each round that nothing reads, and the `{name}` outside of the loop stays as it is"
            ),
        );
        Some(problem.hint(hint))
    }
}

/// A value with a name that nothing reads, so that nobody would hear of what is in it
fn unread_value(what: MustUse, name: &str, span: Span, ty: &Type) -> Diagnostic {
    let (message, hint) = match (what, ty) {
        (MustUse::Failure, Type::Result(_)) => (
            format!("this can have failed, and nothing reads `{name}`"),
            "write `?` behind the step".to_string(),
        ),
        (MustUse::Failure, _) => (
            format!("this can have failed, and nothing reads `{name}`"),
            "write `?` behind each step in it that can fail".to_string(),
        ),
        (MustUse::Ask, _) => (
            format!("nothing reads `{name}`, so no design is checked for what it asks"),
            handed_on(name, ty),
        ),
    };
    unread(what, span, message, hint, name, ty)
}

/// A value that the model looks into, but not where something has to be used
fn unread_field(what: MustUse, holder: &str, name: &str, span: Span, ty: &Type) -> Diagnostic {
    let (message, hint) = match (what, ty) {
        (MustUse::Failure, Type::Result(value)) => (
            format!("a `{holder}` can hold a failure here, and nothing reads `{name}`"),
            format!("write `{name}: {value}` here and `?` behind the step that makes it"),
        ),
        (MustUse::Failure, _) => (
            format!("a `{holder}` can hold a failure here, and nothing reads `{name}`"),
            "take the value without the failure, and write `?` behind the step that makes it"
                .to_string(),
        ),
        (MustUse::Ask, _) => (
            format!(
                "a `{holder}` asks something of its parts here, and nothing reads `{name}`, so no design is checked for it"
            ),
            handed_on(name, ty),
        ),
    };
    unread(what, span, message, hint, name, ty)
}

/// A parameter that a function never looks at, so a call would hide what has to be used
fn unread_parameter(what: MustUse, name: &str, span: Span, ty: &Type) -> Diagnostic {
    let (message, hint) = match (what, ty) {
        (MustUse::Failure, Type::Result(value)) => (
            format!("a call can hand on a failure here, and nothing reads `{name}`"),
            format!("take `{name}: {value}` and write `?` behind the step in the call"),
        ),
        (MustUse::Failure, _) => (
            format!("a call can hand on a failure here, and nothing reads `{name}`"),
            "take the value without the failure, and write `?` in the call".to_string(),
        ),
        (MustUse::Ask, _) => (
            format!(
                "a call can ask something of a part here, and nothing reads `{name}`, so no design is checked for it"
            ),
            handed_on(name, ty),
        ),
    };
    unread(what, span, message, hint, name, ty)
}

/// What to do with a fit or a requirement
fn handed_on(name: &str, ty: &Type) -> String {
    match ty {
        Type::Geometry(KindId::PartFit) => format!("write `design(.., fits: [{name}])`"),
        Type::Geometry(KindId::Requirement) => {
            format!("write `design(.., requirements: [{name}])`")
        }
        _ => "hand the fits and requirements in it on to `design`".to_string(),
    }
}

fn unread(
    what: MustUse,
    span: Span,
    message: String,
    hint: String,
    name: &str,
    ty: &Type,
) -> Diagnostic {
    let way_out = match what {
        MustUse::Failure => "a failure does not matter",
        MustUse::Ask => "it does not have to hold",
    };
    Diagnostic::new(ErrorCode::MustBeUsed, span, message)
        .mismatch("a value that something reads", ty.to_string())
        .hint(format!("{hint}, or name it `_{name}` if {way_out}"))
}

/// `a Length` or `an Angle`
fn article(ty: &Type) -> String {
    let name = ty.to_string();
    let vowel = name.starts_with(['A', 'E', 'I', 'O', 'U']);
    if name.starts_with('(') {
        name
    } else {
        format!("{} {name}", if vowel { "an" } else { "a" })
    }
}

/// The usual unit of a dimension
fn usual_unit(dimension: Dimension) -> Option<&'static str> {
    Unit::of(dimension).next().map(|unit| unit.symbol)
}

/// Where the name of a field stands the first time, if that is before this field
fn first_field(fields: &[Field], own: &Field) -> Option<Span> {
    let first = fields
        .iter()
        .find(|other| other.name.text == own.name.text)?;
    (first.name.span != own.name.span).then_some(first.name.span)
}
