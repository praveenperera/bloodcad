//! The syntax tree: what the text says, with names and without any types

use std::rc::Rc;

use feruscad_units::Quantity;

use crate::source::Span;

/// A name where it stands
#[derive(Clone, Debug)]
pub struct Name {
    /// Its letters
    pub text: Rc<str>,
    /// Where it stands
    pub span: Span,
}

impl Name {
    /// Whether it is `_` alone, which names nothing and throws a value away
    pub fn is_nothing(&self) -> bool {
        &*self.text == "_"
    }
}

/// All of a model
#[derive(Debug, Default)]
pub struct File {
    /// What the file makes, from its first lines
    pub about: String,
    /// In the order of the text
    pub items: Vec<Item>,
}

/// What stands at the outermost level
#[derive(Debug)]
pub enum Item {
    /// A size that the caller may change
    Input(Rc<Input>),
    /// What the sizes of a caller have to keep to together
    Require(Rc<Rule>),
    /// A value
    Let(Rc<Binding>),
    /// A function
    Function(Rc<Function>),
    /// A record
    Struct(Rc<Struct>),
    /// A choice of cases
    Enum(Rc<Enum>),
    /// A scalar type with a condition
    Refined(Rc<Refined>),
    /// A named example of what a model has to do
    Test(crate::model_tests::Case),
}

/// `type Name = Base where condition`
#[derive(Debug)]
pub struct Refined {
    /// The name of the checked type
    pub name: Name,
    /// The type of the value before checking it
    pub base: TypeName,
    /// The clause keyword, which can be a name elsewhere
    pub where_span: Span,
    /// A condition on the scalar named `value`
    pub condition: Expr,
}

/// `input name: Type = default in low..=high`
#[derive(Debug)]
pub struct Input {
    /// The text above it
    pub doc: String,
    /// Its name, also for the caller
    pub name: Name,
    /// Its type
    pub ty: TypeName,
    /// Its value unless the caller gives another
    pub default: Expr,
    /// Both ends, which belong to it
    pub range: Option<(Expr, Expr)>,
}

/// `require condition, "reason"`
#[derive(Debug)]
pub struct Rule {
    /// What has to hold
    pub condition: Expr,
    /// Why, for the caller
    pub reason: Option<String>,
}

/// `let target: Type = value`
#[derive(Clone, Debug)]
pub struct Binding {
    /// What gets the value
    pub target: Target,
    /// The type, if it is written
    pub ty: Option<TypeName>,
    /// The value
    pub value: Expr,
}

/// What a `let` or a `for` gives names to
#[derive(Clone, Debug)]
pub enum Target {
    /// All of the value
    Name(Name),
    /// The parts of a point or a tuple. A part named `_` is not kept
    Parts(Vec<Name>, Span),
}

/// `fn name(parameters) -> Result { body }`
#[derive(Debug)]
pub struct Function {
    /// Its name
    pub name: Name,
    /// In the order of the call
    pub parameters: Vec<Field>,
    /// The type of its value
    pub result: Option<TypeName>,
    /// What it does
    pub body: Block,
}

/// `name: Type` of a parameter or a record
#[derive(Debug)]
pub struct Field {
    /// Its name
    pub name: Name,
    /// Its type
    pub ty: TypeName,
}

/// `struct Name { fields }`
#[derive(Debug)]
pub struct Struct {
    /// Its name
    pub name: Name,
    /// In the order of the text
    pub fields: Vec<Field>,
}

/// `enum Name { cases }`
#[derive(Debug)]
pub struct Enum {
    /// Its name
    pub name: Name,
    /// In the order of the text
    pub cases: Vec<Struct>,
}

/// A type as it is written
#[derive(Clone, Debug)]
pub struct TypeName {
    /// What is written
    pub kind: TypeKind,
    /// Where it stands
    pub span: Span,
}

/// The forms of a type
#[derive(Clone, Debug)]
pub enum TypeKind {
    /// `Length`, or `List<Solid>` with what it is made of
    Named(Name, Vec<TypeName>),
    /// `Length^4`
    Power(Box<TypeName>, i8),
    /// `Force * Length`
    Product(Box<TypeName>, Box<TypeName>),
    /// `Force / Length`
    Quotient(Box<TypeName>, Box<TypeName>),
    /// `(Length, Angle)`
    Tuple(Vec<TypeName>),
    /// Told already
    Broken,
}

/// `{ statements result }`
#[derive(Clone, Debug)]
pub struct Block {
    /// Everything before the result
    pub statements: Vec<Statement>,
    /// The last expression, which is the value of the block
    pub result: Option<Box<Expr>>,
    /// With its brackets
    pub span: Span,
}

/// One step of a block
#[derive(Clone, Debug)]
pub enum Statement {
    /// Names a value
    Let(Binding),
    /// Does something without a value, such as `ensure(..)?`
    Do(Expr),
}

/// An expression where it stands
#[derive(Clone, Debug)]
pub struct Expr {
    /// What it is
    pub kind: ExprKind,
    /// Where it stands
    pub span: Span,
    /// The longest way down to a leaf, which the parser limits, so that later steps may call themselves
    height: u32,
}

impl Expr {
    /// With the height that follows from its parts
    pub fn new(kind: ExprKind, span: Span) -> Self {
        let height = 1 + kind.tallest_part();
        Self { kind, span, height }
    }

    /// The longest way down to a leaf
    pub fn height(&self) -> u32 {
        self.height
    }
}

impl Block {
    fn height(&self) -> u32 {
        let steps = self.statements.iter().map(|statement| match statement {
            Statement::Let(binding) => binding.value.height,
            Statement::Do(value) => value.height,
        });
        steps
            .chain(self.result.iter().map(|value| value.height))
            .max()
            .unwrap_or(0)
    }
}

impl ExprKind {
    fn tallest_part(&self) -> u32 {
        fn most(parts: &[&Expr]) -> u32 {
            parts.iter().map(|part| part.height).max().unwrap_or(0)
        }
        fn arguments(all: &[Argument]) -> u32 {
            all.iter().map(|one| one.value.height).max().unwrap_or(0)
        }
        fn all(all: &[Expr]) -> u32 {
            all.iter().map(|one| one.height).max().unwrap_or(0)
        }
        match self {
            Self::Real(_)
            | Self::Whole(_)
            | Self::Bool(_)
            | Self::Name(_)
            | Self::Return(None)
            | Self::Broken => 0,
            Self::Text(pieces) => pieces
                .iter()
                .map(|piece| match piece {
                    Piece::Letters(_) => 0,
                    Piece::Value(value) => value.height,
                })
                .max()
                .unwrap_or(0),
            Self::Case { arguments: a, .. } | Self::Call { arguments: a, .. } => arguments(a),
            Self::Method {
                target,
                arguments: a,
                ..
            } => arguments(a).max(target.height),
            Self::Field { target, .. } => target.height,
            Self::Index { target, index } => most(&[target, index]),
            Self::Unary(_, value) | Self::Try { value, .. } | Self::Return(Some(value)) => {
                value.height
            }
            Self::Binary { left, right, .. } => most(&[left, right]),
            Self::If {
                condition,
                then,
                otherwise,
            } => condition
                .height
                .max(then.height())
                .max(otherwise.as_ref().map_or(0, Block::height)),
            Self::Match { value, arms } => arms
                .iter()
                .map(|arm| arm.value.height)
                .max()
                .unwrap_or(0)
                .max(value.height),
            Self::For(step) => {
                let source = match &step.source {
                    Series::Range { from, to, .. } => most(&[from, to]),
                    Series::List(list) => list.height,
                };
                let guard = step.guard.as_ref().map_or(0, |guard| guard.height);
                let state = step.state.as_ref().map_or(0, |(_, start)| start.height);
                source.max(guard).max(state).max(step.body.height())
            }
            Self::Block(block) => block.height(),
            Self::List(parts) | Self::Tuple(parts) => all(parts),
        }
    }
}

/// The forms of an expression
#[derive(Clone, Debug)]
pub enum ExprKind {
    /// `2.5mm` or `0.5`
    Real(Quantity),
    /// `3`
    Whole(i64),
    /// `true`
    Bool(bool),
    /// `"pin-{i}"`
    Text(Vec<Piece>),
    /// A variable or an input. One that starts with a capital may be a constant or `None`
    Name(Name),
    /// `.Case(arguments)`, or with the type before the dot
    Case {
        /// The enum, if it is written
        ty: Option<Name>,
        /// The case
        case: Name,
        /// What it holds. A case without brackets has none
        arguments: Vec<Argument>,
    },
    /// `f(arguments)`, or `Record(arguments)`
    Call {
        /// The function or the record
        name: Name,
        /// In the order of the text
        arguments: Vec<Argument>,
    },
    /// `value.f(arguments)`
    Method {
        /// The first argument
        target: Box<Expr>,
        /// The function
        name: Name,
        /// The others, in the order of the text
        arguments: Vec<Argument>,
    },
    /// `value.field`
    Field {
        /// The record or the point
        target: Box<Expr>,
        /// Its field
        name: Name,
    },
    /// `list[place]`
    Index {
        /// The list
        target: Box<Expr>,
        /// Counted from 0
        index: Box<Expr>,
    },
    /// `-value` or `!value`
    Unary(Unary, Box<Expr>),
    /// `left + right` and the like
    Binary {
        /// What is done
        operator: Binary,
        /// Where the sign stands
        sign: Span,
        /// Before the sign
        left: Box<Expr>,
        /// Behind the sign
        right: Box<Expr>,
    },
    /// `value?`
    Try {
        /// Before the sign
        value: Box<Expr>,
        /// Where the sign stands. Brackets around it all widen the span of the whole
        sign: Span,
    },
    /// `if condition { } else { }`
    If {
        /// Has to be a `Bool`
        condition: Box<Expr>,
        /// If it holds
        then: Block,
        /// Otherwise. `else if` is a block with an `If` in it
        otherwise: Option<Block>,
    },
    /// `match value { arms }`
    Match {
        /// What is looked at
        value: Box<Expr>,
        /// Tried from the first to the last
        arms: Vec<Arm>,
    },
    /// `for target in source if guard with name = start { body }`
    For(Box<For>),
    /// `{ .. }` as a value
    Block(Block),
    /// `[a, b]`
    List(Vec<Expr>),
    /// `(a, b)`
    Tuple(Vec<Expr>),
    /// `return value`
    Return(Option<Box<Expr>>),
    /// Told already
    Broken,
}

/// A part of a text
#[derive(Clone, Debug)]
pub enum Piece {
    /// Letters as they are
    Letters(String),
    /// `{value}`
    Value(Expr),
}

/// A value for a parameter
#[derive(Clone, Debug)]
pub struct Argument {
    /// `name:`, if it is written
    pub name: Option<Name>,
    /// The value
    pub value: Expr,
}

/// One arm of a `match`
#[derive(Clone, Debug)]
pub struct Arm {
    /// What it takes
    pub pattern: Pattern,
    /// Its value
    pub value: Expr,
}

/// A loop with an end that is known before it starts
#[derive(Clone, Debug)]
pub struct For {
    /// Gets each element
    pub target: Target,
    /// What it goes over
    pub source: Series,
    /// Leaves out elements for which it does not hold
    pub guard: Option<Expr>,
    /// The value that each round hands to the next, and its start
    pub state: Option<(Name, Expr)>,
    /// One round
    pub body: Block,
}

/// What a loop goes over
#[derive(Clone, Debug)]
pub enum Series {
    /// `from..to`, or `from..=to` with its end
    Range {
        /// The first one
        from: Expr,
        /// The end
        to: Expr,
        /// Whether the end belongs to it
        with_end: bool,
    },
    /// The elements of a list
    List(Expr),
}

/// Signs with one operand
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unary {
    /// `-`
    Minus,
    /// `!`
    Not,
}

/// Signs with two operands
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binary {
    /// `+`
    Add,
    /// `-`
    Subtract,
    /// `*`
    Multiply,
    /// `/`
    Divide,
    /// `%`
    Remainder,
    /// `==`
    Equal,
    /// `!=`
    NotEqual,
    /// `<`
    Less,
    /// `<=`
    AtMost,
    /// `>`
    More,
    /// `>=`
    AtLeast,
    /// `&&`
    And,
    /// `||`
    Or,
}

/// What an arm takes
#[derive(Clone, Debug)]
pub struct Pattern {
    /// Its form
    pub kind: PatternKind,
    /// Where it stands
    pub span: Span,
}

/// The forms of a pattern
#[derive(Clone, Debug)]
pub enum PatternKind {
    /// `_`
    Any,
    /// `name` takes everything and names it
    Name(Name),
    /// `.Case(parts)`, `Some(x)` or `None`
    Case {
        /// The enum, if it is written
        ty: Option<Name>,
        /// The case
        case: Name,
        /// What to do with what it holds
        parts: Vec<PatternPart>,
        /// Whether `..` leaves out the rest
        open: bool,
    },
    /// `3` or `-3`
    Whole(i64),
    /// `true`
    Bool(bool),
    /// `"box"`
    Text(String),
    /// `.A | .B`
    Either(Vec<Pattern>),
    /// Told already
    Broken,
}

/// `field: pattern`, or `field` for a name of its own
#[derive(Clone, Debug)]
pub struct PatternPart {
    /// The field, if it is written
    pub field: Option<Name>,
    /// What it takes
    pub pattern: Pattern,
}
