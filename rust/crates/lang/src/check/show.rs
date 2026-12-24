//! Values as letters, inside of texts and for `dbg`

use std::rc::Rc;

use bloodcad_units::Quantity;

use super::{Checker, Typed, article};
use crate::diagnostic::{Code as ErrorCode, Diagnostic};
use crate::kinds::{Code, Elements, Kind, Record, Text, Variant, of_element, of_kind};
use crate::machine::{Flow, GrowingText, Machine, Raised};
use crate::place::{Place, alone};
use crate::source::Span;
use crate::syntax::Piece;
use crate::types::Type;

/// Writes one value of a kind
type Show<K> = Rc<dyn Fn(&K) -> Flow<String>>;

/// Writes a record, or one field of it
type ShowRecord = Rc<dyn Fn(&Record) -> Flow<String>>;

/// The largest number of elements that `dbg` prints
const MOST_SHOWN: usize = 12;

/// How a value of a type prints. The kind is the one of the type
fn show<K: Kind>(ty: &Type) -> Show<K> {
    /// The same function under the kind that it is for
    fn of<K: Kind, L: Kind>(write: impl Fn(L) -> Flow<String> + 'static) -> Show<K> {
        // both are the kind of the same type, so the value moves through a record with one field
        Rc::new(move |value| write(Place::only(L::ID).read(&alone(value.clone()))?))
    }
    match ty {
        Type::Quantity(dimension) => {
            let dimension = *dimension;
            of(move |value: f64| Ok(format!("{:.6}", Quantity::new(value, dimension))))
        }
        Type::Whole => of(|value: i64| Ok(value.to_string())),
        Type::Zero => of(|(): ()| Ok("0".to_string())),
        Type::Truth => of(|value: bool| Ok(value.to_string())),
        Type::Text => of(|value: Text| Ok(value.to_string())),
        Type::Nothing => of(|(): ()| Ok("()".to_string())),
        Type::Point2 => of(|point: [f64; 2]| Ok(lengths(&point))),
        Type::Point3 => of(|point: [f64; 3]| Ok(lengths(&point))),
        Type::Tuple(parts) => {
            let fields: Vec<_> = (0..parts.len()).map(|at| field(parts, at)).collect();
            of(move |record: Record| {
                let fields: Flow<Vec<String>> = fields.iter().map(|field| field(&record)).collect();
                Ok(format!("({})", fields?.join(", ")))
            })
        }
        Type::Struct(record) => {
            let write = named_fields(record);
            of(move |own: Record| write(&own))
        }
        Type::Enum(choice) => {
            let cases: Vec<_> = choice.cases.iter().map(|case| named_fields(case)).collect();
            of(move |value: Variant| cases[value.tag](&value.fields))
        }
        Type::Option(inner) => {
            let inner = field(std::slice::from_ref(&**inner), 0);
            of(move |value: Variant| {
                if value.tag == Variant::NONE {
                    return Ok("None".to_string());
                }
                Ok(format!("Some({})", inner(&value.fields)?))
            })
        }
        Type::Result(inner) => {
            let inner = field(std::slice::from_ref(&**inner), 0);
            of(move |value: Variant| {
                if value.tag == Variant::OK {
                    return Ok(format!("Ok({})", inner(&value.fields)?));
                }
                Ok(format!("Err({})", value.only::<Raised>()?.cause))
            })
        }
        Type::List(element) if element.kind().is_list() => {
            let element = field(std::slice::from_ref(&**element), 0);
            of(move |list: Elements<Record>| listed(&list, |record| element(record)))
        }
        Type::List(element) => of_element!(element.kind(), E => {
            let element = show::<E>(element);
            of(move |list: Elements<E>| listed(&list, |value| element(value)))
        }),
        Type::Geometry(_) => Rc::new(|value| Ok(value.describe())),
    }
}

/// How a field of a record with these types prints
fn field(types: &[Type], at: usize) -> ShowRecord {
    let Some(place) = Place::of_field(types, at) else {
        unreachable!("the field is one of them")
    };
    of_kind!(types[at].kind(), K => {
        let write = show::<K>(&types[at]);
        Rc::new(move |record| write(&place.read(record)?))
    })
}

fn named_fields(own: &crate::types::Record) -> ShowRecord {
    let types: Vec<Type> = own.fields.iter().map(|(_, ty)| ty.clone()).collect();
    let names = own.fields.iter().enumerate();
    let fields: Vec<_> = names
        .map(|(at, (name, _))| (Rc::clone(name), field(&types, at)))
        .collect();
    let name = Rc::clone(&own.name);
    Rc::new(move |record| {
        if fields.is_empty() {
            return Ok(name.to_string());
        }
        let fields: Flow<Vec<String>> = fields
            .iter()
            .map(|(name, write)| Ok(format!("{name}: {}", write(record)?)))
            .collect();
        Ok(format!("{name}({})", fields?.join(", ")))
    })
}

fn listed<T>(list: &[T], write: impl Fn(&T) -> Flow<String>) -> Flow<String> {
    let more = if list.len() > MOST_SHOWN {
        format!(", .. {} in all", list.len())
    } else {
        String::new()
    };
    let shown: Flow<Vec<String>> = list.iter().take(MOST_SHOWN).map(write).collect();
    Ok(format!("[{}{more}]", shown?.join(", ")))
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

/// One part of a text with values inside
enum Part {
    Letters(Rc<str>),
    Value(Code<String>),
}

impl Checker<'_> {
    /// Letters with values inside
    pub(super) fn text(&mut self, pieces: &[Piece], span: Span) -> Typed {
        // letters alone are a constant, and `"{text}"` is a new text like any other
        if let [] | [Piece::Letters(_)] = pieces {
            let letters = match pieces {
                [Piece::Letters(letters)] => letters.as_str(),
                _ => "",
            };
            return Typed::new(Type::Text, Code::constant(Text::of_source(letters)));
        }
        let mut parts: Vec<Part> = Vec::new();
        let mut broken = false;
        for piece in pieces {
            match piece {
                Piece::Letters(letters) => parts.push(Part::Letters(letters.as_str().into())),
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
                        Some(code) if plain => parts.push(Part::Value(code)),
                        _ => broken = true,
                    }
                }
            }
        }
        if broken {
            return Typed::told(Type::Text);
        }
        let code = Code::new(move |machine: &mut Machine| {
            let mut all = GrowingText::default();
            for part in &parts {
                match part {
                    Part::Letters(letters) => all.push(machine, letters, span)?,
                    Part::Value(value) => {
                        let letters = value.run(machine)?;
                        all.push(machine, &letters, span)?;
                    }
                }
            }
            Ok(all.done())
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
            let code = value.code::<K>()?;
            Some(Code::new(move |machine| write(&code.run(machine)?)))
        })
    }
}
