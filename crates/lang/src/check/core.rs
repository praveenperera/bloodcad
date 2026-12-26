//! Functions for any quantity and any list, which no Rust function with fixed types could be

use std::collections::BTreeMap;

use feruscad_trig::{acos, asin, atan, atan2, exp, hypot, ln, pow};
use feruscad_units::{Angle, Dimension};

use super::call::Receiver;
use super::expr::{element_kind, same_kind};
use super::show::written;
use super::{Checked, Checker, Told, Typed, article};
use crate::diagnostic::{Code as ErrorCode, Diagnostic};
use crate::kinds::{
    AnyCode, Code, Elements, Kind, KindId, Record as RecordValue, Text, Variant, each, of_element,
    of_kind,
};
use crate::machine::{Cause, GrowingList, Machine, Raised, Real, Wanted, halt, whole};
use crate::place::Place;
use crate::source::Span;
use crate::syntax::{Argument, Expr, ExprKind};
use crate::types::{MustUse, Type};

/// A function of the language itself
#[derive(Clone, Copy, Debug)]
pub struct CoreFunction {
    /// Its name
    pub name: &'static str,
    /// As a model would declare it. `Q` is any quantity or number, and `T` any type
    pub signature: &'static str,
    /// What it does
    pub doc: &'static str,
    on: On,
    does: Does,
}

/// What the first value of a function can be
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum On {
    Quantity,
    Number,
    Angle,
    List,
    Option,
    Text,
    Condition,
}

/// Which function it is, so that none can be in the table without code that does it
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Does {
    Abs,
    Min,
    Max,
    Clamp,
    Sqrt,
    Squared,
    Cubed,
    Hypot,
    Atan2,
    Floor,
    Ceil,
    Round,
    Pow,
    Exp,
    Ln,
    Div,
    Asin,
    Acos,
    Atan,
    Sin,
    Cos,
    Tan,
    Radians,
    Or,
    IsSome,
    IsNone,
    OkOr,
    Upper,
    Lower,
    Chars,
    Fault,
    Ensure,
    List(OfList),
}

/// What a function does with a list
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OfList {
    Len,
    IsEmpty,
    First,
    Last,
    Reversed,
    Concat,
    Flat,
    Sum,
}

macro_rules! core {
    ($($on:ident $does:expr, $name:literal $signature:literal $doc:literal;)*) => {
        /// Every function of the language itself
        pub const CORE: &[CoreFunction] = &[$(CoreFunction { name: $name, signature: $signature, doc: $doc, on: On::$on, does: $does }),*];
    };
}

core! {
    Quantity Does::Abs, "abs" "abs(x: Q) -> Q" "without its sign";
    Quantity Does::Min, "min" "min(a: Q, b: Q) -> Q" "the smaller one";
    Quantity Does::Max, "max" "max(a: Q, b: Q) -> Q" "the larger one";
    Quantity Does::Clamp, "clamp" "clamp(x: Q, low: Q, high: Q) -> Q" "the nearest value from `low` to `high`, where `low` is not above `high`";
    Quantity Does::Sqrt, "sqrt" "sqrt(x: Q^2) -> Q" "the square root, so the side of a square with an area";
    Quantity Does::Squared, "squared" "squared(x: Q) -> Q^2" "times itself";
    Quantity Does::Cubed, "cubed" "cubed(x: Q) -> Q^3" "times itself twice";
    Quantity Does::Hypot, "hypot" "hypot(a: Q, b: Q) -> Q" "the diagonal of a rectangle";
    Quantity Does::Atan2, "atan2" "atan2(y: Q, x: Q) -> Angle" "the angle from the x axis to the point (x, y)";
    Number Does::Floor, "floor" "floor(x: Number) -> Int" "the next whole number below. Of a quantity, divide it by a unit first";
    Number Does::Ceil, "ceil" "ceil(x: Number) -> Int" "the next whole number above";
    Number Does::Round, "round" "round(x: Number) -> Int" "the nearest whole number";
    Number Does::Pow, "pow" "pow(x: Number, exponent: Number) -> Number" "a power";
    Number Does::Exp, "exp" "exp(x: Number) -> Number" "a power of e";
    Number Does::Ln, "ln" "ln(x: Number) -> Number" "the natural logarithm";
    Number Does::Div, "div" "div(count: Int, by: Int) -> Int" "how often `by` fits into it. `count % by` is the rest";
    Number Does::Asin, "asin" "asin(x: Number) -> Angle" "the angle with this sine";
    Number Does::Acos, "acos" "acos(x: Number) -> Angle" "the angle with this cosine";
    Number Does::Atan, "atan" "atan(x: Number) -> Angle" "the angle with this tangent";
    Angle Does::Sin, "sin" "sin(angle: Angle) -> Number" "exact at each quarter of a turn";
    Angle Does::Cos, "cos" "cos(angle: Angle) -> Number" "exact at each quarter of a turn";
    Angle Does::Tan, "tan" "tan(angle: Angle) -> Number" "of an angle that is no quarter of a turn";
    Angle Does::Radians, "radians" "radians(angle: Angle) -> Number" "for a formula that needs a plain number, such as the length of an arc";
    List Does::List(OfList::Len), "len" "len(list: List<T>) -> Int" "how many elements. Also of a Text, in characters";
    List Does::List(OfList::IsEmpty), "is_empty" "is_empty(list: List<T>) -> Bool" "whether it has no elements";
    List Does::List(OfList::First), "first" "first(list: List<T>) -> Option<T>" "the first element, if there is one";
    List Does::List(OfList::Last), "last" "last(list: List<T>) -> Option<T>" "the last element, if there is one";
    List Does::List(OfList::Reversed), "reversed" "reversed(list: List<T>) -> List<T>" "from the last to the first";
    List Does::List(OfList::Concat), "concat" "concat(list: List<T>, more: List<T>) -> List<T>" "one behind the other";
    List Does::List(OfList::Flat), "flat" "flat(list: List<List<T>>) -> List<T>" "all inner lists as one, as after a loop in a loop";
    List Does::List(OfList::Sum), "sum" "sum(list: List<Q>) -> Q" "all elements together";
    Option Does::Or, "or" "or(value: Option<T>, other: T) -> T" "the value, or the other one if it is missing";
    Option Does::IsSome, "is_some" "is_some(value: Option<T>) -> Bool" "whether it is there";
    Option Does::IsNone, "is_none" "is_none(value: Option<T>) -> Bool" "whether it is missing";
    Option Does::OkOr, "ok_or" "ok_or(value: Option<T>, reason: Text) -> Result<T>" "the value, or a fault with this reason if it is missing";
    Text Does::Upper, "upper" "upper(text: Text) -> Text" "in capitals";
    Text Does::Lower, "lower" "lower(text: Text) -> Text" "in small letters";
    Text Does::Chars, "chars" "chars(text: Text) -> List<Text>" "its characters";
    Text Does::Fault, "fault" "fault(reason: Text) -> Fault" "a fault of the model's own, for `return Err(fault(..))`";
    Condition Does::Ensure, "ensure" "ensure(condition: Bool, reason: Text) -> Result<()>" "a fault with this reason unless the condition holds";
}

/// The function with a name
pub fn find(name: &str) -> Option<&'static CoreFunction> {
    CORE.iter().find(|own| own.name == name)
}

/// The names of all functions that work on a type
pub fn names_for(ty: &Type) -> impl Iterator<Item = &'static str> {
    CORE.iter().filter(|own| own.takes(ty)).map(|own| own.name)
}

impl CoreFunction {
    /// Whether it works on values of a type
    pub fn takes(&self, ty: &Type) -> bool {
        let ty = ty.base();
        match self.on {
            On::Quantity => ty.dimension().is_some(),
            On::Number => ty.dimension() == Some(Dimension::NONE),
            // a bare zero is an angle too
            On::Angle => *ty == Type::Zero || ty.dimension() == Some(Dimension::ANGLE),
            On::List => matches!(ty, Type::List(_)) || self.name == "len" && *ty == Type::Text,
            On::Option => matches!(ty, Type::Option(_)),
            On::Text => *ty == Type::Text,
            On::Condition => *ty == Type::Truth,
        }
    }

    /// The names of its parameters
    pub(crate) fn names(&self) -> impl Iterator<Item = &'static str> {
        self.parameters().map(|(name, _)| name)
    }

    /// The names of its parameters with their types as the signature writes them
    fn parameters(&self) -> impl Iterator<Item = (&'static str, &'static str)> {
        let inside = self
            .signature
            .split_once('(')
            .and_then(|(_, rest)| rest.split_once(')'))
            .map_or("", |(inside, _)| inside);
        inside.split(", ").filter_map(|one| one.split_once(": "))
    }
}

/// The values of a call behind the first one
pub(super) enum Rest<'a> {
    /// As the call has them
    Written(&'a [Argument]),
    /// One for each parameter, in the order of the signature
    Ordered(&'a [&'a Expr]),
}

impl Checker<'_> {
    /// The values of a call for the parameters from `first` on, in the order of the signature
    ///
    /// They go where any other call would put them: by a written name, by the name of a variable, and then from left to right
    pub(super) fn in_order<'a>(
        &mut self,
        function: &CoreFunction,
        first: usize,
        arguments: &'a [Argument],
        span: Span,
    ) -> Result<Vec<&'a Expr>, Told> {
        let names: Vec<&str> = function.names().collect();
        let mut values: Vec<Option<&Expr>> = vec![None; names.len()];
        let mut open: Vec<bool> = (0..names.len()).map(|at| at >= first).collect();
        let before = self.problems.len();
        let places = self.named_places(
            function.name,
            &names,
            function.signature,
            arguments,
            &mut open,
        );
        let mut left: Vec<usize> = Vec::new();
        // variables that go by their name to another place than the one they stand at
        let mut elsewhere: Vec<(usize, usize)> = Vec::new();
        for (index, (argument, place)) in arguments.iter().zip(places).enumerate() {
            let of_variable = match &argument.value.kind {
                ExprKind::Name(name) if argument.name.is_none() => {
                    names.iter().position(|own| *own == &*name.text)
                }
                _ => None,
            };
            match place.or(of_variable.filter(|at| open[*at])) {
                Some(at) => {
                    open[at] = false;
                    values[at] = Some(&argument.value);
                    if argument.name.is_none() && at != index + first {
                        elsewhere.push((index, at));
                    }
                }
                None => left.push(index),
            }
        }
        let mut left = left.into_iter();
        let types: Vec<&str> = function.parameters().map(|(_, ty)| ty).collect();
        // values that could change places with such a variable, and those variables
        let mut unclear: BTreeMap<usize, &str> = BTreeMap::new();
        for at in (0..names.len()).filter(|at| open[*at]) {
            let Some(index) = left.next() else { break };
            values[at] = Some(&arguments[index].value);
            for (variable, own) in elsewhere.iter().filter(|(_, own)| types[*own] == types[at]) {
                unclear.extend([(index, types[at]), (*variable, types[*own])]);
            }
        }
        if !unclear.is_empty() && left.len() == 0 {
            let refused =
                self.unnamed_core(function, &names, arguments, &unclear, &elsewhere, first);
            return Err(refused);
        }
        let values: Vec<&Expr> = values.into_iter().flatten().collect();
        let wrong_name = self.has_error_since(before);
        if values.len() + first == names.len() && left.next().is_none() && !wrong_name {
            return Ok(values);
        }
        self.check_loose(arguments);
        if wrong_name {
            return Err(Told);
        }
        let count = names.len();
        let problem = Diagnostic::new(
            ErrorCode::MissingArgument,
            span,
            format!(
                "`{}` takes {count} value{}",
                function.name,
                if count == 1 { "" } else { "s" }
            ),
        );
        Err(self.tell(
            problem
                .mismatch(count.to_string(), (arguments.len() + first).to_string())
                .hint(format!("the call is `{}`", function.signature)),
        ))
    }

    /// Refuses values that go to other places than they stand at, though a reader could take one for another
    fn unnamed_core(
        &mut self,
        function: &CoreFunction,
        names: &[&str],
        arguments: &[Argument],
        unclear: &BTreeMap<usize, &str>,
        elsewhere: &[(usize, usize)],
        first: usize,
    ) -> Told {
        let all: Vec<(usize, Vec<usize>)> = unclear
            .iter()
            .map(|(index, ty)| {
                let alike = function.parameters().enumerate().skip(first);
                let alike = alike.filter(|(_, (_, own))| own == ty);
                (*index, alike.map(|(at, _)| at).collect())
            })
            .collect();
        let open: Vec<bool> = (0..names.len())
            .map(|at| {
                let has_name =
                    |own: &Argument| own.name.as_ref().is_some_and(|own| &*own.text == names[at]);
                at >= first && !arguments.iter().any(has_name)
            })
            .collect();
        self.unnamed(function.name, names, arguments, &all, &open, elsewhere)
    }

    /// Values that have to be of one type, which the first one says that is no bare zero. Whole numbers stay whole among each other
    fn alike(
        &mut self,
        receiver: &Receiver<'_>,
        rest: &[&Expr],
        place: &str,
    ) -> Result<(Type, Vec<Option<AnyCode>>), Told> {
        let mut values = vec![(receiver.value.clone(), receiver.expr)];
        let mut ty = Some(receiver.value.ty.clone()).filter(|ty| !ty.is_open());
        for &expr in rest {
            let value = self.expr(expr, ty.as_ref())?.into_base();
            if ty.is_none() && !value.ty.is_open() && value.ty.dimension().is_some() {
                ty = Some(value.ty.clone());
            }
            values.push((value, expr));
        }
        let mut ty = ty.unwrap_or(Type::Whole);
        if ty == Type::Whole && values.iter().any(|(value, _)| value.ty == Type::NUMBER) {
            ty = Type::NUMBER;
        }
        let codes = values
            .iter()
            .map(|(value, expr)| self.fitted(value, expr, &ty, place))
            .collect();
        Ok((ty, codes))
    }

    /// A call of a function of the language itself, if it works on the first value
    pub(super) fn call_core(
        &mut self,
        function: &'static CoreFunction,
        receiver: &Receiver<'_>,
        rest: Rest<'_>,
        span: Span,
    ) -> Option<Checked> {
        let receiver = &Receiver {
            value: receiver.value.clone().into_base(),
            ..*receiver
        };
        let name = function.name;
        let ty = receiver.value.ty.clone();
        if !function.takes(&ty) {
            // an angle for a number, a length for an angle: the units say best what is wrong
            let wanted = match function.on {
                On::Angle => Type::Quantity(Dimension::ANGLE),
                On::Number => Type::NUMBER,
                On::Condition => Type::Truth,
                On::Text => Type::Text,
                _ => return None,
            };
            if function.on != On::Condition && function.on != On::Text && ty.dimension().is_none() {
                return None;
            }
            match rest {
                Rest::Written(arguments) => self.check_loose(arguments),
                Rest::Ordered(values) => values.iter().for_each(|value| _ = self.value(value)),
            }
            return Some(Err(self.mismatch(
                receiver.expr,
                &ty,
                &wanted,
                &format!("the value that `{name}` works on"),
            )));
        }
        if let Some(name) = receiver.name {
            // a value that is named goes where its name says
            let names: Vec<&str> = function.names().collect();
            if names.first() != Some(&&*name.text) {
                let open = vec![true; names.len()];
                self.unknown_argument(function.name, &names, function.signature, name, &open);
                return Some(Err(Told));
            }
        }
        let values = match rest {
            Rest::Written(arguments) => match self.in_order(function, 1, arguments, span) {
                Ok(values) => values,
                Err(told) => return Some(Err(told)),
            },
            Rest::Ordered(values) => values.to_vec(),
        };
        Some(self.core_value(function, receiver, &values, span))
    }

    fn core_value(
        &mut self,
        function: &'static CoreFunction,
        receiver: &Receiver<'_>,
        rest: &[&Expr],
        span: Span,
    ) -> Checked {
        if let Does::List(OfList::Len | OfList::IsEmpty) | Does::IsSome | Does::IsNone =
            function.does
            && let Some(what) = receiver.value.ty.must_use()
        {
            return Err(self.tell(only_counted(function.name, what, receiver)));
        }
        // these bring all of their values to one type, and the others need to know what they work on
        let value = match (function.does, function.on) {
            (Does::Min | Does::Max | Does::Clamp | Does::Hypot | Does::Atan2, _) => {
                receiver.value.clone()
            }
            (_, On::Angle) => {
                let angle = Type::Quantity(Dimension::ANGLE);
                let value = self.turned(&receiver.value, &angle, receiver.expr.span);
                value.ok_or(Told)?
            }
            _ => self.closed(receiver.value.clone(), receiver.expr.span),
        };
        let receiver = &Receiver { value, ..*receiver };
        let own = &receiver.value;
        if let Some(ranges) = &mut self.ranges {
            use crate::ranges::scalar::Math;
            let math = match function.does {
                Does::Abs => Some(Math::Abs),
                Does::Squared => Some(Math::Squared),
                Does::Ensure => {
                    ranges.guards.insert(span, receiver.expr.clone());
                    None
                }
                _ => None,
            };
            if let Some(math) = math {
                ranges.math.insert(span, (math, receiver.expr.clone()));
            }
        }
        let real = |value: &Typed| match value.ty {
            Type::Whole => value.code::<i64>().map(|code| code.map(Real::from)),
            _ => value.code::<Real>(),
        };
        let place = format!("the other value of `{}`", function.name);
        Ok(match function.does {
            Does::Abs if own.ty == Type::Whole => Typed {
                ty: Type::Whole,
                code: own
                    .code::<i64>()
                    .map(|code| Kind::any(code.map(|value: i64| value.abs()))),
            },
            Does::Abs => Typed {
                ty: own.ty.clone(),
                code: own
                    .code::<Real>()
                    .map(|code| Kind::any(code.map(|value: Real| value.abs()))),
            },
            Does::Min | Does::Max => {
                let is_least = function.does == Does::Min;
                let (ty, codes) = self.alike(receiver, rest, &place)?;
                let codes: Option<Vec<AnyCode>> = codes.into_iter().collect();
                let code = codes.and_then(|codes| {
                    if ty == Type::Whole {
                        nearest_end::<i64>(is_least, codes)
                    } else {
                        nearest_end::<Real>(is_least, codes)
                    }
                });
                Typed { ty, code }
            }
            Does::Sqrt => {
                let dimension = own.ty.dimension().unwrap_or(Dimension::NONE);
                let Some(root) = dimension.root() else {
                    let problem = Diagnostic::new(
                        ErrorCode::UnitMismatch,
                        receiver.expr.span,
                        format!("{} has no square root", article(&own.ty)),
                    )
                    .mismatch("a Number, an Area, or another square", own.ty.to_string());
                    return Err(self
                        .tell(problem.hint("take the root of a product, as in `(a * b).sqrt()`")));
                };
                self.computed_real(real(own), Type::Quantity(root), span, f64::sqrt)
            }
            Does::Squared | Does::Cubed => {
                let is_squared = function.does == Does::Squared;
                let power = if is_squared { 2 } else { 3 };
                let dimension = own.ty.dimension().unwrap_or(Dimension::NONE);
                let ty = self.combined(span, dimension.power(power))?;
                self.computed_real(real(own), ty, span, move |value| {
                    let square = value * value;
                    if is_squared { square } else { square * value }
                })
            }
            Does::Clamp => {
                let (ty, codes) = self.alike(receiver, rest, &place)?;
                let codes: Option<Vec<AnyCode>> = codes.into_iter().collect();
                let code = codes.and_then(|codes| {
                    let codes: [AnyCode; 3] = codes.try_into().ok()?;
                    if ty == Type::Whole {
                        clamped::<i64>(&ty, codes, span)
                    } else {
                        clamped::<Real>(&ty, codes, span)
                    }
                });
                Typed { ty, code }
            }
            Does::Hypot | Does::Atan2 => {
                let (ty, codes) = self.alike(receiver, rest, &place)?;
                let mut reals = codes.into_iter().map(|code| {
                    real(&Typed {
                        ty: ty.clone(),
                        code,
                    })
                });
                let (one, other) = (reals.next().flatten(), reals.next().flatten());
                let ty = if ty == Type::Whole { Type::NUMBER } else { ty };
                let angle = function.does == Does::Atan2;
                let code = one.zip(other).map(|(a, b)| {
                    Code::new(move |machine: &mut Machine| {
                        let (a, b) = (a.run(machine)?.get(), b.run(machine)?.get());
                        Real::new(
                            if angle {
                                atan2(a, b).to_degrees()
                            } else {
                                hypot(a, b)
                            },
                            span,
                        )
                    })
                });
                Typed {
                    ty: if angle {
                        Type::Quantity(Dimension::ANGLE)
                    } else {
                        ty
                    },
                    code: code.map(Kind::any),
                }
            }
            Does::Floor | Does::Ceil | Does::Round => {
                if own.ty == Type::Whole {
                    return Ok(own.clone());
                }
                if own.ty != Type::NUMBER {
                    let ty = own.ty.clone();
                    return Err(self.mismatch(
                        receiver.expr,
                        &ty,
                        &Type::NUMBER,
                        &format!("the value that `{}` works on", function.name),
                    ));
                }
                let step: fn(f64) -> f64 = match function.does {
                    Does::Floor => f64::floor,
                    Does::Ceil => f64::ceil,
                    _ => f64::round,
                };
                let code = own.code::<Real>().map(|code| {
                    Code::new(move |machine: &mut Machine| {
                        let value = step(code.run(machine)?.get());
                        whole(
                            (value.abs() <= crate::lexer::MOST_INT as f64).then_some(value as i64),
                            span,
                        )
                    })
                });
                Typed {
                    ty: Type::Whole,
                    code: code.map(Kind::any),
                }
            }
            Does::Div => {
                if own.ty != Type::Whole {
                    let ty = own.ty.clone();
                    return Err(self.mismatch(
                        receiver.expr,
                        &ty,
                        &Type::Whole,
                        "the value that `div` works on",
                    ));
                }
                let other = self
                    .value_of(rest[0], &Type::Whole, &place)
                    .and_then(i64::known);
                let code = own.code::<i64>().zip(other).map(|(a, b)| {
                    Code::new(move |machine: &mut Machine| {
                        let (a, b) = (a.run(machine)?, b.run(machine)?);
                        if b == 0 {
                            return Real::new(f64::INFINITY, span).map(|_| 0);
                        }
                        Ok(a.div_euclid(b))
                    })
                });
                Typed {
                    ty: Type::Whole,
                    code: code.map(Kind::any),
                }
            }
            Does::Pow => {
                let exponent = self
                    .value_of(rest[0], &Type::NUMBER, &place)
                    .and_then(Real::known);
                let code = real(own).zip(exponent).map(|(a, b)| {
                    Code::new(move |machine: &mut Machine| {
                        Real::new(pow(a.run(machine)?.get(), b.run(machine)?.get()), span)
                    })
                });
                Typed {
                    ty: Type::NUMBER,
                    code: code.map(Kind::any),
                }
            }
            Does::Exp => self.computed_real(real(own), Type::NUMBER, span, exp),
            Does::Ln => self.computed_real(real(own), Type::NUMBER, span, ln),
            Does::Asin => {
                self.computed_real(real(own), Type::Quantity(Dimension::ANGLE), span, |value| {
                    asin(value).to_degrees()
                })
            }
            Does::Acos => {
                self.computed_real(real(own), Type::Quantity(Dimension::ANGLE), span, |value| {
                    acos(value).to_degrees()
                })
            }
            Does::Atan => {
                self.computed_real(real(own), Type::Quantity(Dimension::ANGLE), span, |value| {
                    atan(value).to_degrees()
                })
            }
            Does::Sin => self.computed_real(real(own), Type::NUMBER, span, |value| {
                Angle::degrees(value).sin()
            }),
            Does::Cos => self.computed_real(real(own), Type::NUMBER, span, |value| {
                Angle::degrees(value).cos()
            }),
            Does::Tan => self.computed_real(real(own), Type::NUMBER, span, |value| {
                Angle::degrees(value).tan()
            }),
            Does::Radians => self.computed_real(real(own), Type::NUMBER, span, |value| {
                Angle::degrees(value).radians()
            }),
            Does::Or => {
                let Type::Option(inner) = &own.ty else {
                    return Err(Told);
                };
                let inner = (**inner).clone();
                let other = self.value_of(rest[0], &inner, &place);
                let code = own.code::<Variant>().zip(other).map(|(own, other)| {
                    each!(other, other => Kind::any(Code::new(move |machine| {
                        let own = own.run(machine)?;
                        if own.tag == Variant::SOME { own.only() } else { other.run(machine) }
                    })))
                });
                Typed { ty: inner, code }
            }
            Does::IsSome | Does::IsNone => {
                let tag = if function.does == Does::IsSome {
                    Variant::SOME
                } else {
                    Variant::NONE
                };
                Typed {
                    ty: Type::Truth,
                    code: own
                        .code::<Variant>()
                        .map(|code| Kind::any(code.map(move |own: Variant| own.tag == tag))),
                }
            }
            Does::Upper => self.changed_text(own, span, |text| text.to_uppercase()),
            Does::Lower => self.changed_text(own, span, |text| text.to_lowercase()),
            Does::List(OfList::Len) if own.ty == Type::Text => Typed {
                ty: Type::Whole,
                code: own
                    .code::<Text>()
                    .map(|code| Kind::any(code.map(|text: Text| text.count() as i64))),
            },
            Does::Chars => {
                let code = own.code::<Text>().map(|code| {
                    Code::<Elements<Text>>::new(move |machine| {
                        let text = code.run(machine)?;
                        let mut all = GrowingList::default();
                        for letter in text.read(machine, span)?.chars() {
                            let letter = Text::new(machine, letter.encode_utf8(&mut [0; 4]), span)?;
                            all.push(machine, letter, span)?;
                        }
                        Ok(all.done())
                    })
                });
                Typed {
                    ty: Type::Text.list(),
                    code: code.map(Kind::any),
                }
            }
            Does::OkOr => {
                let Type::Option(inner) = &own.ty else {
                    return Err(Told);
                };
                let ty = (**inner).clone().result();
                let reason = self
                    .value_of(rest[0], &Type::Text, "the reason of `ok_or`")
                    .and_then(Text::known);
                let (kind, wanted) = (inner.kind(), Wanted::of(inner));
                let code = own.code::<Variant>().zip(reason).map(|(own, reason)| {
                    Kind::any(Code::new(move |machine: &mut Machine| {
                        let own = own.run(machine)?;
                        if own.tag != Variant::SOME {
                            let reason = reason.run(machine)?;
                            let raised = Raised::new(Cause::Own(reason), span);
                            return raised.into_value(wanted, machine, span);
                        }
                        of_kind!(kind, K => Ok(Variant::of(Variant::OK, own.only::<K>()?)))
                    }))
                });
                Typed { ty, code }
            }
            Does::Fault => Typed {
                ty: Type::Geometry(KindId::Fault),
                code: own.code::<Text>().map(|code| {
                    Kind::any(code.map(move |reason: Text| Raised::new(Cause::Own(reason), span)))
                }),
            },
            Does::Ensure => {
                let reason = self
                    .value_of(rest[0], &Type::Text, "the reason of `ensure`")
                    .and_then(Text::known);
                let code = own
                    .code::<bool>()
                    .zip(reason)
                    .map(|(condition, reason)| Kind::any(Self::ensure(condition, reason, span)));
                Typed {
                    ty: Type::Nothing.result(),
                    code,
                }
            }
            Does::List(does) => self.list_value(does, receiver, rest, span)?,
        })
    }

    fn computed_real(
        &self,
        code: Option<Code<Real>>,
        ty: Type,
        span: Span,
        step: impl Fn(f64) -> f64 + 'static,
    ) -> Typed {
        let code = code.map(|code| {
            Code::new(move |machine: &mut Machine| Real::new(step(code.run(machine)?.get()), span))
        });
        Typed {
            ty,
            code: code.map(Kind::any),
        }
    }

    fn changed_text(&self, own: &Typed, span: Span, change: fn(&str) -> String) -> Typed {
        let code = own.code::<Text>().map(|code| {
            Code::new(move |machine: &mut Machine| {
                let text = change(code.run(machine)?.read(machine, span)?);
                Text::new(machine, &text, span)
            })
        });
        Typed {
            ty: Type::Text,
            code: code.map(Kind::any),
        }
    }

    fn list_value(
        &mut self,
        does: OfList,
        receiver: &Receiver<'_>,
        rest: &[&Expr],
        span: Span,
    ) -> Checked {
        let own = &receiver.value;
        let Type::List(element) = &own.ty else {
            return Err(Told);
        };
        let element = (**element).clone();
        let ty = match does {
            OfList::Len => Type::Whole,
            OfList::IsEmpty => Type::Truth,
            OfList::First | OfList::Last => element.clone().option(),
            OfList::Reversed | OfList::Concat => own.ty.clone(),
            OfList::Sum => {
                if element.base().dimension().is_none() {
                    let problem = Diagnostic::new(
                        ErrorCode::TypeMismatch,
                        receiver.expr.span,
                        "only numbers and quantities have a sum",
                    )
                    .mismatch("a list of quantities", own.ty.to_string());
                    return Err(self.tell(problem.hint("join solids in a loop: `for more in list with all = first { all.join(more)? }`")));
                }
                element.base().clone()
            }
            OfList::Flat => {
                if !matches!(element, Type::List(_)) {
                    let problem = Diagnostic::new(
                        ErrorCode::TypeMismatch,
                        receiver.expr.span,
                        "only a list of lists can be made flat",
                    )
                    .mismatch("List<List<..>>", own.ty.to_string());
                    return Err(self.tell(problem.hint("leave `.flat()` out")));
                }
                element.clone()
            }
        };
        let more = match (does, rest) {
            (OfList::Concat, [more]) => {
                match self.value_of(more, &own.ty, "the other value of `concat`") {
                    Some(more) => Some(more),
                    None => return Ok(Typed::told(ty)),
                }
            }
            _ => None,
        };
        let Some(code) = own.code.clone() else {
            return Ok(Typed::told(ty));
        };
        if does == OfList::Sum {
            let code = if ty == Type::Whole {
                <Elements<i64>>::known(code).map(|code| {
                    Kind::any(Code::<i64>::new(move |machine| {
                        let list = code.run(machine)?;
                        whole(
                            list.read(machine, span)?
                                .iter()
                                .try_fold(0_i64, |sum, value| sum.checked_add(*value)),
                            span,
                        )
                    }))
                })
            } else {
                <Elements<Real>>::known(code).map(|code| {
                    Kind::any(Code::<Real>::new(move |machine| {
                        Real::new(
                            code.run(machine)?
                                .read(machine, span)?
                                .iter()
                                .map(|value| value.get())
                                .sum(),
                            span,
                        )
                    }))
                })
            };
            return Ok(Typed { ty, code });
        }
        if does == OfList::Flat {
            let kind = element.kind();
            let code = <Elements<RecordValue>>::known(code).map(|code| flat(kind, code, span));
            return Ok(Typed { ty, code });
        }
        let is_list = element.kind().is_list();
        let code = of_element!(element_kind(&element), K => {
            <Elements<K>>::known(code).and_then(|code| match does {
                OfList::Len => Some(Kind::any(code.map(|list| list.len() as i64))),
                OfList::IsEmpty => Some(Kind::any(code.map(|list| list.is_empty()))),
                OfList::Reversed => Some(Kind::any(Code::<Elements<K>>::new(move |machine| {
                    let list = code.run(machine)?;
                    let all = list.read(machine, span)?.iter().rev().cloned();
                    Elements::new(machine, all, span)
                }))),
                OfList::Concat => {
                    let more = same_kind(&code, more?)?;
                    Some(Kind::any(Code::<Elements<K>>::new(move |machine| {
                        let (list, more) = (code.run(machine)?, more.run(machine)?);
                        let first = list.read(machine, span)?.iter();
                        let all = first.chain(more.read(machine, span)?).cloned();
                        Elements::new(machine, all, span)
                    })))
                }
                OfList::First | OfList::Last => {
                    let first = does == OfList::First;
                    let one = code.map(move |list| list.get(if first { 0 } else { list.len().wrapping_sub(1) }).cloned());
                    let one = one.map(|one| one.map_or_else(Variant::none, Variant::some));
                    // an inner list lies in a record of its own
                    Some(Kind::any(if is_list { unwrapped(one) } else { one }))
                }
                // both are done above
                OfList::Sum | OfList::Flat => None,
            })
        });
        Ok(Typed { ty, code })
    }
}

/// A count tells nothing of what it counts, so nothing would look at a failure in there, and no design would get a requirement
fn only_counted(function: &str, what: MustUse, counted: &Receiver<'_>) -> Diagnostic {
    let (message, hint) = match what {
        MustUse::Failure => (
            format!("a step in this can have failed, and `{function}` does not tell"),
            "write `?` behind each step that is in it, or count what `for one in all { one? }` gives",
        ),
        MustUse::Ask => (
            format!("this asks something of a part, and `{function}` hands nothing on to a design"),
            "hand it on to `design(..)`, and count the parts in its place",
        ),
    };
    Diagnostic::new(ErrorCode::MustBeUsed, counted.expr.span, message)
        .mismatch(
            "values without a failure, a fit or a requirement in them",
            counted.value.ty.to_string(),
        )
        .hint(hint)
}

/// A case that holds what the record in it holds
fn unwrapped(own: Code<Variant>) -> Code<Variant> {
    Code::new(move |machine| {
        let own = own.run(machine)?;
        if own.tag == Variant::NONE {
            return Ok(own);
        }
        let fields = own.only()?;
        Ok(Variant { fields, ..own })
    })
}

/// The inner lists one behind the other
fn flat(inner: KindId, code: Code<Elements<RecordValue>>, span: Span) -> AnyCode {
    of_element!(inner.element(), K => Kind::any(Code::<Elements<K>>::new(move |machine| {
        let mut all = GrowingList::default();
        for list in code.run(machine)?.read(machine, span)? {
            let list: Elements<K> = Place::only(inner).read(list)?;
            for element in list.read(machine, span)? {
                all.push(machine, element.clone(), span)?;
            }
        }
        Ok(all.done())
    })))
}

/// The code of `min` and `max`
fn nearest_end<K: Kind + PartialOrd + Copy>(
    is_least: bool,
    codes: Vec<AnyCode>,
) -> Option<AnyCode> {
    let codes: Vec<Code<K>> = codes.into_iter().map(K::known).collect::<Option<_>>()?;
    let (first, others) = codes.split_first()?;
    let (first, others) = (first.clone(), others.to_vec());
    Some(Kind::any(Code::<K>::new(move |machine| {
        others.iter().try_fold(first.run(machine)?, |own, other| {
            let other = other.run(machine)?;
            let is_nearer = if is_least { other < own } else { other > own };
            Ok(if is_nearer { other } else { own })
        })
    })))
}

/// The code of `clamp`. With its ends in the wrong order no value lies between them, so the run ends
fn clamped<K: Kind + PartialOrd + Copy>(
    ty: &Type,
    codes: [AnyCode; 3],
    span: Span,
) -> Option<AnyCode> {
    let [value, low, high] = codes.map(K::known);
    let (value, low, high, ty) = (value?, low?, high?, ty.clone());
    Some(Kind::any(Code::<K>::new(move |machine| {
        let (value, low, high) = (value.run(machine)?, low.run(machine)?, high.run(machine)?);
        if low > high {
            let (low, high) = (written(&ty, &low)?, written(&ty, &high)?);
            let message =
                format!("no value lies from {low} to {high}, so `clamp` has none to give");
            return halt(
                Diagnostic::new(ErrorCode::NothingBetween, span, message)
                    .mismatch(format!("a `high` of {low} or more"), high)
                    .hint("`low` comes first. Where the sizes can cross, say which one counts, as in `min(max(x, low), high)`"),
            );
        }
        Ok(if value < low {
            low
        } else if value > high {
            high
        } else {
            value
        })
    })))
}
