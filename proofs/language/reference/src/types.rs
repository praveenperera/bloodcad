//! Types, and which one goes where another is asked for

use crate::lexer::Span;
use crate::units::{NUMBER, Powers};

/// The type of a value
#[derive(Clone, Debug, PartialEq)]
pub enum Ty {
    /// An error has been told about it, so nothing more is said
    Wrong,
    /// Nothing comes out here, as behind `return`
    Never,
    /// Not known yet: what `None` or `[]` at this place holds
    Open(Span),
    /// A bare `0`, which fits every quantity
    Zero,
    /// A whole number
    Int,
    /// A plain number or a quantity
    Size(Powers),
    /// True or false
    Bool,
    /// Letters
    Text,
    /// A point with two or three lengths
    Point(usize),
    /// Why a step failed
    Fault,
    /// Something that only calls look into, such as `Solid`
    Shape(String),
    /// `List<T>`
    List(Box<Ty>),
    /// `Option<T>`
    Option(Box<Ty>),
    /// `Result<T>`
    Result(Box<Ty>),
    /// `(A, B)`, and `()` for no value
    Tuple(Vec<Ty>),
    /// A record, by its place in the table
    Record(usize),
    /// An enum, by its place in the table
    Enum(usize),
}

/// A plain number
pub const PLAIN: Ty = Ty::Size(NUMBER);

/// Enums that a length can stand for, at the start of the table
pub const FIRST_ENUMS: [&str; 2] = ["SpringWire", "Tolerance"];

/// Shapes that stand for another one, as the documentation tells them
const STANDS_FOR: [(&str, &str); 21] = [
    ("Loop", "Drawing"),
    ("Direction", "Axis"),
    ("Fit", "Gap"),
    ("Part", "FitSide"),
    ("Part", "PartItem"),
    ("PartItem", "FitSide"),
    ("Part", "Member"),
    ("Part", "MotionPart"),
    ("FaceFinder", "FaceChoice"),
    ("Face", "FaceChoice"),
    ("Faces", "FaceChoice"),
    ("EdgeFinder", "EdgeChoice"),
    ("Edge", "EdgeChoice"),
    ("Edges", "EdgeChoice"),
    ("EdgeRound", "EdgeChoice"),
    ("Length", "Graded"),
    ("Font", "File"),
    ("Assembly", "Member"),
    ("RigidGroup", "Member"),
    ("Assembly", "Subassembly"),
    ("RigidGroup", "Subassembly"),
];

impl Ty {
    /// No value
    pub fn unit() -> Self {
        Self::Tuple(Vec::new())
    }

    /// `List<T>`
    pub fn list(of: Self) -> Self {
        Self::List(Box::new(of))
    }

    /// `Option<T>`
    pub fn option(of: Self) -> Self {
        Self::Option(Box::new(of))
    }

    /// `Result<T>`
    pub fn result(of: Self) -> Self {
        Self::Result(Box::new(of))
    }

    /// The powers of a number or quantity
    pub fn powers(&self) -> Option<Powers> {
        match self {
            Self::Zero | Self::Int => Some(NUMBER),
            Self::Size(powers) => Some(*powers),
            _ => None,
        }
    }

    /// The first place that is not known yet
    pub fn open(&self) -> Option<Span> {
        match self {
            Self::Open(at) => Some(*at),
            Self::List(of) | Self::Option(of) | Self::Result(of) => of.open(),
            Self::Tuple(parts) => parts.iter().find_map(Self::open),
            _ => None,
        }
    }

    /// A type for good: a zero that nobody asked a unit of is a whole number
    pub fn settled(&self) -> Self {
        match self {
            Self::Zero => Self::Int,
            Self::List(of) => Self::list(of.settled()),
            Self::Option(of) => Self::option(of.settled()),
            Self::Result(of) => Self::result(of.settled()),
            Self::Tuple(parts) => Self::Tuple(parts.iter().map(Self::settled).collect()),
            other => other.clone(),
        }
    }

    /// What the values beside one of this type are taken for. Nothing while its type is not settled
    pub fn hint(&self) -> Option<Self> {
        let is_settled = self.open().is_none() && self.settled() == *self;
        (is_settled && !matches!(self, Self::Wrong | Self::Never) && *self != Self::unit())
            .then(|| self.clone())
    }

    /// Whether a value of this type goes where the other one is asked for
    pub fn fits(&self, wanted: &Self) -> bool {
        match (self, wanted) {
            (Self::Wrong | Self::Never | Self::Open(_), _) | (_, Self::Wrong | Self::Open(_)) => {
                true
            }
            (Self::Zero, Self::Int | Self::Size(_)) | (Self::Int, Self::Size(NUMBER)) => true,
            (Self::List(own), Self::List(of)) => own.fits(of),
            // what an option or a result holds has to be the very type, unless the text says it in the same breath
            (Self::Option(own), Self::Option(of)) | (Self::Result(own), Self::Result(of)) => {
                own.fits_in_place(of)
            }
            (own, Self::Option(of)) => own.fits(of),
            (Self::Text, Self::Shape(of)) => of == "FaceName" || of == "Member",
            (Self::Tuple(own), Self::Tuple(of)) => {
                own.len() == of.len() && own.iter().zip(of).all(|(own, of)| own.fits_in_place(of))
            }
            (Self::Tuple(own), Self::Point(count)) => {
                own.len() == *count && own.iter().all(|own| *own == Self::Zero)
            }
            // how far a part goes is a length for a slide and an angle for a turn
            (Self::Size(powers), Self::Shape(of)) if of == "PlayLimit" => {
                [crate::units::LENGTH, crate::units::ANGLE].contains(powers)
            }
            (Self::Size(powers), Self::Shape(of)) => {
                *powers == crate::units::LENGTH && matches!(of.as_str(), "Gap" | "Graded")
            }
            (Self::Zero, Self::Shape(of)) => matches!(of.as_str(), "Gap" | "Graded" | "PlayLimit"),
            // the wire of a spring, for which its diameter goes, and a tolerance both ways
            (Self::Size(powers), Self::Enum(0 | 1)) => *powers == crate::units::LENGTH,
            (Self::Zero, Self::Enum(0 | 1)) => true,
            (Self::Point(3), Self::Shape(of)) => of == "Move",
            (Self::Tuple(own), Self::Shape(of)) => {
                of == "Move" && own.len() == 3 && own.iter().all(|own| *own == Self::Zero)
            }
            (Self::Shape(own), Self::Shape(of)) => {
                own == of || STANDS_FOR.contains(&(own.as_str(), of.as_str()))
            }
            (own, wanted) => own == wanted,
        }
    }

    /// As [`Self::fits`], but a whole number is no number with a fraction, and a value no option
    fn fits_in_place(&self, wanted: &Self) -> bool {
        match (self, wanted) {
            (Self::Wrong | Self::Never | Self::Open(_), _) | (_, Self::Wrong | Self::Open(_)) => {
                true
            }
            (Self::Zero, Self::Int | Self::Size(_)) => true,
            (Self::List(own), Self::List(of))
            | (Self::Option(own), Self::Option(of))
            | (Self::Result(own), Self::Result(of)) => own.fits_in_place(of),
            (Self::Tuple(own), Self::Tuple(of)) => {
                own.len() == of.len() && own.iter().zip(of).all(|(own, of)| own.fits_in_place(of))
            }
            (Self::Tuple(own), Self::Point(count)) => {
                own.len() == *count && own.iter().all(|own| *own == Self::Zero)
            }
            (own, wanted) => own == wanted,
        }
    }

    /// The type that values of both types fit into, if there is one
    pub fn joined(&self, other: &Self) -> Option<Self> {
        if self.fits(other) && !matches!(other, Self::Open(_) | Self::Never) {
            if let (Self::List(own), Self::List(of)) | (Self::Option(own), Self::Option(of)) =
                (self, other)
                && let Some(both) = own.joined(of)
            {
                return Some(match self {
                    Self::List(_) => Self::list(both),
                    _ => Self::option(both),
                });
            }
            return Some(other.clone());
        }
        if other.fits(self) {
            return Some(self.clone());
        }
        match (self, other) {
            (Self::List(own), Self::List(of)) => own.joined(of).map(Self::list),
            (Self::Option(own), Self::Option(of)) => own.joined(of).map(Self::option),
            (Self::Result(own), Self::Result(of)) => own.joined(of).map(Self::result),
            (Self::Tuple(own), Self::Tuple(of)) if own.len() == of.len() => {
                let parts = own.iter().zip(of).map(|(own, of)| own.joined(of));
                parts.collect::<Option<Vec<_>>>().map(Self::Tuple)
            }
            _ => None,
        }
    }

    /// The code of the error where this type stands and the other one is asked for
    pub fn mismatch(&self, wanted: &Self) -> &'static str {
        if let Self::Result(own) = self
            && own.open().is_some()
            && !matches!(wanted, Self::Result(_))
        {
            return "cannot_infer";
        }
        if let Self::Result(own) = self
            && !matches!(wanted, Self::Result(_))
            && own.fits(wanted)
        {
            return "ignored_failure";
        }
        let inner = match wanted {
            Self::Option(of) if !matches!(self, Self::Option(_)) => of,
            _ => wanted,
        };
        match (self.powers(), wanted.powers()) {
            (Some(own), Some(of)) if own == of => "type_mismatch",
            (Some(NUMBER), Some(_)) => "missing_unit",
            (Some(_), Some(_)) => "unit_mismatch",
            _ if *self == Self::Shape("Path".into())
                && matches!(inner, Self::Shape(of) if of == "Drawing" || of == "Loop") =>
            {
                "open_path"
            }
            _ => "type_mismatch",
        }
    }
}
