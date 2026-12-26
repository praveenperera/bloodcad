//! What a program works with while it runs

use std::rc::Rc;

use crate::lexer::Span;
use crate::shapes::Thing;
use crate::units::Powers;

/// A value
#[derive(Clone, Debug)]
pub enum Value {
    /// What this evaluator cannot work out, such as the length of an edge
    Unknown,
    /// A whole number (the flag is true when derived from a rough float via `floor`/`ceil`/`round`)
    Whole(i64, bool),
    /// A number or quantity. It carries its powers, so that a wrong type shows in a run, and whether its last bits are rough
    Size(f64, Powers, bool),
    /// True or false
    Bool(bool),
    /// Letters (the flag is true when formatted from a rough value)
    Text(Rc<str>, bool),
    /// Letters around something unknown. Each piece but the last one ends in such a hole
    Letters(Rc<Vec<String>>, bool),
    /// A point (the flag is true when any coordinate is rough)
    Point(Rc<Vec<f64>>, bool),
    /// Why a step failed
    Fault(Rc<Fault>),
    /// A list
    List(Rc<Vec<Value>>),
    /// `Some(x)` or `None`
    Option(Option<Rc<Value>>),
    /// `Ok(x)` or `Err(fault)`
    Result(Result<Rc<Value>, Rc<Fault>>),
    /// A tuple
    Tuple(Rc<Vec<Value>>),
    /// A record of the program
    Record(usize, Rc<Vec<Value>>),
    /// A case of an enum
    Case(usize, usize, Rc<Vec<Value>>),
    /// A shape with a formula
    Thing(Rc<Thing>),
}

/// Why a step failed
#[derive(Clone, Debug)]
pub struct Fault {
    /// The case of `FaultCode`
    pub code: String,
    /// What the program says about it. Nothing if it is the product that says it
    pub reason: Option<Rc<str>>,
    /// The call that made it
    pub at: Span,
    /// Whether some step has looked at it, or said that it does not matter
    pub answered: std::cell::Cell<bool>,
    /// Whether the step that gave it last has no value to give, as `ensure`
    pub is_check: std::cell::Cell<bool>,
}

impl Value {
    /// No value
    pub fn unit() -> Self {
        Self::Tuple(Rc::new(Vec::new()))
    }

    /// A text
    pub fn text(text: impl Into<Rc<str>>) -> Self {
        Self::Text(text.into(), false)
    }

    /// A list
    pub fn list(all: Vec<Self>) -> Self {
        Self::List(Rc::new(all))
    }

    /// Whether any part of this value depends on `rad` or a rough transcendental call
    pub fn is_rough(&self) -> bool {
        match self {
            Self::Whole(_, rough)
            | Self::Size(_, _, rough)
            | Self::Text(_, rough)
            | Self::Letters(_, rough)
            | Self::Point(_, rough) => *rough,
            Self::List(all) | Self::Tuple(all) | Self::Record(_, all) | Self::Case(_, _, all) => {
                all.iter().any(Self::is_rough)
            }
            Self::Option(Some(own)) | Self::Result(Ok(own)) => own.is_rough(),
            _ => false,
        }
    }

    /// Whether some of it is not known
    pub fn has_holes(&self) -> bool {
        match self {
            Self::Unknown | Self::Letters(..) | Self::Thing(_) => true,
            Self::Fault(own) | Self::Result(Err(own)) => own.reason.is_none(),
            Self::List(all) | Self::Tuple(all) | Self::Record(_, all) | Self::Case(_, _, all) => {
                all.iter().any(Self::has_holes)
            }
            Self::Option(Some(own)) | Self::Result(Ok(own)) => own.has_holes(),
            _ => false,
        }
    }
}
