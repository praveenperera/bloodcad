//! Values as letters, inside of texts and for `dbg`

use std::rc::Rc;

use bloodcad_units::Quantity;

use super::{Checker, Typed, article};
use crate::diagnostic::{Code as ErrorCode, Diagnostic};
use crate::kinds::{Banks, Code, Kind, Text, Variant, of_element, of_kind};
use crate::machine::Machine;
use crate::source::Span;
use crate::syntax::Piece;
use crate::types::{Places, Type};

/// Writes one value of a kind
type Show<K> = Rc<dyn Fn(&K) -> String>;

/// The largest number of elements that `dbg` prints
const MOST_SHOWN: usize = 12;

/// How a value of a type prints. The kind is the one of the type
fn show<K: Kind>(ty: &Type) -> Show<K> {
    /// The same function under the kind that it is for
    fn of<K: Kind, L: Kind>(write: impl Fn(&L) -> String + 'static) -> Show<K> {
        // both are the kind of the same type, so the value moves through a bank of that kind
        Rc::new(move |value: &K| {
            let mut banks = Banks::default();
            K::bank_mut(&mut banks).push(value.clone());
            L::bank(&banks).first().map(&write).unwrap_or_default()
        })
    }
    match ty {
        Type::Quantity(dimension) => {
            let dimension = *dimension;
            of(move |value: &f64| format!("{:.6}", Quantity::new(*value, dimension)))
        }
        Type::Whole => of(|value: &i64| value.to_string()),
        Type::Truth => of(|value: &bool| value.to_string()),
        Type::Text => of(|value: &Text| value.to_string()),
        Type::Nothing => of(|(): &()| "()".to_string()),
        Type::Point2 => of(|point: &[f64; 2]| lengths(point)),
        Type::Point3 => of(|point: &[f64; 3]| lengths(point)),
        Type::Tuple(parts) => {
            let fields: Vec<_> = (0..parts.len())
                .map(|at| field(&parts[at], Places::of_field(parts.iter(), at)))
                .collect();
            of(move |record: &crate::kinds::Record| {
                format!(
                    "({})",
                    fields
                        .iter()
                        .map(|field| field(record))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            })
        }
        Type::Struct(record) => {
            let write = named_fields(record);
            of(move |own: &crate::kinds::Record| write(own))
        }
        Type::Enum(choice) => {
            let cases: Vec<_> = choice.cases.iter().map(|case| named_fields(case)).collect();
            of(move |value: &Variant| cases[value.tag](&value.fields))
        }
        Type::Option(inner) => {
            let inner = field(inner, 0);
            of(move |value: &Variant| {
                if value.tag == Variant::NONE {
                    "None".to_string()
                } else {
                    format!("Some({})", inner(&value.fields))
                }
            })
        }
        Type::Result(inner) => {
            let inner = field(inner, 0);
            of(move |value: &Variant| {
                if value.tag == Variant::OK {
                    format!("Ok({})", inner(&value.fields))
                } else {
                    format!("Err({})", value.only::<crate::machine::Raised>().cause)
                }
            })
        }
        Type::List(element) if element.kind().is_list() => {
            let element = field(element, 0);
            of(move |list: &Rc<[crate::kinds::Record]>| listed(list, |record| element(record)))
        }
        Type::List(element) => of_element!(element.kind(), E => {
            let element = show::<E>(element);
            of(move |list: &Rc<[E]>| listed(list, |value| element(value)))
        }),
        Type::Geometry(_) => Rc::new(K::describe),
    }
}

fn field(ty: &Type, place: usize) -> Rc<dyn Fn(&crate::kinds::Record) -> String> {
    of_kind!(ty.kind(), K => {
        let write = show::<K>(ty);
        Rc::new(move |record| write(&K::bank(record)[place]))
    })
}

fn named_fields(own: &crate::types::Record) -> Rc<dyn Fn(&crate::kinds::Record) -> String> {
    let types: Vec<Type> = own.fields.iter().map(|(_, ty)| ty.clone()).collect();
    let fields: Vec<_> = own
        .fields
        .iter()
        .enumerate()
        .map(|(at, (name, ty))| (Rc::clone(name), field(ty, Places::of_field(&types, at))))
        .collect();
    let name = Rc::clone(&own.name);
    Rc::new(move |record| {
        if fields.is_empty() {
            return name.to_string();
        }
        let fields: Vec<String> = fields
            .iter()
            .map(|(name, write)| format!("{name}: {}", write(record)))
            .collect();
        format!("{name}({})", fields.join(", "))
    })
}

fn listed<T>(list: &[T], write: impl Fn(&T) -> String) -> String {
    let more = if list.len() > MOST_SHOWN {
        format!(", .. {} in all", list.len())
    } else {
        String::new()
    };
    format!(
        "[{}{more}]",
        list.iter()
            .take(MOST_SHOWN)
            .map(write)
            .collect::<Vec<_>>()
            .join(", ")
    )
}

fn lengths(parts: &[f64]) -> String {
    let parts: Vec<String> = parts
        .iter()
        .map(|part| {
            format!(
                "{:.6}",
                Quantity::new(*part, bloodcad_units::Dimension::LENGTH)
            )
        })
        .collect();
    format!("({})", parts.join(", "))
}

impl Checker<'_> {
    /// Letters with values inside
    pub(super) fn text(&mut self, pieces: &[Piece], span: Span) -> Typed {
        let mut parts: Vec<Code<Text>> = Vec::new();
        let mut broken = false;
        for piece in pieces {
            match piece {
                Piece::Letters(letters) => parts.push(Code::constant(letters.as_str().into())),
                Piece::Value(expr) => {
                    let Ok(value) = self.value(expr) else {
                        broken = true;
                        continue;
                    };
                    let plain = match &value.ty {
                        Type::Quantity(_)
                        | Type::Whole
                        | Type::Truth
                        | Type::Text
                        | Type::Point2
                        | Type::Point3 => true,
                        Type::Enum(choice) => {
                            choice.cases.iter().all(|case| case.fields.is_empty())
                        }
                        _ => false,
                    };
                    if !plain {
                        let problem = Diagnostic::new(
                            ErrorCode::TypeMismatch,
                            expr.span,
                            format!("{} has no letters", article(&value.ty)),
                        )
                        .mismatch(
                            "a number, a quantity, a text or a case",
                            value.ty.to_string(),
                        );
                        self.tell(problem.hint("`dbg(value)` prints anything"));
                    }
                    match self.shown(&value) {
                        Some(code) if plain => parts.push(code.map(Text::from)),
                        _ => broken = true,
                    }
                }
            }
        }
        if broken {
            return Typed::told(Type::Text);
        }
        // letters alone are made once, and `"{text}"` is a new text like any other
        if let ([only], [Piece::Letters(_)]) = (parts.as_slice(), pieces) {
            return Typed::new(Type::Text, only.clone());
        }
        let code = Code::new(move |machine: &mut Machine| {
            let mut all = String::new();
            for part in &parts {
                let part = part.run(machine)?;
                machine.letters(part.len(), span)?;
                all.push_str(&part);
            }
            Ok(Text::from(all))
        });
        Typed::new(Type::Text, code)
    }

    /// How values of a type look
    pub(super) fn writer<K: Kind>(&self, ty: &Type) -> Show<K> {
        show(ty)
    }

    /// A value as letters
    pub(super) fn shown(&self, value: &Typed) -> Option<Code<String>> {
        of_kind!(value.ty.kind(), K => {
            let write = show::<K>(&value.ty);
            Some(value.code::<K>()?.map(move |value| write(&value)))
        })
    }
}
