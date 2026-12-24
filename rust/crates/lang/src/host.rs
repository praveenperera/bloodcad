//! The registry through which functions of the SDK become typed functions of the language
//!
//! The types of a call are read off the Rust function, so the two cannot disagree

use std::rc::Rc;

use bloodcad::{
    Axis, Bounds3, Direction, EdgeShape, Fault, FaultCode, FaultPlace, Fit, Plane, Point2, Point3,
    Printer, Summary, Surface,
};
use bloodcad_units::{
    Angle, Area, Density, Force, Length, Mass, Pressure, Time, Torque, Typed, Volume,
};

use crate::diagnostic::{Code as ErrorCode, Diagnostic};
use crate::kinds::{AnyCode, Banks, Code, Element, Kind, KindId, Text, Variant};
use crate::lexer::MOST_INT;
use crate::machine::{Cause, Flow, Machine, Raised, halt};
use crate::source::Span;
use crate::types::{Choice, Record, Type};

/// A Rust type that calls give
pub trait Given: Sized + 'static {
    /// What holds it while a model runs
    type Held: Kind;

    /// Its type in the language
    fn ty() -> Type;

    /// To what a model holds
    fn to_held(self) -> Self::Held;

    /// Takes what it is worth from the budget of the run, if it can grow without an end
    fn pay(&self, _: &mut Machine, _: Span) -> Flow<()> {
        Ok(())
    }
}

/// A Rust type that calls also take
pub trait Value: Given {
    /// From what a model holds
    fn from_held(held: Self::Held) -> Self;
}

/// What a function gives back: a value, or a `Result` of one
pub trait Outcome: 'static {
    /// What holds it
    type Held: Kind;

    /// Its type in the language
    fn ty() -> Type;

    /// To what a model holds, once it is paid for
    fn held(self, machine: &mut Machine, span: Span) -> Flow<Self::Held>;
}

impl<T: Given> Outcome for T {
    type Held = T::Held;

    fn ty() -> Type {
        T::ty()
    }

    fn held(self, machine: &mut Machine, span: Span) -> Flow<T::Held> {
        self.pay(machine, span)?;
        Ok(self.to_held())
    }
}

impl<T: Given> Outcome for Result<T, Fault> {
    type Held = Variant;

    fn ty() -> Type {
        T::ty().result()
    }

    fn held(self, machine: &mut Machine, span: Span) -> Flow<Variant> {
        match self {
            Ok(value) => Ok(Variant::of(Variant::OK, value.held(machine, span)?)),
            // a model cannot catch that its budget is used up
            Err(fault) if fault.code == FaultCode::OverBudget => {
                halt(raised_problem(&Raised::new(Cause::Step(fault), span)))
            }
            Err(fault) => Ok(Variant::of(
                Variant::ERR,
                Raised::new(Cause::Step(fault), span),
            )),
        }
    }
}

/// A value, or a problem that ends the run at the call, as a place outside of a list does
pub struct OrEnd<T>(pub Result<T, Diagnostic>);

impl<T: Given> Outcome for OrEnd<T> {
    type Held = T::Held;

    fn ty() -> Type {
        T::ty()
    }

    fn held(self, machine: &mut Machine, span: Span) -> Flow<T::Held> {
        match self.0 {
            Ok(value) => value.held(machine, span),
            Err(problem) => halt(Diagnostic { span, ..problem }),
        }
    }
}

/// A fault as a problem at its call
pub fn raised_problem(raised: &Raised) -> Diagnostic {
    let mut problem = match &*raised.cause {
        Cause::Own(reason) => Diagnostic::new(ErrorCode::Refused, raised.span, &**reason),
        Cause::Step(fault) => {
            let mut problem =
                Diagnostic::new(ErrorCode::Geometry, raised.span, raised.cause.to_string());
            problem.details.push(("code", fault.code.as_str().into()));
            problem.found = fault.measured.map(|found| found.to_string());
            problem.expected = fault.required.map(|required| required.to_string());
            let place = fault.place.map(|place| match place {
                FaultPlace::Drawing(at) => at.to_string(),
                FaultPlace::Space(at) => at.to_string(),
            });
            problem.details.extend(place.map(|place| ("near", place)));
            problem.hint = (!fault.hints.is_empty()).then(|| fault.hints.join(". "));
            problem
        }
    };
    for (function, call) in raised.calls.iter() {
        problem = problem.note(*call, format!("in `{function}`, called here"));
    }
    problem
}

macro_rules! typed {
    ($($ty:ident)*) => {$(
        impl Given for $ty {
            type Held = f64;
            fn ty() -> Type { Type::Quantity(<$ty as Typed>::DIMENSION) }
            fn to_held(self) -> f64 { self.stored() }
        }

        impl Value for $ty {
            fn from_held(held: f64) -> Self { Self::from_stored(held) }
        }
    )*};
}

typed! { Length Area Volume Angle Mass Time Force Pressure Density Torque }

macro_rules! as_it_is {
    ($($held:ty => $ty:expr;)*) => {$(
        impl Given for $held {
            type Held = $held;
            fn ty() -> Type { $ty }
            fn to_held(self) -> $held { self }
        }

        impl Value for $held {
            fn from_held(held: $held) -> Self { held }
        }
    )*};
}

as_it_is! {
    f64 => Type::NUMBER;
    i64 => Type::Whole;
    bool => Type::Truth;
    () => Type::Nothing;
}

impl Given for Text {
    type Held = Self;

    fn ty() -> Type {
        Type::Text
    }

    fn to_held(self) -> Self {
        self
    }

    fn pay(&self, machine: &mut Machine, span: Span) -> Flow<()> {
        machine.letters(self.len(), span)
    }
}

impl Value for Text {
    fn from_held(held: Self) -> Self {
        held
    }
}

macro_rules! points {
    ($($ty:ident [$($axis:ident)*] $count:literal;)*) => {$(
        impl Given for $ty {
            type Held = [f64; $count];
            fn ty() -> Type { Type::$ty }
            fn to_held(self) -> [f64; $count] { [$(self.$axis.stored()),*] }
        }

        impl Value for $ty {
            fn from_held([$($axis),*]: [f64; $count]) -> Self { Self::new($(Length::from_stored($axis)),*) }
        }
    )*};
}

points! { Point2 [x y] 2; Point3 [x y z] 3; }

/// What went wrong, as a model tells faults apart
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhichFault {
    /// A step of the SDK gave nothing
    Step(FaultCode),
    /// The model refused something by itself
    Refused,
}

impl WhichFault {
    fn all() -> Vec<(Self, String)> {
        let steps = FaultCode::ALL
            .iter()
            .map(|code| (Self::Step(*code), format!("{code:?}")));
        steps
            .chain([(Self::Refused, "Refused".to_string())])
            .collect()
    }
}

// a plain enum of Rust is an enum of the language with the same cases, so a model can match on it
macro_rules! closed {
    ($($ty:ty, $name:literal, $all:expr;)*) => {$(
        impl Given for $ty {
            type Held = Variant;

            fn ty() -> Type {
                // one declaration for each run, as equal types are the same declaration
                thread_local! {
                    static CHOICE: Rc<Choice> = Rc::new(Choice {
                        name: $name.into(),
                        cases: $all.into_iter().map(|(_, case)| Rc::new(Record { name: case.into(), fields: Vec::new() })).collect(),
                    });
                }
                Type::Enum(CHOICE.with(Rc::clone))
            }

            fn to_held(self) -> Variant {
                let tag = $all.iter().position(|(own, _)| *own == self);
                Variant { tag: tag.expect("the list has all cases"), fields: Default::default() }
            }
        }

        impl Value for $ty {
            fn from_held(held: Variant) -> Self {
                $all[held.tag].0
            }
        }
    )*};
}

closed! {
    WhichFault, "FaultCode", WhichFault::all();
    Fit, "Fit", Fit::ALL.map(|fit| (fit, format!("{fit:?}")));
}

/// An answer of the SDK that a model can look into, with a text for each of its parts
pub trait Open: Given {
    /// The name and the text of each case or field, in the order of its type
    const PARTS: &'static [(&'static str, &'static str)];
}

/// What stands in the banks of a record, from values in the order of its fields
macro_rules! banked {
    ($($value:expr),*) => {{
        #[allow(unused_mut, reason = "a case can be without fields")]
        let mut banks = Banks::default();
        $(Kind::bank_mut(&mut banks).push($value.to_held());)*
        Rc::new(banks)
    }};
}

// the shape of a case in Rust serves to take it apart, so a field that the SDK adds does not compile until it is here
macro_rules! open_enums {
    ($($ty:ident { $($doc:literal $case:ident($($field:ident: $held:ty),*) [$($shape:tt)*];)* })*) => {$(
        impl Given for $ty {
            type Held = Variant;

            fn ty() -> Type {
                thread_local! {
                    static CHOICE: Rc<Choice> = Rc::new(Choice {
                        name: stringify!($ty).into(),
                        cases: vec![$(Rc::new(Record {
                            name: stringify!($case).into(),
                            fields: vec![$((stringify!($field).into(), <$held as Given>::ty())),*],
                        })),*],
                    });
                }
                Type::Enum(CHOICE.with(Rc::clone))
            }

            fn to_held(self) -> Variant {
                let (case, fields) = match self {
                    $($($shape)* => (stringify!($case), banked!($($field),*)),)*
                };
                let tag = Self::PARTS.iter().position(|(own, _)| *own == case);
                Variant { tag: tag.expect("the list has all cases"), fields }
            }
        }

        impl Open for $ty {
            const PARTS: &'static [(&'static str, &'static str)] = &[$((stringify!($case), $doc)),*];
        }
    )*};
}

open_enums! {
    Surface {
        "a plane that faces away from the material" Flat(plane: Plane) [Surface::Flat(plane)];
        "a round wall. `hollow` means that the material lies around it, as in a hole"
            Cylinder(axis: Axis, radius: Length, hollow: bool) [Surface::Cylinder { axis, radius, hollow }];
        "the axis starts at the tip and runs into the cone. The angle is between the axis and the side"
            Cone(axis: Axis, half_angle: Angle, hollow: bool) [Surface::Cone { axis, half_angle, hollow }];
        "all points at one distance from the center"
            Sphere(center: Point3, radius: Length, hollow: bool) [Surface::Sphere { center, radius, hollow }];
        "a tube around a circle, with the radius of its middle line and that of the tube"
            Torus(axis: Axis, ring: Length, tube: Length, hollow: bool) [Surface::Torus { axis, ring, tube, hollow }];
        "a curve that is turned around an axis, such as the side of a vase" Turned(axis: Axis) [Surface::Turned { axis }];
        "any other shape" Free() [Surface::Free];
    }
    EdgeShape {
        "on one line" Straight(along: Direction) [EdgeShape::Straight { along }];
        "part of a circle, or a whole one"
            Round(center: Point3, axis: Direction, radius: Length, whole: bool) [EdgeShape::Round { center, axis, radius, whole }];
        "any other curve" Curved() [EdgeShape::Curved];
    }
}

macro_rules! open_structs {
    ($($ty:ident { $($doc:literal $field:ident: $held:ty = $value:expr;)* })*) => {$(
        impl Given for $ty {
            type Held = crate::kinds::Record;

            fn ty() -> Type {
                thread_local! {
                    static RECORD: Rc<Record> = Rc::new(Record {
                        name: stringify!($ty).into(),
                        fields: vec![$((stringify!($field).into(), <$held as Given>::ty())),*],
                    });
                }
                Type::Struct(RECORD.with(Rc::clone))
            }

            fn to_held(self) -> crate::kinds::Record {
                $(let $field: $held = ($value)(&self);)*
                banked!($($field),*)
            }
        }

        impl Open for $ty {
            const PARTS: &'static [(&'static str, &'static str)] = &[$((stringify!($field), $doc)),*];
        }
    )*};
}

open_structs! {
    Summary {
        "separate bodies" bodies: i64 = |own: &Self| whole(own.bodies);
        "separate surfaces, with those around cavities" surfaces: i64 = |own: &Self| whole(own.surfaces);
        "faces" faces: i64 = |own: &Self| whole(own.faces);
        "edges between faces" edges: i64 = |own: &Self| whole(own.edges);
        "corners where edges end" corners: i64 = |own: &Self| whole(own.corners);
        "triangles" triangles: i64 = |own: &Self| whole(own.triangles);
        "the smallest box around it" bounds: Bounds3 = |own: &Self| own.bounds;
    }
}

/// A count of the SDK
pub fn whole(count: usize) -> i64 {
    // the SDK gives its largest number for a count without an end, and a model can still add to the largest one here
    i64::try_from(count).unwrap_or(MOST_INT).min(MOST_INT)
}

/// Two answers of one call
impl<A: Given, B: Given> Given for (A, B) {
    type Held = crate::kinds::Record;

    fn ty() -> Type {
        Type::Tuple([A::ty(), B::ty()].into())
    }

    fn to_held(self) -> Self::Held {
        banked!(self.0, self.1)
    }

    fn pay(&self, machine: &mut Machine, span: Span) -> Flow<()> {
        self.0.pay(machine, span)?;
        self.1.pay(machine, span)
    }
}

/// An opaque value of the SDK
pub trait Opaque: Kind {
    /// Takes what it is worth from the budget of the run, if it can grow without an end
    fn worth(&self, _: &mut Machine, _: Span) -> Flow<()> {
        Ok(())
    }
}

impl<T: Opaque> Given for T {
    type Held = T;

    fn ty() -> Type {
        Type::Geometry(T::ID)
    }

    fn to_held(self) -> T {
        self
    }

    fn pay(&self, machine: &mut Machine, span: Span) -> Flow<()> {
        self.worth(machine, span)
    }
}

impl<T: Opaque> Value for T {
    fn from_held(held: T) -> Self {
        held
    }
}

/// Any number of values
pub struct List<T>(pub Vec<T>);

impl<T: Given> Given for List<T>
where
    T::Held: Element,
    Rc<[T::Held]>: Kind,
{
    type Held = Rc<[T::Held]>;

    fn ty() -> Type {
        T::ty().list()
    }

    fn to_held(self) -> Self::Held {
        self.0.into_iter().map(T::to_held).collect()
    }

    fn pay(&self, machine: &mut Machine, span: Span) -> Flow<()> {
        machine.elements(self.0.len(), span)?;
        self.0.iter().try_for_each(|value| value.pay(machine, span))
    }
}

impl<T: Value> Value for List<T>
where
    T::Held: Element,
    Rc<[T::Held]>: Kind,
{
    fn from_held(held: Self::Held) -> Self {
        Self(held.iter().cloned().map(T::from_held).collect())
    }
}

/// A value that may be missing. A parameter of this type may be left out
impl<T: Given> Given for Option<T> {
    type Held = Variant;

    fn ty() -> Type {
        T::ty().option()
    }

    fn to_held(self) -> Variant {
        self.map_or_else(Variant::none, |value| Variant::some(value.to_held()))
    }

    fn pay(&self, machine: &mut Machine, span: Span) -> Flow<()> {
        self.as_ref()
            .map_or(Ok(()), |value| value.pay(machine, span))
    }
}

impl<T: Value> Value for Option<T> {
    fn from_held(held: Variant) -> Self {
        (held.tag == Variant::SOME).then(|| T::from_held(held.only()))
    }
}

/// A parameter of a call
#[derive(Clone, Debug)]
pub struct Parameter {
    /// Its name
    pub name: Rc<str>,
    /// Its type. An `Option` may be left out
    pub ty: Type,
    /// Whether a call has to write the name, even where the type alone would do
    pub name_needed: bool,
}

/// Turns the codes of the arguments into the code of the call. It gives none if a code has another kind than its parameter, which
/// the checker has ruled out before
type Make = Rc<dyn Fn(Vec<AnyCode>, Span) -> Option<AnyCode>>;

/// A function of the SDK as the checker sees it
#[derive(Clone)]
pub struct Function {
    /// Its name
    pub name: &'static str,
    /// One sentence for a reader
    pub doc: &'static str,
    /// In the order of the call. The first one is the value before the dot in `x.f()`
    pub parameters: Vec<Parameter>,
    /// The type of its value
    pub result: Type,
    /// Whether values without names go by their order, as nobody could take them for each other
    pub in_order: bool,
    /// Whether it gets the printer of the run besides
    pub takes_printer: bool,
    /// Makes the code of a call
    pub make: Make,
}

impl Function {
    /// As a model would write it, for messages and lists
    pub fn signature(&self) -> String {
        format!(
            "{}({}) -> {}",
            self.name,
            self.parameters_text(),
            self.result
        )
    }

    /// The names and types of its parameters
    pub fn parameters_text(&self) -> String {
        let parameters = self.parameters.iter();
        let parameters: Vec<String> = parameters
            .map(|own| format!("{}: {}", own.name, own.ty))
            .collect();
        parameters.join(", ")
    }
}

/// The printer of the run, which lies before all other values of the outermost level
pub fn caller_printer() -> Code<Printer> {
    Code::new(|machine| Ok(Printer::bank(&machine.globals)[0].clone()))
}

/// A Rust function that takes and gives values of the language
pub trait Callable<Taken, const COUNT: usize>: 'static {
    /// The types that it takes
    fn takes() -> [Type; COUNT];

    /// The type that it gives
    fn gives() -> Type;

    /// The code of a call
    fn make(self) -> Make;
}

macro_rules! callable {
    ($count:literal $($value:ident $code:ident)*) => {
        impl<F, R: Outcome, $($value: Value),*> Callable<($($value,)*), $count> for F
        where
            F: Fn($($value),*) -> R + 'static,
        {
            fn takes() -> [Type; $count] {
                [$($value::ty()),*]
            }

            fn gives() -> Type {
                R::ty()
            }

            fn make(self) -> Make {
                let call = Rc::new(self);
                Rc::new(move |codes, span| {
                    #[allow(unused_mut, reason = "a call without arguments takes none")]
                    let mut codes = codes.into_iter();
                    $(let $code = <$value::Held as Kind>::known(codes.next()?)?;)*
                    let _ = codes;
                    let call = Rc::clone(&call);
                    Some(Kind::any(Code::new(move |machine| {
                        machine.step(span)?;
                        $(let $code = $value::from_held($code.run(machine)?);)*
                        call($($code),*).held(machine, span)
                    })))
                })
            }
        }
    };
}

callable! { 0 }
callable! { 1 A a }
callable! { 2 A a B b }
callable! { 3 A a B b C c }
callable! { 4 A a B b C c D d }
callable! { 5 A a B b C c D d E e }
callable! { 6 A a B b C c D d E e G g }
callable! { 7 A a B b C c D d E e G g H h }
callable! { 13 A a B b C c D d E e G g H h I i J j K k L l M m N n }
callable! { 14 A a B b C c D d E e G g H h I i J j K k L l M m N n O o }

/// Reads a file of an input
pub type ReadFile = Rc<dyn Fn(&[u8]) -> Result<AnyCode, Fault>>;

/// Everything of the SDK that a model can use
#[derive(Default)]
pub struct Registry {
    functions: Vec<Function>,
    constants: Vec<(&'static str, &'static str, Type, AnyCode)>,
    cases: Vec<(Type, Function)>,
    open: Vec<(Type, &'static [(&'static str, &'static str)])>,
    widenings: Vec<(Type, Type, Make)>,
    files: Vec<(Type, ReadFile)>,
}

impl Registry {
    /// Adds a function. A `!` before the name of a parameter means that a call has to write it
    pub fn function<Taken, const COUNT: usize>(
        &mut self,
        name: &'static str,
        doc: &'static str,
        names: [&'static str; COUNT],
        call: impl Callable<Taken, COUNT>,
    ) -> &mut Self {
        self.functions.push(entry(name, doc, names, call));
        self
    }

    /// Lets values without names go by their order in the function that was added last
    pub fn in_order(&mut self) -> &mut Self {
        if let Some(last) = self.functions.last_mut() {
            last.in_order = true;
        }
        self
    }

    /// Takes the first parameter away from the function that was added last, and gives it the printer of the run
    pub fn with_printer(&mut self) -> &mut Self {
        if let Some(last) = self.functions.last_mut() {
            debug_assert_eq!(
                last.parameters.first().map(|own| &own.ty),
                Some(&Type::Geometry(KindId::Printer))
            );
            last.parameters.remove(0);
            last.takes_printer = true;
            let make = Rc::clone(&last.make);
            last.make = Rc::new(move |codes, span| {
                make(
                    [Kind::any(caller_printer())]
                        .into_iter()
                        .chain(codes)
                        .collect(),
                    span,
                )
            });
        }
        self
    }

    /// Adds a case of a type of the SDK, which is made like a case of an enum
    pub fn case<T: Value, Taken, const COUNT: usize>(
        &mut self,
        name: &'static str,
        doc: &'static str,
        names: [&'static str; COUNT],
        call: impl Callable<Taken, COUNT>,
    ) -> &mut Self {
        let case = entry(name, doc, names, call);
        self.cases.push((T::ty(), case));
        self
    }

    /// Adds the texts of a type that a model can look into
    pub fn open<T: Open>(&mut self) -> &mut Self {
        self.open.push((T::ty(), T::PARTS));
        self
    }

    /// The parts of all types that a model can look into, as it would read them, and their texts
    pub fn open_parts(&self) -> impl Iterator<Item = (&Type, &'static str, String, &'static str)> {
        self.open.iter().flat_map(|(ty, parts)| {
            parts.iter().enumerate().map(move |(at, (name, doc))| {
                let text = match ty {
                    Type::Enum(choice) => {
                        let fields = &choice.cases[at].fields;
                        let fields: Vec<String> = fields
                            .iter()
                            .map(|(name, ty)| format!("{name}: {ty}"))
                            .collect();
                        match fields.as_slice() {
                            [] => format!("{ty}.{name}"),
                            fields => format!("{ty}.{name}({})", fields.join(", ")),
                        }
                    }
                    Type::Struct(record) => format!("{ty}.{name}: {}", record.fields[at].1),
                    _ => format!("{ty}.{name}"),
                };
                (ty, *name, text, *doc)
            })
        })
    }

    /// Whether some call takes a type
    pub fn takes(&self, ty: &Type) -> bool {
        let of_cases = self.cases.iter().map(|(_, case)| case);
        self.functions.iter().chain(of_cases).any(|function| {
            function
                .parameters
                .iter()
                .any(|own| own.ty == *ty || own.ty == ty.clone().option())
        })
    }

    /// Adds a value with a name, and one sentence for a reader
    pub fn constant<T: Value>(
        &mut self,
        name: &'static str,
        doc: &'static str,
        value: T,
    ) -> &mut Self {
        self.constants.push((
            name,
            doc,
            T::ty(),
            Kind::any(Code::constant(value.to_held())),
        ));
        self
    }

    /// Lets one type stand where another one is needed, which cannot fail
    pub fn widening<T: Value, U: Value>(&mut self, widen: impl Fn(T) -> U + 'static) -> &mut Self {
        self.widenings.push((T::ty(), U::ty(), widen.make()));
        self
    }

    /// Adds a type that an input reads from a file
    pub fn file<T: Value>(
        &mut self,
        read: impl Fn(&[u8]) -> Result<T, Fault> + 'static,
    ) -> &mut Self {
        let read =
            move |bytes: &[u8]| read(bytes).map(|value| Kind::any(Code::constant(value.to_held())));
        self.files.push((T::ty(), Rc::new(read)));
        self
    }

    /// All functions with a name. They differ in the type of their first parameter
    pub fn named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Function> {
        self.functions
            .iter()
            .filter(move |function| function.name == name)
    }

    /// All functions
    pub fn functions(&self) -> &[Function] {
        &self.functions
    }

    /// The value with a name
    pub fn constant_named(&self, name: &str) -> Option<(&Type, &AnyCode)> {
        self.constants
            .iter()
            .find(|(own, ..)| *own == name)
            .map(|(_, _, ty, code)| (ty, code))
    }

    /// The names of all values with what they are
    pub fn constants(&self) -> impl Iterator<Item = (&'static str, &'static str, &Type)> {
        self.constants
            .iter()
            .map(|(name, doc, ty, _)| (*name, *doc, ty))
    }

    /// All cases with their types
    pub fn cases(&self) -> impl Iterator<Item = &(Type, Function)> {
        self.cases.iter()
    }

    /// The cases of a type, if it has any
    pub fn cases_of<'a>(&'a self, ty: &'a Type) -> impl Iterator<Item = &'a Function> {
        self.cases
            .iter()
            .filter(move |(own, _)| own == ty)
            .map(|(_, case)| case)
    }

    /// How to turn one type into another one
    pub fn widen(&self, from: &Type, to: &Type) -> Option<&Make> {
        self.widenings
            .iter()
            .find(|(own, other, _)| own == from && other == to)
            .map(|(.., make)| make)
    }

    /// How to read a type from a file
    pub fn file_reader(&self, ty: &Type) -> Option<&ReadFile> {
        self.files
            .iter()
            .find(|(own, _)| own == ty)
            .map(|(_, read)| read)
    }

    /// The type of the SDK with a name
    pub fn type_named(&self, name: &str) -> Option<Type> {
        self.types().find(|ty| ty.to_string() == name)
    }

    /// The types of the SDK that some call takes or gives
    pub fn types(&self) -> impl Iterator<Item = Type> {
        fn inner(ty: &Type) -> Type {
            match ty {
                Type::List(part) | Type::Option(part) | Type::Result(part) => inner(part),
                other => other.clone(),
            }
        }
        let of_functions = self
            .functions
            .iter()
            .chain(self.cases.iter().map(|(_, case)| case));
        let of_functions = of_functions.flat_map(|function| {
            function
                .parameters
                .iter()
                .map(|own| &own.ty)
                .chain([&function.result])
        });
        let others = self
            .constants
            .iter()
            .map(|(_, _, ty, _)| ty)
            .chain(self.files.iter().map(|(ty, _)| ty));
        of_functions
            .chain(others)
            .map(inner)
            .filter(|ty| matches!(ty, Type::Geometry(_) | Type::Enum(_) | Type::Struct(_)))
    }
}

fn entry<Taken, const COUNT: usize, F: Callable<Taken, COUNT>>(
    name: &'static str,
    doc: &'static str,
    names: [&'static str; COUNT],
    call: F,
) -> Function {
    let parameters = names
        .into_iter()
        .zip(F::takes())
        .map(|(name, ty)| Parameter {
            name: name.trim_start_matches('!').into(),
            ty,
            name_needed: name.starts_with('!'),
        });
    Function {
        name,
        doc,
        parameters: parameters.collect(),
        result: F::gives(),
        in_order: false,
        takes_printer: false,
        make: call.make(),
    }
}
