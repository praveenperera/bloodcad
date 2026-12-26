//! A checked program: every name has a place, and every value a type

use std::rc::Rc;

use crate::lexer::Span;
use crate::types::Ty;
use crate::units::Powers;

/// A value to work out
#[derive(Clone, Debug)]
pub struct Node {
    /// Its place in the text
    pub at: Span,
    /// Its type
    pub ty: Ty,
    /// How to get it
    pub code: Code,
}

/// How to get a value
#[derive(Clone, Debug)]
pub enum Code {
    /// Nothing can, since an error has been told
    Wrong,
    /// A whole number
    Whole(i64),
    /// A number or quantity (the flag is true for `rad`)
    Size(f64, Powers, bool),
    /// True or false
    Bool(bool),
    /// Letters and values
    Text(Vec<Result<Node, Rc<str>>>),
    /// `None`
    Missing,
    /// `Some(x)`
    Some(Box<Node>),
    /// `Ok(x)`
    Ok(Box<Node>),
    /// `Err(fault)`
    Err(Box<Node>),
    /// A variable of the function
    Local(usize),
    /// A value outside of functions
    Global(usize),
    /// A size of the caller
    Input(usize),
    /// Something that the product names, such as `GROUND`
    Constant(String),
    /// A list
    List(Vec<Node>),
    /// A tuple, or a point if the type says so
    Tuple(Vec<Node>),
    /// `-a`
    Minus(Box<Node>),
    /// `!a`
    Not(Box<Node>),
    /// `a + b`
    Sign(&'static str, Box<Node>, Box<Node>),
    /// The same value as another type
    As(Box<Node>),
    /// A function of the program, with a value for each parameter
    Own(usize, Vec<Node>),
    /// A function of the language
    Known(&'static str, Vec<Node>),
    /// A function of the product
    Host(String, Vec<Node>),
    /// A record
    Record(usize, Vec<Node>),
    /// A case of an enum
    Case(usize, usize, Vec<Node>),
    /// A field of a record, or a coordinate of a point
    Field(Box<Node>, usize),
    /// An element of a list
    Place(Box<Node>, Box<Node>),
    /// `a?`
    Ask(Box<Node>),
    /// Steps, and the value behind them
    Block(Vec<(Vec<Option<usize>>, Node)>, Option<Box<Node>>),
    /// `if`
    If(Box<Node>, Box<Node>, Option<Box<Node>>),
    /// `match`
    Match(Box<Node>, Vec<(Vec<Shape>, Node)>),
    /// `for`
    For(Box<Rounds>),
    /// `return`
    Return(Box<Node>),
    /// Prints a value: the text of it as the program has it
    Print(Box<Node>, String),
}

/// What a value has to look like
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// Anything: a `_` at this place, or what the case of this name leaves out
    Any(Span),
    /// Anything, which gets a place
    Named(usize),
    /// A whole number
    Whole(i64),
    /// A text
    Text(String),
    /// One of several cases: how many values each of them holds, which one it is, and its values.
    /// True is the second of two, a missing value the first, and a fault the second
    Case(Vec<usize>, usize, Vec<Shape>),
}

/// A loop
#[derive(Clone, Debug)]
pub struct Rounds {
    /// The places of the element, one for each part of it
    pub names: Vec<Option<usize>>,
    /// Whether the element is taken apart
    pub apart: bool,
    /// The list, or both ends and whether the last one counts
    pub over: Result<Node, (Node, Node, bool)>,
    /// Which elements it takes
    pub only: Option<Node>,
    /// The place of what goes from round to round, and its start
    pub with: Option<(usize, Node)>,
    /// What a round does
    pub body: Node,
}

/// A function that can run
#[derive(Clone, Debug)]
pub struct Function {
    /// Its name
    pub name: String,
    /// How many places its variables take
    pub places: usize,
    /// The places of names that begin with `_`, which give up what a value in them asks of a design
    pub given_up: Vec<usize>,
    /// What it does. The first places hold what it takes
    pub body: Node,
}

/// A record or a case: its name and its fields
#[derive(Clone, Debug)]
pub struct Fields {
    /// Its name
    pub name: String,
    /// Names and types of its fields
    pub fields: Vec<(String, Ty)>,
}

/// An enum
#[derive(Clone, Debug)]
pub struct Choice {
    /// Its name
    pub name: String,
    /// Its cases
    pub cases: Vec<Fields>,
}

/// An input that a caller may change
#[derive(Clone, Debug)]
pub struct Input {
    /// Its name
    pub name: String,
    /// The place of its name
    pub at: Span,
    /// Its type
    pub ty: Ty,
    /// Its default
    pub default: Node,
    /// Both ends of what it may be
    pub range: Option<(Node, Node)>,
}

/// Names with the places of their values
pub type Places = Vec<(String, usize)>;

/// A program without errors
#[derive(Clone, Debug)]
pub struct Program {
    /// Inputs in the order of the text
    pub inputs: Vec<Input>,
    /// What those have to keep to together
    pub rules: Vec<Node>,
    /// Values outside of functions, each with the places of its steps
    pub values: Vec<(Places, usize, Node)>,
    /// Functions
    pub functions: Vec<Function>,
    /// Records
    pub records: Vec<Fields>,
    /// Enums
    pub enums: Vec<Choice>,
    /// The function `build`
    pub build: usize,
    /// The place of its name
    pub build_at: Span,
}
