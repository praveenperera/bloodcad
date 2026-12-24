//! The syntax tree to a checked program
//!
//! Every expression gets its type here and turns into [`Code`] of that type. Items are looked at when something first needs them,
//! so their order does not matter, and one that needs itself is found

mod call;
mod core;
mod expr;
mod input;
mod operator;
mod pattern;
mod show;

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use bloodcad::Design;
use bloodcad_units::{Dimension, Unit};

pub use self::core::CORE;
pub use self::input::{InputKind, ProgramInput};

use crate::diagnostic::{Code as ErrorCode, Diagnostic, Severity};
use crate::host::{Parameter, Registry};
use crate::kinds::{AnyCode, Banks, Code, Kind, KindId, Variant, each};
use crate::lexer::{Kind as LexedKind, Sign, Word, lex};
use crate::machine::{Flow, Machine};
use crate::nearest::nearest;
use crate::source::{Source, Span};
use crate::syntax::{
    Binding, Expr, ExprKind, File, Function, Item, Name, Target, TypeKind, TypeName,
};
use crate::types::{Choice, Places, Record, Type};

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

    /// The code as it is typed. The kinds of the types make sure that it has this one
    fn code<K: Kind>(&self) -> Option<Code<K>> {
        self.code.clone().and_then(K::known)
    }

    /// The code of a whole number as one with a fraction
    fn real(&self) -> Option<AnyCode> {
        let code = self.code::<i64>()?;
        Some(Kind::any(code.map(|whole| whole as f64)))
    }
}

/// Something that a run does without a value, such as giving a variable its value
type Step = Rc<dyn Fn(&mut Machine) -> Flow<()>>;
/// Computes a value and puts it at the end of its bank
type Store = Rc<dyn Fn(&mut Machine, &mut Banks) -> Flow<()>>;
/// Takes a variable away at the end of its block
type Pop = Rc<dyn Fn(&mut Machine)>;

/// Steps before a value, and what they leave behind
#[derive(Default)]
struct Steps {
    run: Vec<Step>,
    pops: Vec<Pop>,
    // a step has no code because of a problem
    broken: bool,
}

impl Steps {
    /// Puts a value at the end of its bank. The caller declares the variable that takes this place
    fn store(&mut self, code: Option<AnyCode>, place: usize) {
        let Some(code) = code else {
            self.broken = true;
            return;
        };
        each!(code, value => {
            let pop = pop_of(&value);
            self.run.push(Rc::new(move |machine| {
                let value = value.run(machine)?;
                let bank = Kind::bank_mut(&mut machine.frame);
                debug_assert_eq!(bank.len(), place, "a value lies where its readers look");
                bank.push(value);
                Ok(())
            }));
            self.pops.push(pop);
        });
    }

    /// Runs a step whose value nobody takes. It leaves nothing behind, as no name counts a place for it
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

    /// The value behind the steps
    fn before(self, value: Option<AnyCode>) -> Option<AnyCode> {
        let value = value.filter(|_| !self.broken)?;
        if self.run.is_empty() {
            return Some(value);
        }
        let Self { run, pops, .. } = self;
        Some(each!(value, value => Kind::any(Code::new(move |machine| {
            for step in &run {
                step(machine)?;
            }
            let value = value.run(machine)?;
            for pop in pops.iter().rev() {
                pop(machine);
            }
            Ok(value)
        }))))
    }
}

fn pop_of<K: Kind>(_: &Code<K>) -> Pop {
    Rc::new(|machine| {
        K::bank_mut(&mut machine.frame).pop();
    })
}

/// The value of a variable of the running function
fn local(kind: KindId, place: usize) -> AnyCode {
    crate::kinds::of_kind!(kind, K => K::any(Code::new(move |machine: &mut Machine| Ok(K::bank(&machine.frame)[place].clone()))))
}

/// The value of an input or of a `let` at the outermost level
fn global(kind: KindId, place: usize) -> AnyCode {
    crate::kinds::of_kind!(kind, K => K::any(Code::new(move |machine: &mut Machine| Ok(K::bank(&machine.globals)[place].clone()))))
}

/// A variable of a function
struct Local {
    name: Rc<str>,
    span: Span,
    // none if its value has a problem that is told already
    ty: Option<Type>,
    place: usize,
    used: bool,
    // a parameter that nothing reads is part of the shape of a function
    may_be_unused: bool,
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

/// The function that is being checked
struct Body {
    locals: Vec<Local>,
    // where each open block begins in `locals`
    blocks: Vec<usize>,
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
    place: usize,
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
}

/// A model that is ready to run
pub struct Program {
    /// What the file makes
    pub about: String,
    /// The sizes that a caller may change
    pub inputs: Vec<ProgramInput>,
    /// Gives the values of the outermost level theirs, in an order that works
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
    let parsed = crate::parser::parse(source);
    let mut checker = Checker {
        source,
        registry,
        functions: HashMap::new(),
        globals: HashMap::new(),
        types: HashMap::new(),
        input_items: Vec::new(),
        inputs: Vec::new(),
        global_places: Places::default(),
        global_steps: Vec::new(),
        path: Vec::new(),
        constant: None,
        body: Body::new(Faults::EndTheRun),
        problems: parsed.problems,
    };
    // names that a broken piece of the text declares are not known here, and that says nothing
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
                    ErrorCode::UnknownVariable | ErrorCode::UnknownCall | ErrorCode::UnknownType
                )
        });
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
            .push(problem.hint("this is a mistake in BloodCAD. Please report it with the file"));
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
fn declared(source: &Source) -> HashSet<&str> {
    let tokens = lex(source.text(), 0).tokens;
    let mut names = HashSet::new();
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
            LexedKind::Name | LexedKind::BigName if takes => {
                _ = names.insert(source.slice(token.span))
            }
            // `let (a, b) = ..`, and the parameters of a function
            LexedKind::Sign(Sign::Equals | Sign::OpenCurly) | LexedKind::Word(_) => takes = false,
            _ => {}
        }
    }
    names
}

struct Checker<'a> {
    source: &'a Source,
    registry: &'a Registry,
    functions: HashMap<Rc<str>, FunctionItem>,
    globals: HashMap<Rc<str>, Global>,
    types: HashMap<Rc<str>, TypeItem>,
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
        for item in file.items {
            match &item {
                Item::Function(function) => {
                    let name = Rc::clone(&function.name.text);
                    let own = FunctionItem {
                        syntax: Rc::clone(function),
                        signature: None,
                        progress: Progress::Waiting,
                    };
                    if let Some(first) = self.functions.get(&name) {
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
            }
        }
        // the printer comes from the caller, before all else
        self.global_places.next(KindId::Printer);

        let types: Vec<Rc<str>> = self.types.keys().cloned().collect();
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
        for global in self.globals.values().filter(|global| !global.used) {
            let name = self.source.slice(global.span);
            let what = if matches!(global.item, GlobalItem::Input(_)) {
                "the input"
            } else {
                ""
            };
            let problem = Diagnostic::new(
                ErrorCode::UnusedBinding,
                global.span,
                format!("nothing reads {what} `{name}`").replace("  ", " "),
            );
            if !name.starts_with('_') {
                self.problems
                    .push(problem.warning().hint("use it, leave it out, or write `_`"));
            }
        }
        let build = self.build(broken);
        Some(Program {
            about: file.about,
            inputs: std::mem::take(&mut self.inputs)
                .into_iter()
                .collect::<Option<_>>()?,
            globals: std::mem::take(&mut self.global_steps),
            build: build?,
            build_span: self.functions["build"].syntax.name.span,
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
            return Some(Design::known(call)?.map(|design| Variant::of(Variant::OK, design)));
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
            if parameters.iter().any(|own| own.name == field.name.text) {
                self.duplicate(&field.name, syntax.name.span);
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
            let (code, body) = self.in_body(faults, |own| {
                if too_deep {
                    return own.needs(0, name, span).ok().and(None);
                }
                for (parameter, field) in signature.parameters.iter().zip(&syntax.parameters) {
                    own.declare(&field.name, Ok(parameter.ty.clone()), true);
                }
                own.function_body(&syntax.body, &signature.result)
            });
            ReadyFunction {
                code,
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
                    let place = self.add_global_step(value.code, &value.ty);
                    ReadyGlobal {
                        ty: value.ty,
                        place,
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

    fn add_global_step(&mut self, code: Option<AnyCode>, ty: &Type) -> usize {
        if let Some(code) = code {
            self.global_steps
                .push(each!(code, value => Rc::new(move |machine: &mut Machine| {
                let value = value.run(machine)?;
                Kind::bank_mut(&mut machine.globals).push(value);
                Ok(())
            }) as Step));
        }
        self.global_places.next(ty.kind())
    }

    fn input_ready(&mut self, at: usize) -> Result<ReadyGlobal, Told> {
        let syntax = Rc::clone(&self.input_items[at]);
        let ty = self.type_named(&syntax.ty)?;
        let input = self.input(&syntax, &ty);
        if let Ok(input) = input {
            self.inputs[at] = Some(input);
        }
        // its value comes from the caller, which counts inputs in the order of the text
        self.global_steps
            .push(Rc::new(move |machine| machine.take_input(at)));
        let place = self.global_places.next(ty.kind());
        Ok(ReadyGlobal {
            ty,
            place,
            calls: 0,
        })
    }

    // types

    fn type_named(&mut self, name: &TypeName) -> Result<Type, Told> {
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
        dimension: Result<Dimension, bloodcad_units::TooManyPowers>,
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
        if self.types.contains_key(&name.text) {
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
                    .chain(self.types.keys().map(|name| &**name));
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
        item.progress = Progress::Active;
        let ty = match syntax {
            Some(Item::Struct(own)) => self
                .record(&own)
                .map(|record| Type::Struct(Rc::new(record))),
            Some(Item::Enum(own)) => {
                let mut cases: Vec<Rc<Record>> = Vec::new();
                let mut told = None;
                for case in &own.cases {
                    if cases.iter().any(|other| other.name == case.name.text) {
                        self.duplicate(&case.name, own.name.span);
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
        if let Some(item) = self.types.get_mut(name) {
            item.progress = Progress::Done(ty.clone());
        }
        ty
    }

    fn record(&mut self, own: &crate::syntax::Struct) -> Result<Record, Told> {
        let mut fields: Vec<(Rc<str>, Type)> = Vec::new();
        let mut told = None;
        for field in &own.fields {
            if fields.iter().any(|(name, _)| *name == field.name.text) {
                self.duplicate(&field.name, own.name.span);
            }
            match self.type_named(&field.ty) {
                Ok(ty) => fields.push((Rc::clone(&field.name.text), ty)),
                Err(own) => told = Some(own),
            }
        }
        told.map_or(
            Ok(Record {
                name: Rc::clone(&own.name.text),
                fields,
            }),
            Err,
        )
    }

    // variables

    /// Puts a value into the frame under a name, and gives its place there.
    ///
    /// Both happen in this one step, as a value without a place would shift all that come after it
    fn keep(&mut self, name: &Name, value: Typed, steps: &mut Steps, may_be_unused: bool) -> usize {
        let place = self.declare(name, Ok(value.ty), may_be_unused);
        steps.store(value.code, place);
        place
    }

    /// Puts a value into the frame that no name reads, and gives its place there
    fn keep_hidden(&mut self, value: Typed, steps: &mut Steps) -> usize {
        let name = Name {
            text: "_".into(),
            span: Span::default(),
        };
        self.keep(&name, value, steps, true)
    }

    /// Makes a variable known whose value is there already, such as a parameter, or that has none
    fn declare(&mut self, name: &Name, ty: Result<Type, Told>, may_be_unused: bool) -> usize {
        let place = ty.as_ref().map_or(0, |ty| self.body.places.next(ty.kind()));
        self.body.locals.push(Local {
            name: Rc::clone(&name.text),
            span: name.span,
            ty: ty.ok(),
            place,
            used: false,
            may_be_unused: may_be_unused || name.text.starts_with('_'),
        });
        place
    }

    /// Runs inside of a block of its own, whose variables end with it
    fn in_block<T>(&mut self, run: impl FnOnce(&mut Self) -> T) -> T {
        let places = self.body.places.clone();
        let start = self.body.locals.len();
        self.body.blocks.push(start);
        let result = run(self);
        self.close_block_from(start);
        self.body.blocks.pop();
        self.body.places = places;
        result
    }

    fn close_block_from(&mut self, start: usize) {
        let ended = self.body.locals.split_off(start);
        for (at, local) in ended.iter().enumerate() {
            if local.used || local.may_be_unused {
                continue;
            }
            let problem = Diagnostic::new(
                ErrorCode::UnusedBinding,
                local.span,
                format!("nothing reads `{}`", local.name),
            )
            .warning();
            let outside = self
                .body
                .locals
                .iter()
                .any(|other| other.name == local.name)
                && !ended[..at].iter().any(|other| other.name == local.name);
            let hint = if outside {
                format!(
                    "this is a new `{0}`, and the one outside stays as it is. A loop hands a value on: `for x in list with {0} = {0} {{ .. }}`",
                    local.name
                )
            } else {
                "use it, leave it out, or write `_`".to_string()
            };
            self.problems.push(problem.hint(hint));
        }
    }

    // values that have to fit

    /// Turns a value into one of a type that it can stand for
    fn widen(&self, value: &Typed, from: &Expr, to: &Type) -> Option<Typed> {
        if value.ty == *to {
            return Some(value.clone());
        }
        let code = match (&value.ty, to) {
            // zero of any unit is the same. `from` can be the end of a block, whose steps are in the code of the value
            (Type::Whole, Type::Quantity(dimension)) if dimension.is_none() || from.is_zero() => {
                value.real()
            }
            (own, Type::Option(inner)) if !matches!(own, Type::Option(_)) => {
                let inner = self.widen(value, from, inner)?;
                inner
                    .code
                    .map(|code| each!(code, code => Kind::any(code.map(Variant::some))))
            }
            (Type::Whole, other) if from.is_zero() => {
                let make = self.registry.widen(&Type::LENGTH, other)?;
                value.real().and_then(|code| make(vec![code], from.span))
            }
            (own, other) => {
                let make = self.registry.widen(own, other)?;
                value
                    .code
                    .clone()
                    .and_then(|code| make(vec![code], from.span))
            }
        };
        Some(Typed {
            ty: to.clone(),
            code,
        })
    }

    /// The code of a value that has to be of a type. `place` says what takes it
    fn fitted(&mut self, value: &Typed, from: &Expr, to: &Type, place: &str) -> Option<AnyCode> {
        match self.widen(value, from, to) {
            Some(value) => value.code,
            None => {
                self.mismatch(from, &value.ty, to, place);
                None
            }
        }
    }

    /// Tells that a value does not fit, and what to write
    fn mismatch(&mut self, from: &Expr, found: &Type, expected: &Type, place: &str) -> Told {
        let written = self.slice(from.span).to_string();
        let short = written.len() <= 40 && !written.contains('\n');
        let simple = !matches!(
            from.kind,
            ExprKind::Binary { .. }
                | ExprKind::If { .. }
                | ExprKind::Match { .. }
                | ExprKind::Unary(..)
        );
        let call = |what: &str| {
            if short && simple {
                format!("write `{written}{what}`")
            } else {
                format!("put it in round brackets, and write `{what}` behind them")
            }
        };
        let (code, hint) = match (found, expected) {
            (Type::Result(inner), _)
                if **inner == *expected || self.registry.widen(inner, expected).is_some() =>
            {
                let hint = match &self.body.faults {
                    Faults::NotAllowed(name, _) => {
                        format!("write `?` behind it, and let `{name}` give a `Result<..>`")
                    }
                    _ => call("?"),
                };
                (ErrorCode::IgnoredFailure, Some(hint))
            }
            (Type::List(own), Type::List(other)) if matches!(&**own, Type::Result(inner) if inner == other) => {
                (
                    ErrorCode::IgnoredFailure,
                    Some("write `?` behind each value where the list is made".to_string()),
                )
            }
            (Type::Geometry(KindId::Path), _)
                if expected.to_string() == "Loop" || expected.to_string() == "Drawing" =>
            {
                (
                    ErrorCode::OpenPath,
                    Some("the path is open. Close it first, with `.close()?`".to_string()),
                )
            }
            (Type::Geometry(KindId::Verified), Type::Geometry(KindId::Design)) => (
                ErrorCode::VerifiedDesign,
                Some("give the design from before `verify`. The command verifies what `build` gives, and a new `design(..)` holds other parts".to_string()),
            ),
            (Type::Option(inner), _) if **inner == *expected => (
                ErrorCode::TypeMismatch,
                Some(format!(
                    "{}, with what to take if it is missing",
                    call(".or(..)")
                )),
            ),
            (_, _) if choice_hint(found, expected).is_some() => (
                ErrorCode::TypeMismatch,
                choice_hint(found, expected).map(String::from),
            ),
            (Type::Quantity(_), Type::Whole) if *found == Type::NUMBER => (
                ErrorCode::TypeMismatch,
                Some(format!("{}, or `.floor()` or `.ceil()`", call(".round()"))),
            ),
            _ => match (found.dimension(), expected.dimension()) {
                (Some(own), Some(other)) => unit_hint(
                    own,
                    other,
                    &if simple { written.clone() } else { format!("({written})") },
                    matches!(from.kind, ExprKind::Whole(_) | ExprKind::Real(_)),
                    *expected == Type::Whole,
                ),
                _ => (ErrorCode::TypeMismatch, None),
            },
        };
        let mut problem = Diagnostic::new(
            code,
            from.span,
            format!(
                "{place} is {}, and this is {}",
                article(expected),
                article(found)
            ),
        )
        .mismatch(expected.to_string(), found.to_string());
        problem.hint = hint;
        self.tell(problem)
    }
}

/// What to write where a direction, or something that picks faces and edges, has the wrong form
fn choice_hint(found: &Type, expected: &Type) -> Option<&'static str> {
    if let Type::Option(inner) = expected {
        return choice_hint(found, inner);
    }
    let Type::Geometry(expected) = expected else {
        return None;
    };
    use KindId::{Edge, EdgeFinder, Edges, Face, FaceFinder, FaceName, Faces, Order};
    let of = |kind: KindId| *found == Type::Geometry(kind);
    let listed = |kind: KindId| *found == Type::Geometry(kind).list();
    Some(match *expected {
        KindId::Direction if matches!(found, Type::Tuple(_) | Type::Point3) => {
            "write `X`, `-Z`, or `direction(toward: (1mm, 0mm, 1mm))?`"
        }
        FaceFinder if *found == Type::Text || of(FaceName) => {
            "a description starts with `faces()`: write `faces().named(\"post\")`"
        }
        FaceFinder if of(Order) => "write `solid.first_face(faces(), .Largest)?`",
        EdgeFinder if of(Order) => "write `solid.first_edge(edges(), .Largest)?`",
        EdgeFinder if of(FaceFinder) => {
            "write `edges().beside(faces().flat())` for the edges of such faces"
        }
        FaceFinder if of(EdgeFinder) => "write `solid.find_edges(..)?` or `solid.edges(..)?`",
        Face if of(FaceFinder) => "find it first, with `solid.find_face(faces().facing(Z))?`",
        Face if of(FaceName) || *found == Type::Text => {
            "find it first, with `solid.named_face(\"post\".end())?`"
        }
        Edge if of(EdgeFinder) => "find it first, with `solid.find_edge(edges().closed())?`",
        Faces if of(FaceFinder) => "find them first, with `solid.find_faces(faces().flat())?`",
        Faces if of(FaceName) || *found == Type::Text => {
            "find them first, with `solid.named_faces(\"post\")?`"
        }
        Faces if listed(Face) => "write `solid.find_faces(faces().among(list))?`",
        Edges if of(EdgeFinder) => "find them first, with `solid.find_edges(edges().convex())?`",
        Edges if listed(Edge) => "write `solid.find_edges(edges().among(list))?`",
        _ => return None,
    })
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

/// What to write if a quantity has the wrong dimension
fn unit_hint(
    found: Dimension,
    expected: Dimension,
    written: &str,
    literal: bool,
    whole: bool,
) -> (ErrorCode, Option<String>) {
    if found.is_none() {
        let hint = usual_unit(expected).map(|unit| {
            if literal {
                format!("write `{written}{unit}`, or another unit")
            } else {
                format!("multiply it by a unit, as in `{written} * 1{unit}`")
            }
        });
        return (ErrorCode::MissingUnit, hint);
    }
    let hint = match (found, expected) {
        (Dimension::ANGLE, Dimension::LENGTH) => {
            Some("an arc has the length `radius * angle.radians()`".to_string())
        }
        (Dimension::ANGLE, Dimension::NONE) => Some(
            "write `.radians()` for its size in radians, or divide it by an angle, as in `/ 1deg`"
                .to_string(),
        ),
        (Dimension::AREA, Dimension::LENGTH) => {
            Some("divide it by a length, or write `.sqrt()` for the side of a square".to_string())
        }
        (Dimension::VOLUME, Dimension::LENGTH) => Some("divide it by an area".to_string()),
        (_, Dimension::NONE) => usual_unit(found).map(|unit| {
            format!(
                "divide it by a unit, as in `/ 1{unit}`{}",
                if whole {
                    ", and write `.floor()` or `.round()` behind that"
                } else {
                    ""
                }
            )
        }),
        _ => None,
    };
    (ErrorCode::UnitMismatch, hint)
}
