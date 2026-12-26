//! Values that have to fit: what a type can stand for, and how its values turn into those of the other one

use feruscad_units::Dimension;

use super::expr::{Over, Rounds, element_kind, point, to_element};
use super::{Checker, Faults, Steps, Told, Typed, article, usual_unit};
use crate::diagnostic::{Code as ErrorCode, Diagnostic};
use crate::host::Make;
use crate::kinds::{AnyCode, Code, Kind, KindId, Real, Variant, each, of_element};
use crate::place::{Place, record};
use crate::source::Span;
use crate::syntax::{Binary, Expr, ExprKind};
use crate::types::Type;

/// How values of one type turn into those of another one, which cannot fail
enum Way {
    /// They are the same
    Same,
    /// A whole number is one with a fraction
    Fraction,
    /// A checked value can be used as its base type
    Base(Box<Way>),
    /// A bare zero takes this type, a quantity or a whole number
    Zero(Type),
    /// A value stands where one may be missing
    Present(Box<Way>),
    /// The SDK makes it, from a value of this type
    Made(Type, Box<Way>, Make),
    /// Each element of a list goes the same way
    Each(Box<Way>),
    /// What an `Option` or a `Result` holds goes a way, if it is in this case
    Inside(usize, Box<Way>),
    /// Each part of a tuple goes its own way
    Parts(Vec<Way>),
    /// A tuple of bare zeros is a point
    Origin,
}

impl Way {
    /// Whether this conversion preserves the runtime representation
    fn is_noop(&self) -> bool {
        match self {
            Self::Same => true,
            Self::Base(way) | Self::Each(way) | Self::Inside(_, way) => way.is_noop(),
            Self::Parts(ways) => ways.iter().all(Self::is_noop),
            _ => false,
        }
    }
}

impl Checker<'_> {
    /// How a value of one type can stand for one of another type, if it can
    fn way(&self, from: &Type, to: &Type) -> Option<Way> {
        if from == to {
            return Some(Way::Same);
        }
        let inside = |from: &Type, to: &Type| self.way(from, to).map(Box::new);
        match (from, to) {
            (Type::Refined(own), _) if !matches!(to, Type::Option(_) | Type::Refined(_)) => {
                Some(Way::Base(inside(&own.base, to)?))
            }
            (Type::Whole, Type::Quantity(dimension)) if dimension.is_none() => Some(Way::Fraction),
            (Type::Zero, Type::Quantity(_) | Type::Whole) => Some(Way::Zero(to.clone())),
            (Type::Option(own), Type::Option(other)) if own.is_open() => {
                Some(Way::Inside(Variant::SOME, inside(own, other)?))
            }
            (Type::Result(own), Type::Result(other)) if own.is_open() => {
                Some(Way::Inside(Variant::OK, inside(own, other)?))
            }
            (Type::List(own), Type::List(other)) => Some(Way::Each(inside(own, other)?)),
            (Type::Tuple(own), Type::Tuple(other))
                if from.is_open() && own.len() == other.len() =>
            {
                let parts = own.iter().zip(other.iter());
                parts
                    .map(|(own, other)| self.way(own, other))
                    .collect::<Option<_>>()
                    .map(Way::Parts)
            }
            (Type::Tuple(own), Type::Point2 | Type::Point3) => {
                let count = if *to == Type::Point2 { 2 } else { 3 };
                let zeros = own.len() == count && own.iter().all(|part| *part == Type::Zero);
                zeros.then_some(Way::Origin)
            }
            (own, Type::Option(inner)) if !matches!(own, Type::Option(_)) => {
                Some(Way::Present(inside(own, inner)?))
            }
            // a zero of any unit is the same, so it stands for a gap too
            (Type::Zero, _) => [Type::LENGTH, Type::Whole].into_iter().find_map(|own| {
                let make = self.registry.widen(&own, to)?.clone();
                Some(Way::Made(own.clone(), inside(from, &own)?, make))
            }),
            _ => {
                let make = self.registry.widen(from, to)?.clone();
                Some(Way::Made(from.clone(), Box::new(Way::Same), make))
            }
        }
    }

    /// Whether a value of one type can stand for one of another type
    pub(super) fn stands_for(&self, from: &Type, to: &Type) -> bool {
        self.way(from, to).is_some()
    }

    /// Turns a value into one of a type that it can stand for
    pub(super) fn turned(&mut self, value: &Typed, to: &Type, span: Span) -> Option<Typed> {
        let way = self.way(&value.ty, to)?;
        Some(Typed {
            ty: to.clone(),
            code: self.go(&way, value, to, span),
        })
    }

    /// A value whose bare zeros are whole numbers, as nothing asks for another type
    pub(super) fn closed(&mut self, value: Typed, span: Span) -> Typed {
        if !value.ty.is_open() {
            return value;
        }
        let ty = value.ty.closed();
        self.turned(&value, &ty, span).unwrap_or(Typed::told(ty))
    }

    /// The code of a value on its way to another type
    fn go(&mut self, way: &Way, value: &Typed, to: &Type, span: Span) -> Option<AnyCode> {
        if way.is_noop() {
            return value.code.clone();
        }
        match (way, &value.ty, to) {
            (Way::Base(way), ..) => self.go(way, &value.clone().into_base(), to, span),
            (Way::Fraction, ..) => Some(Kind::any(value.code::<i64>()?.map(Real::from))),
            // the code of a zero can have steps, such as those of its block
            (Way::Zero(Type::Whole), ..) => Some(Kind::any(value.code::<()>()?.map(|()| 0_i64))),
            (Way::Zero(_), ..) => Some(Kind::any(value.code::<()>()?.map(|()| Real::ZERO))),
            (Way::Present(way), _, Type::Option(inner)) => {
                let code = self.go(way, value, inner, span)?;
                Some(each!(code, code => Kind::any(code.map(Variant::some))))
            }
            (Way::Made(from, way, make), ..) => {
                let code = self.go(way, value, from, span)?;
                make(vec![code], span)
            }
            (Way::Each(way), Type::List(own), Type::List(element)) => {
                let mut around = Steps::default();
                let Over {
                    element: one,
                    round,
                    count,
                } = self.over_list(value.clone(), own, &mut around);
                let code = self.go(way, &one, element, span)?;
                let rounds = Rounds {
                    round,
                    count,
                    inner: Steps::default(),
                    guard: None,
                    span,
                };
                let code = to_element(element, code);
                let code = of_element!(element_kind(element), K => Kind::any(rounds.collect(K::known(code)?)));
                around.before(Some(code))
            }
            (
                Way::Inside(tag, way),
                Type::Option(own) | Type::Result(own),
                Type::Option(other) | Type::Result(other),
            ) => {
                let tag = *tag;
                let mut around = Steps::default();
                let held = self.keep_hidden(value.clone(), &mut around);
                let whole = Variant::known(held.code())?;
                let inside = Typed {
                    ty: (**own).clone(),
                    code: Some(
                        Place::only(own.kind()).of_record(whole.clone().map(|own| own.fields)),
                    ),
                };
                let inside = self.go(way, &inside, other, span)?;
                let code: AnyCode = each!(inside, inside => Kind::any(Code::new(move |machine| {
                    let whole = whole.run(machine)?;
                    if whole.tag == tag { Ok(Variant::of(tag, inside.run(machine)?)) } else { Ok(whole) }
                })));
                around.before(Some(code))
            }
            (Way::Parts(ways), Type::Tuple(own), Type::Tuple(other)) => {
                let mut around = Steps::default();
                let parts = self.parts_in_frame(value, own, &mut around)?;
                let mut fields = Vec::new();
                for ((way, part), ty) in ways.iter().zip(&parts).zip(other.iter()) {
                    fields.push((ty.clone(), self.go(way, part, ty, span)?));
                }
                around.before(Some(Kind::any(record(fields)?)))
            }
            (Way::Origin, Type::Tuple(own), _) => {
                let mut around = Steps::default();
                let parts = self.parts_in_frame(value, own, &mut around)?;
                let zero = Way::Zero(Type::LENGTH);
                let parts = parts
                    .iter()
                    .map(|part| self.go(&zero, part, &Type::LENGTH, span))
                    .collect();
                around.before(point(parts).code)
            }
            _ => None,
        }
    }

    /// The parts of a tuple that lies in the frame, so that its steps run once
    fn parts_in_frame(
        &mut self,
        value: &Typed,
        types: &[Type],
        around: &mut Steps,
    ) -> Option<Vec<Typed>> {
        let held = self.keep_hidden(value.clone(), around);
        let whole = crate::kinds::Record::known(held.code())?;
        let part = |(at, ty): (usize, &Type)| {
            Some(Typed {
                ty: ty.clone(),
                code: Some(Place::of_field(types, at)?.of_record(whole.clone())),
            })
        };
        types.iter().enumerate().map(part).collect()
    }

    /// The code of a value that has to be of a type. `place` says what takes it
    pub(super) fn fitted(
        &mut self,
        value: &Typed,
        from: &Expr,
        to: &Type,
        place: &str,
    ) -> Option<AnyCode> {
        match self.turned(value, to, from.span) {
            Some(value) => value.code,
            None => {
                self.mismatch(from, &value.ty, to, place);
                None
            }
        }
    }

    /// Tells that a value does not fit, and what to write
    pub(super) fn mismatch(
        &mut self,
        from: &Expr,
        found: &Type,
        expected: &Type,
        place: &str,
    ) -> Told {
        let written = self.slice(from.span).to_string();
        let short = written.len() <= 40 && !written.contains('\n');
        let simple = !matches!(
            from.kind,
            ExprKind::Binary { .. }
                | ExprKind::If { .. }
                | ExprKind::Match { .. }
                | ExprKind::Unary(..)
        );
        let call = |what: &str| {
            if short && simple {
                format!("write `{written}{what}`")
            } else {
                format!("put it in round brackets, and write `{what}` behind them")
            }
        };
        let (code, hint) = match (found, expected) {
            (Type::Result(inner), _)
                if self.stands_for(inner, expected) =>
            {
                let hint = match &self.body.faults {
                    Faults::NotAllowed(name, _) => {
                        format!("write `?` behind it, and let `{name}` give a `Result<..>`")
                    }
                    _ => call("?"),
                };
                (ErrorCode::IgnoredFailure, Some(hint))
            }
            (_, Type::Refined(own)) if self.stands_for(found, &own.base) => {
                let name = &own.name;
                let hint = if short {
                    format!("write `{name}({written})` to check the condition of `{name}`")
                } else {
                    format!("wrap the value in `{name}(...)` to check its condition")
                };
                (ErrorCode::TypeMismatch, Some(hint))
            }
            (Type::List(own), Type::List(other))
                if matches!(&**other, Type::Refined(refinement) if self.stands_for(own, &refinement.base)) =>
            {
                (
                    ErrorCode::TypeMismatch,
                    Some(format!("check each element where the list is made, with `{other}(value)`")),
                )
            }
            (Type::List(own), Type::List(other)) if matches!(&**own, Type::Result(inner) if inner == other) => {
                (
                    ErrorCode::IgnoredFailure,
                    Some("write `?` behind each value where the list is made".to_string()),
                )
            }
            (Type::Geometry(KindId::Path), _)
                if expected.to_string() == "Loop" || expected.to_string() == "Drawing" =>
            {
                (
                    ErrorCode::OpenPath,
                    Some("the path is open. Close it first, with `.close()?`".to_string()),
                )
            }
            (Type::Geometry(KindId::Verified), Type::Geometry(KindId::Design)) => (
                ErrorCode::VerifiedDesign,
                Some("give the design from before `verify`. The command verifies what `build` gives, and a new `design(..)` holds other parts".to_string()),
            ),
            (Type::Option(inner), _) if **inner == *expected => (
                ErrorCode::TypeMismatch,
                Some(format!(
                    "{}, with what to take if it is missing",
                    call(".or(..)")
                )),
            ),
            (Type::Result(_) | Type::List(_), _) if self.asked_alone(from, expected).is_some() => (
                ErrorCode::TypeMismatch,
                self.asked_alone(from, expected),
            ),
            (_, _) if choice_hint(found, expected).is_some() => (
                ErrorCode::TypeMismatch,
                choice_hint(found, expected).map(String::from),
            ),
            (Type::Quantity(_), Type::Whole)
                if *found == Type::NUMBER
                    && matches!(&from.kind, ExprKind::Binary { operator: Binary::Divide, .. }) =>
            {
                (ErrorCode::TypeMismatch, Some(DIVISION.to_string()))
            }
            (Type::List(own), Type::List(other))
                if **own == Type::NUMBER && **other == Type::Whole =>
            {
                (ErrorCode::TypeMismatch, Some(DIVISION.to_string()))
            }
            (Type::Quantity(_), Type::Whole) if *found == Type::NUMBER => (
                ErrorCode::TypeMismatch,
                Some(format!("{}, or `.floor()` or `.ceil()`", call(".round()"))),
            ),
            _ => match (found.dimension(), expected.dimension()) {
                (Some(own), Some(other)) => unit_hint(
                    own,
                    other,
                    &if simple { written.clone() } else { format!("({written})") },
                    matches!(from.kind, ExprKind::Whole(_) | ExprKind::Real(_)),
                    *expected == Type::Whole,
                ),
                _ => (ErrorCode::TypeMismatch, None),
            },
        };
        let mut problem = Diagnostic::new(
            code,
            from.span,
            format!(
                "{place} is {}, and this is {}",
                article(expected),
                article(found)
            ),
        )
        .mismatch(expected.to_string(), found.to_string());
        problem.hint = hint;
        self.tell(problem)
    }

    /// What to write for `a.edges(edges().convex())` where a step asks the solid itself, and takes the description alone
    fn asked_alone(&self, from: &Expr, expected: &Type) -> Option<String> {
        let from = match &from.kind {
            ExprKind::Try { value, .. } => value,
            _ => from,
        };
        let ExprKind::Method {
            name, arguments, ..
        } = &from.kind
        else {
            return None;
        };
        let takes = match expected {
            Type::Geometry(KindId::EdgeChoice) => "edges",
            Type::Geometry(KindId::FaceChoice) => "faces",
            _ => return None,
        };
        let [described] = &arguments[..] else {
            return None;
        };
        let written = self.slice(described.value.span);
        (&*name.text == takes && written.len() <= 40 && !written.contains('\n'))
            .then(|| format!("the step asks the solid itself: write `{written}` alone"))
    }
}

/// What to write for a division that has to stay whole
const DIVISION: &str = "`a.div(b)` and `a % b` stay whole, and `/` always gives a Number. `.round()`, `.floor()` and `.ceil()` make an Int of one";

/// What makes a solid of something that is none yet
pub(super) fn solid_hint(found: &Type) -> Option<&'static str> {
    match found {
        Type::Geometry(KindId::FreeSurface | KindId::FreePatch) => Some(
            "make a solid of it first, with `.filled()?`, `.with_thickness(2mm, .Back)?` or `.down_to(GROUND)?`",
        ),
        Type::Geometry(KindId::Bar) => {
            Some("join all bars with `frame(bars)?`, or write `bar.solid()?` for one alone")
        }
        Type::Geometry(KindId::Gear) => Some("write `.solid()` behind it"),
        Type::Geometry(KindId::Implicit) => Some("write `.to_solid()?` behind it"),
        Type::Geometry(KindId::MeshFile | KindId::ScannedPart | KindId::StepBody) => {
            Some("write `.solid()?` behind it")
        }
        _ => None,
    }
}

/// How to get what was found together one by one
pub(super) fn listed_hint(found: &Type) -> Option<&'static str> {
    match found {
        Type::Geometry(KindId::Faces) => Some(
            "`find_faces` keeps them together for a step. `part.faces(faces().flat())?` gives a list",
        ),
        Type::Geometry(KindId::Edges) => Some(
            "`find_edges` keeps them together for a step. `part.edges(edges().convex())?` gives a list",
        ),
        _ => None,
    }
}

/// What makes the shape that a step takes of another one
fn shape_hint(found: &Type, expected: &Type) -> Option<&'static str> {
    match (found, expected) {
        (_, Type::Geometry(KindId::Solid)) => solid_hint(found),
        (Type::Geometry(KindId::Loop), Type::Geometry(KindId::Wire)) => {
            Some("lay it on a plane in space first, as in `outline.on(GROUND)`")
        }
        (Type::Geometry(KindId::Path), Type::Geometry(KindId::Wire)) => {
            Some("lay it on a plane in space first, as in `path.on(GROUND)?`")
        }
        _ => None,
    }
}

/// What to write where a direction, or something that picks faces and edges, has the wrong form
fn choice_hint(found: &Type, expected: &Type) -> Option<&'static str> {
    if let (Type::List(found), Type::List(expected)) = (found, expected) {
        return shape_hint(found, expected);
    }
    if let Type::Option(inner) = expected {
        return choice_hint(found, inner);
    }
    if let (Type::Result(found), Type::Result(expected)) = (found, expected) {
        return choice_hint(found, expected);
    }
    let Type::Geometry(expected) = expected else {
        return None;
    };
    use KindId::{
        Edge, EdgeChoice, EdgeFinder, Edges, Face, FaceChoice, FaceFinder, FaceName, Faces, Order,
    };
    let of = |kind: KindId| *found == Type::Geometry(kind);
    let listed = |kind: KindId| *found == Type::Geometry(kind).list();
    Some(match *expected {
        KindId::Solid | KindId::Wire => return shape_hint(found, &Type::Geometry(*expected)),
        KindId::Design if of(KindId::Part) => "put it in a design: `design(parts: [ .. ])`",
        KindId::Design if listed(KindId::Part) => "put them in a design: `design(parts: list)`",
        KindId::Design if of(KindId::Solid) => {
            "make a part of it, in a design: `design(parts: [part(\"name\", solid)?])`"
        }
        KindId::ToothLean if *found == Type::Quantity(Dimension::ANGLE) => {
            "write `.Helical(20deg, .Right)` or `.Herringbone(20deg, .Right)`"
        }
        KindId::Direction if matches!(found, Type::Tuple(_) | Type::Point3) => {
            "write `X`, `-Z`, or `direction(toward: (1mm, 0mm, 1mm))?`"
        }
        FaceFinder if *found == Type::Text || of(FaceName) => {
            "a description starts with `faces()`: write `faces().named(\"post\")`"
        }
        FaceFinder if of(Order) => "write `solid.first_face(faces(), .Largest)?`",
        EdgeFinder if of(Order) => "write `solid.first_edge(edges(), .Largest)?`",
        EdgeChoice if *found == Type::Quantity(Dimension::LENGTH) => {
            "say which edges first, as in `edges().along(Z)` or `edges().convex()`"
        }
        EdgeChoice if listed(Edge) => "write `edges().among(list)`",
        FaceChoice if listed(Face) => "write `faces().among(list)`",
        FaceChoice if *found == Type::Text || of(FaceName) => {
            "a description starts with `faces()`: write `faces().named(\"post\")`"
        }
        EdgeFinder | EdgeChoice if of(FaceFinder) => {
            "write `edges().beside(faces().flat())` for the edges of such faces"
        }
        FaceFinder if of(EdgeFinder) => "write `solid.find_edges(..)?` or `solid.edges(..)?`",
        Face if of(FaceFinder) => "find it first, with `solid.find_face(faces().facing(Z))?`",
        Face if of(FaceName) || *found == Type::Text => {
            "find it first, with `solid.named_face(\"post\".end())?`"
        }
        Edge if of(EdgeFinder) => "find it first, with `solid.find_edge(edges().closed())?`",
        Faces if of(FaceFinder) => "find them first, with `solid.find_faces(faces().flat())?`",
        Faces if of(FaceName) || *found == Type::Text => {
            "find them first, with `solid.named_faces(\"post\")?`"
        }
        Faces if listed(Face) => "write `solid.find_faces(faces().among(list))?`",
        Edges if of(EdgeFinder) => "find them first, with `solid.find_edges(edges().convex())?`",
        Edges if listed(Edge) => "write `solid.find_edges(edges().among(list))?`",
        _ => return None,
    })
}

/// What to write if a quantity has the wrong dimension
fn unit_hint(
    found: Dimension,
    expected: Dimension,
    written: &str,
    literal: bool,
    whole: bool,
) -> (ErrorCode, Option<String>) {
    if found.is_none() {
        let hint = usual_unit(expected).map(|unit| {
            if literal {
                format!("write `{written}{unit}`, or another unit")
            } else {
                format!("multiply it by a unit, as in `{written} * 1{unit}`")
            }
        });
        return (ErrorCode::MissingUnit, hint);
    }
    let hint = match (found, expected) {
        (Dimension::ANGLE, Dimension::LENGTH) => {
            Some("an arc has the length `radius * angle.radians()`".to_string())
        }
        (Dimension::ANGLE, Dimension::NONE) => Some(
            "write `.radians()` for its size in radians, or divide it by an angle, as in `/ 1deg`"
                .to_string(),
        ),
        (Dimension::AREA, Dimension::LENGTH) => {
            Some("divide it by a length, or write `.sqrt()` for the side of a square".to_string())
        }
        (Dimension::VOLUME, Dimension::LENGTH) => Some("divide it by an area".to_string()),
        (_, Dimension::NONE) => usual_unit(found).map(|unit| {
            format!(
                "divide it by a unit, as in `/ 1{unit}`{}",
                if whole {
                    ", and write `.floor()` or `.round()` behind that"
                } else {
                    ""
                }
            )
        }),
        _ => None,
    };
    (ErrorCode::UnitMismatch, hint)
}
