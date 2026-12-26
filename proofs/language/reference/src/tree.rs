//! What a program says, before anybody asks whether it makes sense

use crate::lexer::Span;
use crate::units::Powers;

/// A name and its place
pub type Named = (String, Span);

/// A whole file
#[derive(Debug, Default)]
pub struct File {
    /// Sizes that the caller may change
    pub inputs: Vec<Input>,
    /// What those have to keep to together
    pub rules: Vec<Expr>,
    /// Values outside of functions
    pub values: Vec<Let>,
    /// Functions
    pub functions: Vec<Function>,
    /// Records
    pub records: Vec<Record>,
    /// Choices of cases
    pub enums: Vec<Enum>,
}

/// `input width: Length = 60mm in 20mm..=250mm`
#[derive(Debug)]
pub struct Input {
    /// Its name
    pub name: Named,
    /// Whether a line with `///` stands above it
    pub told: bool,
    /// Its type
    pub ty: TypeName,
    /// Its value if the caller gives none
    pub default: Expr,
    /// The ends of what it may be
    pub range: Option<(Expr, Expr)>,
}

/// A function
#[derive(Debug)]
pub struct Function {
    /// Its name
    pub name: Named,
    /// What it takes
    pub params: Vec<(Named, TypeName)>,
    /// What it gives
    pub gives: TypeName,
    /// What it does
    pub body: Block,
}

/// `struct Hole { at: Point2, radius: Length }`
#[derive(Debug)]
pub struct Record {
    /// Its name
    pub name: Named,
    /// Its fields
    pub fields: Vec<(Named, TypeName)>,
}

/// `enum Mouth { Plain, Countersink(radius: Length) }`
#[derive(Debug)]
pub struct Enum {
    /// Its name
    pub name: Named,
    /// Its cases with their fields
    pub cases: Vec<(Named, Vec<(Named, TypeName)>)>,
}

/// A type as the program writes it
#[derive(Clone, Debug)]
pub struct TypeName {
    /// Its place
    pub at: Span,
    /// What it says
    pub kind: TypeKind,
}

/// The forms of a type
#[derive(Clone, Debug)]
pub enum TypeKind {
    /// `Length`, or `List<Length>`
    Name(String, Vec<TypeName>),
    /// `(Int, Length)`, or `()`
    Tuple(Vec<TypeName>),
    /// A product of quantities with their powers
    Product(Vec<(TypeName, i32)>),
}

/// Lines between braces
#[derive(Debug)]
pub struct Block {
    /// From one brace to the other
    pub at: Span,
    /// The lines
    pub steps: Vec<Step>,
}

/// A line of a block
#[derive(Debug)]
pub enum Step {
    /// Gives a value a name
    Let(Let),
    /// A value that nobody names. The last one is that of the block
    Value(Expr),
}

/// `let (x, y): Point2 = center`
#[derive(Debug)]
pub struct Let {
    /// The names, or one of them. `_` is a name that nobody can read
    pub names: Vec<Named>,
    /// Whether the names stand in brackets
    pub apart: bool,
    /// The place of all names, with the brackets
    pub names_at: Span,
    /// The type, if it is written
    pub ty: Option<TypeName>,
    /// The value
    pub value: Expr,
}

/// A value of a program
#[derive(Debug)]
pub struct Expr {
    /// Its place
    pub at: Span,
    /// Its form
    pub kind: Kind,
}

/// A value that goes into a call
#[derive(Debug)]
pub struct Arg {
    /// The name before the colon
    pub name: Option<Named>,
    /// The value
    pub value: Expr,
}

/// The forms of a value
#[derive(Debug)]
pub enum Kind {
    /// `3`
    Whole(i64),
    /// `0.5`
    Number(f64),
    /// `5mm` (the flag is true for `rad`, whose last bits depend on the library)
    Size(f64, Powers, bool),
    /// `"pin-{i}"`
    Text(Vec<TextPart>),
    /// A name
    Name(String),
    /// `.Snug`, `Fit.Snug`, or with values behind it
    Case(Option<Named>, Named, Option<Vec<Arg>>),
    /// `[a, b]`
    List(Vec<Expr>),
    /// `(a, b)`, or `()`
    Tuple(Vec<Expr>),
    /// `-a`
    Minus(Box<Expr>),
    /// `!a`
    Not(Box<Expr>),
    /// `a + b`
    Sign(&'static str, Box<Expr>, Box<Expr>),
    /// `f(a)`, and `a.f(b)` with `a` as the first of the values
    Call {
        /// The function
        name: Named,
        /// The value before the dot
        before: Option<Box<Expr>>,
        /// The values in the brackets
        args: Vec<Arg>,
    },
    /// `a.x`
    Field(Box<Expr>, Named),
    /// `a[0]`
    Place(Box<Expr>, Box<Expr>),
    /// `a?`, with the place of the sign
    Ask(Box<Expr>, Span),
    /// `{ .. }`
    Block(Block),
    /// `if a { .. } else { .. }`
    If(Box<Expr>, Block, Option<Box<Expr>>),
    /// `match a { .. }`
    Match(Box<Expr>, Vec<Arm>),
    /// `for ..`
    For(Box<Loop>),
    /// `return a`
    Return(Option<Box<Expr>>),
}

/// A piece of a text
#[derive(Debug)]
pub enum TextPart {
    /// Letters as they are
    Letters(String),
    /// A value between braces
    Value(Expr),
}

/// `.Case(x) => value`
#[derive(Debug)]
pub struct Arm {
    /// Any of these fits
    pub patterns: Vec<Pattern>,
    /// What the arm gives
    pub value: Expr,
}

/// What a value has to look like
#[derive(Debug)]
pub struct Pattern {
    /// Its place
    pub at: Span,
    /// Its form
    pub kind: PatternKind,
}

/// The forms of a pattern
#[derive(Debug)]
pub enum PatternKind {
    /// `_`
    Any,
    /// A name for whatever it is
    Name(String),
    /// A whole number
    Whole(i64),
    /// A text
    Text(String),
    /// `true` or `false`
    Bool(bool),
    /// `.Case`, with what is between its brackets
    Case {
        /// The enum, if it is written
        of: Option<Named>,
        /// The case
        name: Named,
        /// Patterns for its values, with the name before the colon
        parts: Option<Vec<(Option<Named>, Pattern)>>,
        /// Whether `..` says that some are left out
        open: bool,
    },
}

/// `for i in 0..7 if i > 2 with sum = 0 { sum + i }`
#[derive(Debug)]
pub struct Loop {
    /// The names for the element
    pub names: Vec<Named>,
    /// Whether the names stand in brackets
    pub apart: bool,
    /// The place of all names, with the brackets
    pub names_at: Span,
    /// What it goes over
    pub over: Over,
    /// Which elements it takes
    pub only: Option<Expr>,
    /// What goes from round to round, and its start
    pub with: Option<(Named, Expr)>,
    /// What a round does
    pub body: Block,
}

/// What a loop goes over
#[derive(Debug)]
pub enum Over {
    /// A list
    List(Expr),
    /// Whole numbers, and whether the last one is among them
    Range(Expr, Expr, bool),
}
