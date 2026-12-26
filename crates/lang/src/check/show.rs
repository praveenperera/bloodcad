//! Values as letters, inside of texts and for `dbg`

use std::fmt;
use std::rc::Rc;

use feruscad_units::Quantity;

use super::{Checker, Typed, article};
use crate::diagnostic::{Code as ErrorCode, Diagnostic};
use crate::kinds::{Code, Elements, Kind, Record, Text, Variant, of_element, of_kind};
use crate::machine::{Flow, GrowingText, Machine, Raised, Real};
use crate::place::{Place, Places, alone};
use crate::source::Span;
use crate::syntax::Piece;
use crate::types::Type;

/// The largest number of elements that `dbg` prints
const MOST_SHOWN: usize = 12;

/// The most letters of one value that `dbg` prints
const MOST_LETTERS: usize = 4000;

/// The most letters of the source that `dbg` prints before a value
const MOST_WRITTEN: usize = 400;

/// Letters for a person, up to a most
///
/// A value can hold another one many times over, so printing all of it could take work without an end where making it took none.
/// Whatever writes stops at a full line
struct Line {
    letters: String,
    most: usize,
    full: bool,
}

impl Line {
    fn up_to(most: usize) -> Self {
        Self {
            letters: String::new(),
            most,
            full: false,
        }
    }

    /// Whatever writes many pieces ends with the first one that finds the line full
    fn write(&mut self, value: impl fmt::Display) {
        _ = fmt::Write::write_fmt(self, format_args!("{value}"));
    }

    fn push(&mut self, letters: &str) {
        if self.full {
            return;
        }
        let left = self.most - self.letters.len();
        if letters.len() <= left {
            self.letters.push_str(letters);
            return;
        }
        self.letters
            .push_str(&letters[..letters.floor_char_boundary(left)]);
        self.letters.push_str(" ..");
        self.full = true;
    }

    fn done(self) -> String {
        self.letters
    }
}

impl fmt::Write for Line {
    fn write_str(&mut self, letters: &str) -> fmt::Result {
        self.push(letters);
        if self.full { Err(fmt::Error) } else { Ok(()) }
    }
}

/// Writes a value of a type. The kind is the one of the type
fn write<K: Kind>(ty: &Type, value: &K, line: &mut Line) -> Flow<()> {
    write_held(ty, &alone(value.clone()), line)
}

/// Writes the only value in a record
///
/// It knows the kind from the type alone. With the kind as a parameter, the code for each kind would hold a branch for every other
/// one, and the size of the program would grow with the square of their number
fn write_held(ty: &Type, held: &Record, line: &mut Line) -> Flow<()> {
    fn of<K: Kind>(held: &Record) -> Flow<K> {
        Place::only(K::ID).read(held)
    }
    if line.full {
        return Ok(());
    }
    match ty {
        Type::Quantity(dimension) => {
            line.push(&format!(
                "{:.6}",
                Quantity::new(of::<Real>(held)?.get(), *dimension)
            ));
        }
        Type::Refined(own) => write_held(&own.base, held, line)?,
        Type::Whole => line.push(&of::<i64>(held)?.to_string()),
        Type::Zero => line.push("0"),
        Type::Truth => line.push(&of::<bool>(held)?.to_string()),
        Type::Text => line.push(of::<Text>(held)?.letters()),
        Type::Nothing => line.push("()"),
        Type::Point2 => line.push(&lengths(&of::<[Real; 2]>(held)?)),
        Type::Point3 => line.push(&lengths(&of::<[Real; 3]>(held)?)),
        Type::Tuple(parts) => {
            let names = parts.iter().map(|part| (None, part));
            write_fields(names, &of(held)?, line)?;
        }
        Type::Struct(record) => write_named(record, &of(held)?, line)?,
        Type::Enum(choice) => {
            let value: Variant = of(held)?;
            write_named(&choice.cases[value.tag], &value.fields, line)?;
        }
        Type::Option(inner) => {
            let value: Variant = of(held)?;
            if value.tag == Variant::NONE {
                line.push("None");
            } else {
                line.push("Some");
                write_fields([(None, &**inner)], &value.fields, line)?;
            }
        }
        Type::Result(inner) => {
            let value: Variant = of(held)?;
            if value.tag == Variant::OK {
                line.push("Ok");
                write_fields([(None, &**inner)], &value.fields, line)?;
            } else {
                line.push("Err(");
                let raised: Raised = value.only()?;
                raised.mark_printed();
                line.write(raised.cause());
                line.push(")");
            }
        }
        // each element of a list of lists lies in a record of its own
        Type::List(element) if element.kind().is_list() => {
            let list: Elements<Record> = of(held)?;
            write_list(&list, line, |record, line| {
                // the record of an element holds nothing else
                write_held(element, record, line)
            })?;
        }
        Type::List(element) => of_element!(element.kind(), E => {
            let list: Elements<E> = of(held)?;
            write_list(&list, line, |value, line| write(element, value, line))?;
        }),
        Type::Geometry(kind) => {
            let words = of_kind!(*kind, K => of::<K>(held)?.describe());
            line.push(&words);
        }
    }
    Ok(())
}

/// Writes what a record holds in brackets, with the names that it has
fn write_fields<'t>(
    fields: impl IntoIterator<Item = (Option<&'t str>, &'t Type)>,
    record: &Record,
    line: &mut Line,
) -> Flow<()> {
    let (names, types): (Vec<_>, Vec<&Type>) = fields.into_iter().unzip();
    let (_, places) = Places::of_fields(types.iter().copied());
    line.push("(");
    for (at, ((name, ty), place)) in names.iter().zip(types).zip(places).enumerate() {
        if line.full {
            break;
        }
        if at > 0 {
            line.push(", ");
        }
        if let Some(name) = name {
            line.push(name);
            line.push(": ");
        }
        of_kind!(ty.kind(), K => write::<K>(ty, &place.read(record)?, line)?);
    }
    line.push(")");
    Ok(())
}

fn write_named(own: &crate::types::Record, record: &Record, line: &mut Line) -> Flow<()> {
    line.push(&own.name);
    if own.fields.is_empty() {
        return Ok(());
    }
    let fields = own.fields.iter().map(|(name, ty)| (Some(&**name), ty));
    write_fields(fields, record, line)
}

fn write_list<T>(
    list: &Elements<T>,
    line: &mut Line,
    write: impl Fn(&T, &mut Line) -> Flow<()>,
) -> Flow<()> {
    line.push("[");
    for (at, value) in list.start(MOST_SHOWN).iter().enumerate() {
        if at > 0 {
            line.push(", ");
        }
        write(value, line)?;
    }
    if list.len() > MOST_SHOWN {
        line.push(&format!(", .. {} in all", list.len()));
    }
    line.push("]");
    Ok(())
}

fn lengths(parts: &[Real]) -> String {
    let parts: Vec<String> = parts
        .iter()
        .map(|part| {
            format!(
                "{:.6}",
                Quantity::new(part.get(), feruscad_units::Dimension::LENGTH)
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
                        | Type::Refined(_)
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

    /// A value as letters. Only what has no parts goes into a text, so it needs no end
    fn shown(&self, value: &Typed) -> Option<Code<String>> {
        let ty = value.ty.clone();
        of_kind!(ty.kind(), K => {
            let code = value.code::<K>()?;
            Some(Code::new(move |machine| {
                let mut line = Line::up_to(usize::MAX);
                write(&ty, &code.run(machine)?, &mut line)?;
                Ok(line.done())
            }))
        })
    }
}

/// A value of a kind that never gets long, such as a number
pub(super) fn written<K: Kind>(ty: &Type, value: &K) -> Flow<String> {
    let mut line = Line::up_to(MOST_LETTERS);
    write(ty, value, &mut line)?;
    Ok(line.done())
}

/// The line that `dbg` prints for a value
pub(super) fn debugged<K: Kind>(written: &str, ty: &Type, value: &K) -> Flow<String> {
    let mut place = Line::up_to(MOST_WRITTEN);
    place.push(written);
    let mut line = Line::up_to(MOST_LETTERS);
    write(ty, value, &mut line)?;
    Ok(format!("{} = {}", place.done(), line.done()))
}
