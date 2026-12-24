//! Choices and small records of the SDK that a model makes itself and can look into

use crate::host::Value;
use crate::kinds::Record;
use crate::machine::{Flow, Machine};
use crate::place::{Place, misplaced};
use crate::source::Span;
use crate::types::Type;

/// The values that a case or a record holds, read one after the other
pub(super) struct Fields<'r> {
    types: Vec<Type>,
    record: &'r Record,
    next: usize,
}

impl<'r> Fields<'r> {
    /// All of them, with their types in the same order
    pub(super) fn of(types: Vec<Type>, record: &'r Record) -> Self {
        Self {
            types,
            record,
            next: 0,
        }
    }

    /// The next one, and what comes after it
    pub(super) fn read<T: Value>(self, machine: &mut Machine, span: Span) -> Flow<(T, Self)> {
        let place = Place::of_field(&self.types, self.next).map_or_else(misplaced, Ok)?;
        let value = T::from_held(place.read(self.record)?, machine, span)?;
        let rest = Self {
            next: self.next + 1,
            ..self
        };
        Ok((value, rest))
    }
}

/// Holds values in the order of their fields
macro_rules! held {
    ($machine:ident, $span:ident, $($field:ident: $ty:ty),*) => {{
        let fields: Vec<(crate::types::Type, crate::kinds::AnyCode)> = vec![$({
            let value = <$ty as crate::host::Given>::to_held($field.into(), $machine, $span)?;
            (<$ty as crate::host::Given>::ty(), crate::kinds::Kind::any(crate::kinds::Code::constant(value)))
        }),*];
        match crate::place::record(fields) {
            Some(record) => record.run($machine)?,
            None => return crate::place::misplaced(),
        }
    }};
}

/// Reads values in the order of their fields, each into a variable with its name
macro_rules! read {
    ($record:expr, $machine:ident, $span:ident, $($field:ident: $ty:ty),*) => {
        let fields = crate::sdk::surfaces::options::Fields::of(vec![$(<$ty as crate::host::Given>::ty()),*], $record);
        $(let ($field, fields) = fields.read::<$ty>($machine, $span)?;)*
        let _ = fields;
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
                    $($($shape)* => (stringify!($case), held!(machine, span, $($field: $held),*)),)*
                };
                let tag = <Self as crate::host::Open>::PARTS.iter().position(|(own, _)| *own == case);
                match tag {
                    Some(tag) => Ok(crate::kinds::Variant { tag, fields }),
                    None => crate::place::misplaced(),
                }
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
