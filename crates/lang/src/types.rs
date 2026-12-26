//! The types of the language, and which kind holds the values of each

use std::fmt;
use std::rc::Rc;

use feruscad_units::Dimension;

use crate::kinds::{Code, KindId};
use crate::place::{Place, Places};
use crate::source::Span;

/// A type
#[derive(Clone, Debug)]
pub enum Type {
    /// A quantity, or a plain number without a dimension
    Quantity(Dimension),
    /// A whole number
    Whole,
    /// A bare zero, which has not taken a type yet. It becomes a zero of any quantity, and an `Int` where nothing asks for one
    Zero,
    /// `true` or `false`
    Truth,
    /// Letters
    Text,
    /// What a step without a value gives
    Nothing,
    /// Two lengths
    Point2,
    /// Three lengths
    Point3,
    /// Any number of values of one type
    List(Rc<Type>),
    /// A value that may be missing
    Option(Rc<Type>),
    /// A value, or the fault that prevented it
    Result(Rc<Type>),
    /// Values without names
    Tuple(Rc<[Type]>),
    /// A record of the model
    Struct(Rc<Record>),
    /// A choice of the model
    Enum(Rc<Choice>),
    /// A scalar checked where it was made
    Refined(Rc<Refinement>),
    /// A value of the SDK, which the model cannot look into
    Geometry(KindId),
}

/// One declaration of a scalar type with a condition
pub struct Refinement {
    pub(crate) name: Rc<str>,
    pub(crate) base: Type,
    pub(crate) condition: Code<bool>,
    pub(crate) written: String,
    pub(crate) span: Span,
    pub(crate) frame: Places,
    pub(crate) value: Place,
}

impl fmt::Debug for Refinement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Refinement")
            .field("name", &self.name)
            .field("base", &self.base)
            .field("condition", &self.written)
            .finish_non_exhaustive()
    }
}

/// The fields of a record or of a case
#[derive(Debug)]
pub struct Record {
    /// Its name
    pub name: Rc<str>,
    /// In the order of the text
    pub fields: Vec<(Rc<str>, Type)>,
    /// How many values lie inside of each other in it
    depth: u32,
    /// How many values lie in it, counted all the way down
    parts: usize,
    can_fail: bool,
    asks: bool,
}

impl Record {
    /// A record or a case with its fields
    pub fn new(name: Rc<str>, fields: Vec<(Rc<str>, Type)>) -> Self {
        let depths = fields.iter().map(|(_, ty)| ty.depth());
        let depth = depths.max().unwrap_or(0).saturating_add(1);
        let parts = fields.iter().map(|(_, ty)| ty.parts());
        let parts = parts.fold(1, usize::saturating_add);
        let holds = |what| fields.iter().any(|(_, ty)| ty.holds(what));
        let (can_fail, asks) = (holds(MustUse::Failure), holds(MustUse::Ask));
        Self {
            name,
            fields,
            depth,
            parts,
            can_fail,
            asks,
        }
    }

    fn holds(&self, what: MustUse) -> bool {
        match what {
            MustUse::Failure => self.can_fail,
            MustUse::Ask => self.asks,
        }
    }
}

/// What a model has to look at, or the files would hold a mistake that nobody hears of
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MustUse {
    /// A step that may have failed
    Failure,
    /// A fit or a requirement, which holds for the parts only once their design has it
    Ask,
}

/// The cases of an enum
#[derive(Debug)]
pub struct Choice {
    /// Its name
    pub name: Rc<str>,
    /// In the order of the text
    pub cases: Vec<Rc<Record>>,
}

impl PartialEq for Type {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Quantity(a), Self::Quantity(b)) => a == b,
            (Self::List(a), Self::List(b))
            | (Self::Option(a), Self::Option(b))
            | (Self::Result(a), Self::Result(b)) => a == b,
            (Self::Tuple(a), Self::Tuple(b)) => a == b,
            // names are unique, so the same declaration is the same type
            (Self::Struct(a), Self::Struct(b)) => Rc::ptr_eq(a, b),
            (Self::Enum(a), Self::Enum(b)) => Rc::ptr_eq(a, b),
            (Self::Refined(a), Self::Refined(b)) => Rc::ptr_eq(a, b),
            (Self::Geometry(a), Self::Geometry(b)) => a == b,
            (Self::Whole, Self::Whole)
            | (Self::Zero, Self::Zero)
            | (Self::Truth, Self::Truth)
            | (Self::Text, Self::Text)
            | (Self::Nothing, Self::Nothing)
            | (Self::Point2, Self::Point2)
            | (Self::Point3, Self::Point3) => true,
            _ => false,
        }
    }
}

impl Type {
    /// A plain number
    pub const NUMBER: Self = Self::Quantity(Dimension::NONE);
    /// A length
    pub const LENGTH: Self = Self::Quantity(Dimension::LENGTH);

    /// The type of the language itself with a name, if it has no parts
    pub fn simple(name: &str) -> Option<Self> {
        match name {
            "Int" => Some(Self::Whole),
            "Bool" => Some(Self::Truth),
            "Text" => Some(Self::Text),
            "Point2" => Some(Self::Point2),
            "Point3" => Some(Self::Point3),
            _ => Dimension::named(name).map(Self::Quantity),
        }
    }

    /// A list of these
    pub fn list(self) -> Self {
        Self::List(Rc::new(self))
    }

    /// One of these, or none
    pub fn option(self) -> Self {
        Self::Option(Rc::new(self))
    }

    /// One of these, or a fault
    pub fn result(self) -> Self {
        Self::Result(Rc::new(self))
    }

    /// The scalar behind a refinement, or this type itself
    pub(crate) fn base(&self) -> &Self {
        match self {
            Self::Refined(own) => &own.base,
            other => other,
        }
    }

    /// What holds its values
    pub fn kind(&self) -> KindId {
        match self {
            Self::Quantity(_) => KindId::Real,
            Self::Whole => KindId::Whole,
            Self::Truth => KindId::Truth,
            Self::Text => KindId::Text,
            // nothing has to be known of a zero
            Self::Nothing | Self::Zero => KindId::Nothing,
            Self::Point2 => KindId::Point2,
            Self::Point3 => KindId::Point3,
            Self::List(element) => element.kind().list(),
            Self::Tuple(_) | Self::Struct(_) => KindId::Record,
            Self::Option(_) | Self::Result(_) | Self::Enum(_) => KindId::Variant,
            Self::Refined(own) => own.base.kind(),
            Self::Geometry(kind) => *kind,
        }
    }

    /// How many values lie inside of each other in it
    fn depth(&self) -> u32 {
        let inside = match self {
            Self::List(inner) | Self::Option(inner) | Self::Result(inner) => inner.depth(),
            Self::Tuple(parts) => parts.iter().map(Self::depth).max().unwrap_or(0),
            Self::Struct(record) => return record.depth,
            Self::Enum(choice) => {
                return choice
                    .cases
                    .iter()
                    .map(|case| case.depth)
                    .max()
                    .unwrap_or(1);
            }
            _ => 0,
        };
        inside.saturating_add(1)
    }

    /// How many values one of it has, counted all the way down
    fn parts(&self) -> usize {
        match self {
            Self::List(inner) | Self::Option(inner) | Self::Result(inner) => {
                inner.parts().saturating_add(1)
            }
            Self::Tuple(parts) => parts.iter().map(Self::parts).fold(1, usize::saturating_add),
            Self::Struct(record) => record.parts,
            // a value has the fields of one case
            Self::Enum(choice) => choice
                .cases
                .iter()
                .map(|case| case.parts)
                .max()
                .unwrap_or(1),
            _ => 1,
        }
    }

    /// Whether it goes past what the checker and the run can walk in a moment
    ///
    /// A tuple can hold another one many times over, so a few lines could make a type without an end. The checker asks this of every
    /// type before anything else looks at it
    pub fn is_too_large(&self) -> bool {
        self.parts() > Self::MOST_PARTS || self.depth() > Self::MOST_DEPTH
    }

    /// The most values that one of it has, counted all the way down
    pub const MOST_PARTS: usize = 100;
    /// The most values that lie inside of each other
    pub const MOST_DEPTH: u32 = 32;

    /// What a model has to use of such a value. A failure comes first, as there is nothing else to use behind one
    pub fn must_use(&self) -> Option<MustUse> {
        [MustUse::Failure, MustUse::Ask]
            .into_iter()
            .find(|what| self.holds(*what))
    }

    /// Whether it is something that has to be used, or has it somewhere in it
    pub fn holds(&self, what: MustUse) -> bool {
        match self {
            Self::Result(inner) => what == MustUse::Failure || inner.holds(what),
            Self::Geometry(kind) => what == MustUse::Ask && kind.is_ask(),
            Self::List(inner) | Self::Option(inner) => inner.holds(what),
            Self::Tuple(parts) => parts.iter().any(|part| part.holds(what)),
            Self::Struct(record) => record.holds(what),
            Self::Enum(choice) => choice.cases.iter().any(|case| case.holds(what)),
            _ => false,
        }
    }

    /// Whether a bare zero is in it that has not taken a type yet
    pub fn is_open(&self) -> bool {
        match self {
            Self::Zero => true,
            Self::List(inner) | Self::Option(inner) | Self::Result(inner) => inner.is_open(),
            Self::Tuple(parts) => parts.iter().any(Self::is_open),
            // a declaration names the types of what it holds
            _ => false,
        }
    }

    /// The same with an `Int` for each bare zero
    pub fn closed(&self) -> Self {
        match self {
            Self::Zero => Self::Whole,
            other if !other.is_open() => other.clone(),
            Self::List(inner) => inner.closed().list(),
            Self::Option(inner) => inner.closed().option(),
            Self::Result(inner) => inner.closed().result(),
            Self::Tuple(parts) => Self::Tuple(parts.iter().map(Self::closed).collect()),
            other => other.clone(),
        }
    }

    /// Whether it is a quantity or a plain number, whole ones included
    pub fn dimension(&self) -> Option<Dimension> {
        match self {
            Self::Quantity(dimension) => Some(*dimension),
            Self::Whole | Self::Zero => Some(Dimension::NONE),
            _ => None,
        }
    }

    /// The name that a type of the SDK has in the language
    pub fn geometry_name(kind: KindId) -> String {
        format!("{kind:?}")
    }

    /// All types without parts that a model can name, for a search of the nearest one
    pub fn plain_names() -> impl Iterator<Item = &'static str> {
        [
            "Int", "Bool", "Text", "Point2", "Point3", "List", "Option", "Result",
        ]
        .into_iter()
        .chain(Dimension::names())
    }
}

/// As it is written in a model
impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Quantity(dimension) => write!(f, "{dimension}"),
            Self::Whole | Self::Zero => f.write_str("Int"),
            Self::Truth => f.write_str("Bool"),
            Self::Text => f.write_str("Text"),
            Self::Nothing => f.write_str("()"),
            Self::Point2 => f.write_str("Point2"),
            Self::Point3 => f.write_str("Point3"),
            Self::List(element) => write!(f, "List<{element}>"),
            Self::Option(value) => write!(f, "Option<{value}>"),
            Self::Result(value) => write!(f, "Result<{value}>"),
            Self::Tuple(parts) => {
                f.write_str("(")?;
                for (at, part) in parts.iter().enumerate() {
                    if at > 0 {
                        f.write_str(", ")?;
                    }
                    part.fmt(f)?;
                }
                f.write_str(")")
            }
            Self::Struct(record) => f.write_str(&record.name),
            Self::Enum(choice) => f.write_str(&choice.name),
            Self::Refined(own) => f.write_str(&own.name),
            Self::Geometry(kind) => f.write_str(&Self::geometry_name(*kind)),
        }
    }
}
