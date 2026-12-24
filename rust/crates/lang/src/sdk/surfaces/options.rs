//! Choices and small records of the SDK that a model makes itself and can look into

use crate::host::Value;
use crate::kinds::{AnyCode, Code, Kind, Record};
use crate::machine::{Flow, Machine};
use crate::place::{Place, misplaced, record};
use crate::source::Span;
use crate::types::Type;

/// Reads the values that a case or a record holds, one after the other
pub(super) struct Reading<'r> {
    types: Vec<Type>,
    record: &'r Record,
    next: usize,
    machine: &'r mut Machine,
    span: Span,
}

impl<'r> Reading<'r> {
    /// All of them, with their types in the same order
    pub(super) fn of(
        types: Vec<Type>,
        record: &'r Record,
        machine: &'r mut Machine,
        span: Span,
    ) -> Self {
        Self {
            types,
            record,
            next: 0,
            machine,
            span,
        }
    }

    /// The next one, and what comes after it
    pub(super) fn read<T: Value>(self) -> Flow<(T, Self)> {
        let place = Place::of_field(&self.types, self.next).map_or_else(misplaced, Ok)?;
        let value = T::from_held(place.read(self.record)?, self.machine, self.span)?;
        let next = self.next + 1;
        Ok((value, Self { next, ..self }))
    }
}

/// Puts values into a record, one after the other
pub(super) struct Writing<'m> {
    fields: Vec<(Type, AnyCode)>,
    machine: &'m mut Machine,
    span: Span,
}

impl<'m> Writing<'m> {
    /// None so far
    pub(super) fn new(machine: &'m mut Machine, span: Span) -> Self {
        Self {
            fields: Vec::new(),
            machine,
            span,
        }
    }

    /// With one more
    pub(super) fn with<T: Value>(mut self, value: T) -> Flow<Self> {
        let held = value.to_held(self.machine, self.span)?;
        self.fields.push((T::ty(), Kind::any(Code::constant(held))));
        Ok(self)
    }

    /// The record with all of them
    pub(super) fn done(self) -> Flow<Record> {
        record(self.fields).map_or_else(misplaced, |made| made.run(self.machine))
    }
}

/// Reads values in the order of their fields, each into a variable with its name
macro_rules! read {
    ($record:expr, $machine:ident, $span:ident, $($field:ident: $ty:ty),*) => {
        let types = vec![$(<$ty as crate::host::Given>::ty()),*];
        let rest = crate::sdk::surfaces::options::Reading::of(types, $record, $machine, $span);
        $(let ($field, rest) = rest.read::<$ty>()?;)*
        let _ = rest;
    };
}

/// The record that holds variables in the order of its fields
macro_rules! written {
    ($machine:ident, $span:ident, $($field:ident: $ty:ty),*) => {
        crate::sdk::surfaces::options::Writing::new($machine, $span)$(.with::<$ty>($field.into())?)*.done()?
    };
}

/// Enums of the SDK, with a text for each case
///
/// The shape of a case in Rust takes it apart and makes it again. So a case or a field that the SDK adds does not compile until it
/// is here
macro_rules! choices {
    ($($ty:ident { $($doc:literal $case:ident($($field:ident: $held:ty),*) [$($shape:tt)*];)* })*) => {$(
        impl crate::host::Given for $ty {
            type Held = crate::kinds::Variant;

            fn ty() -> crate::types::Type {
                // one declaration for each run, as equal types are the same declaration
                thread_local! {
                    static CHOICE: std::rc::Rc<crate::types::Choice> = std::rc::Rc::new(crate::types::Choice {
                        name: stringify!($ty).into(),
                        cases: vec![$(std::rc::Rc::new(crate::types::Record::new(
                            stringify!($case).into(),
                            vec![$((stringify!($field).into(), <$held as crate::host::Given>::ty())),*],
                        ))),*],
                    });
                }
                crate::types::Type::Enum(CHOICE.with(std::rc::Rc::clone))
            }

            fn to_held(self, machine: &mut crate::machine::Machine, span: crate::source::Span) -> crate::machine::Flow<Self::Held> {
                let (case, fields) = match self {
                    $($($shape)* => (stringify!($case), written!(machine, span, $($field: $held),*)),)*
                };
                let tag = <Self as crate::host::Open>::PARTS.iter().position(|(own, _)| *own == case);
                tag.map_or_else(crate::place::misplaced, |tag| Ok(crate::kinds::Variant { tag, fields }))
            }
        }

        impl crate::host::Value for $ty {
            fn from_held(held: Self::Held, machine: &mut crate::machine::Machine, span: crate::source::Span) -> crate::machine::Flow<Self> {
                let case = <Self as crate::host::Open>::PARTS.get(held.tag).map(|(name, _)| *name);
                $(if case == Some(stringify!($case)) {
                    read!(&held.fields, machine, span, $($field: $held),*);
                    $(let $field = $field.into();)*
                    return Ok($($shape)*);
                })*
                crate::place::misplaced()
            }
        }

        impl crate::host::Open for $ty {
            const PARTS: &'static [(&'static str, &'static str)] = &[$((stringify!($case), $doc)),*];
        }
    )*};
}

/// Structs of the SDK, with a text for each field, in the same way
macro_rules! records {
    ($($ty:ident { $($doc:literal $field:ident: $held:ty;)* })*) => {$(
        impl crate::host::Given for $ty {
            type Held = crate::kinds::Record;

            fn ty() -> crate::types::Type {
                thread_local! {
                    static RECORD: std::rc::Rc<crate::types::Record> = std::rc::Rc::new(crate::types::Record::new(
                        stringify!($ty).into(),
                        vec![$((stringify!($field).into(), <$held as crate::host::Given>::ty())),*],
                    ));
                }
                crate::types::Type::Struct(RECORD.with(std::rc::Rc::clone))
            }

            fn to_held(self, machine: &mut crate::machine::Machine, span: crate::source::Span) -> crate::machine::Flow<Self::Held> {
                let Self { $($field),* } = self;
                Ok(written!(machine, span, $($field: $held),*))
            }
        }

        impl crate::host::Value for $ty {
            fn from_held(held: Self::Held, machine: &mut crate::machine::Machine, span: crate::source::Span) -> crate::machine::Flow<Self> {
                read!(&held, machine, span, $($field: $held),*);
                Ok(Self { $($field: $field.into()),* })
            }
        }

        impl crate::host::Open for $ty {
            const PARTS: &'static [(&'static str, &'static str)] = &[$((stringify!($field), $doc)),*];
        }
    )*};
}
