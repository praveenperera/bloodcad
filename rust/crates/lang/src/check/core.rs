//! Functions for any quantity and any list, which no Rust function with fixed types could be

use std::rc::Rc;

use bloodcad_units::{Angle, Dimension};

use super::call::Receiver;
use super::expr::{element_kind, same_kind};
use super::{Checked, Checker, Typed};
use crate::diagnostic::{Code as ErrorCode, Diagnostic};
use crate::kinds::{
    AnyCode, Banks, Code, Kind, KindId, Record as RecordValue, Text, Variant, each, of_element,
};
use crate::machine::{Cause, Machine, Raised, finite, whole};
use crate::source::Span;
use crate::syntax::Argument;
use crate::types::Type;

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

macro_rules! core {
    ($($on:ident $name:literal $signature:literal $doc:literal;)*) => {
        /// Every function of the language itself
        pub const CORE: &[CoreFunction] = &[$(CoreFunction { name: $name, signature: $signature, doc: $doc, on: On::$on }),*];
    };
}

core! {
    Quantity "abs" "abs(x: Q) -> Q" "without its sign";
    Quantity "min" "min(a: Q, b: Q) -> Q" "the smaller one";
    Quantity "max" "max(a: Q, b: Q) -> Q" "the larger one";
    Quantity "clamp" "clamp(x: Q, low: Q, high: Q) -> Q" "the nearest value within the two";
    Quantity "sqrt" "sqrt(x: Q^2) -> Q" "the square root, so the side of a square with an area";
    Quantity "squared" "squared(x: Q) -> Q^2" "times itself";
    Quantity "cubed" "cubed(x: Q) -> Q^3" "times itself twice";
    Quantity "hypot" "hypot(a: Q, b: Q) -> Q" "the diagonal of a rectangle";
    Quantity "atan2" "atan2(y: Q, x: Q) -> Angle" "the angle from the x axis to the point (x, y)";
    Quantity "floor" "floor(x: Number) -> Int" "the next whole number below. Of a quantity, divide it by a unit first";
    Quantity "ceil" "ceil(x: Number) -> Int" "the next whole number above";
    Quantity "round" "round(x: Number) -> Int" "the nearest whole number";
    Number "pow" "pow(x: Number, exponent: Number) -> Number" "a power";
    Number "exp" "exp(x: Number) -> Number" "a power of e";
    Number "ln" "ln(x: Number) -> Number" "the natural logarithm";
    Number "div" "div(a: Int, b: Int) -> Int" "how often b fits into a. `a % b` is the rest";
    Number "asin" "asin(x: Number) -> Angle" "the angle with this sine";
    Number "acos" "acos(x: Number) -> Angle" "the angle with this cosine";
    Number "atan" "atan(x: Number) -> Angle" "the angle with this tangent";
    Angle "sin" "sin(angle: Angle) -> Number" "exact at each quarter of a turn";
    Angle "cos" "cos(angle: Angle) -> Number" "exact at each quarter of a turn";
    Angle "tan" "tan(angle: Angle) -> Number" "of an angle that is no quarter of a turn";
    Angle "radians" "radians(angle: Angle) -> Number" "for a formula that needs a plain number, such as the length of an arc";
    List "len" "len(list: List<T>) -> Int" "how many elements. Also of a Text, in characters";
    List "is_empty" "is_empty(list: List<T>) -> Bool" "whether it has no elements";
    List "first" "first(list: List<T>) -> Option<T>" "the first element, if there is one";
    List "last" "last(list: List<T>) -> Option<T>" "the last element, if there is one";
    List "reversed" "reversed(list: List<T>) -> List<T>" "from the last to the first";
    List "concat" "concat(list: List<T>, more: List<T>) -> List<T>" "one behind the other";
    List "flat" "flat(list: List<List<T>>) -> List<T>" "all inner lists as one, as after a loop in a loop";
    List "sum" "sum(list: List<Q>) -> Q" "all elements together";
    Option "or" "or(value: Option<T>, other: T) -> T" "the value, or the other one if it is missing";
    Option "is_some" "is_some(value: Option<T>) -> Bool" "whether it is there";
    Option "is_none" "is_none(value: Option<T>) -> Bool" "whether it is missing";
    Text "upper" "upper(text: Text) -> Text" "in capitals";
    Text "lower" "lower(text: Text) -> Text" "in small letters";
    Text "chars" "chars(text: Text) -> List<Text>" "its characters";
    Text "fault" "fault(reason: Text) -> Fault" "a fault of the model's own, for `return Err(fault(..))`";
    Condition "ensure" "ensure(condition: Bool, reason: Text) -> Result<()>" "a fault with this reason unless the condition holds";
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
        match self.on {
            On::Quantity => ty.dimension().is_some(),
            On::Number => ty.dimension() == Some(Dimension::NONE),
            On::Angle => ty.dimension() == Some(Dimension::ANGLE),
            On::List => matches!(ty, Type::List(_)) || self.name == "len" && *ty == Type::Text,
            On::Option => matches!(ty, Type::Option(_)),
            On::Text => *ty == Type::Text,
            On::Condition => *ty == Type::Truth,
        }
    }

    fn count(&self) -> usize {
        self.signature.matches(": ").count()
    }
}

impl Checker<'_> {
    /// A call of a function of the language itself, if it works on the first value
    pub(super) fn call_core(
        &mut self,
        function: &'static CoreFunction,
        receiver: &Receiver<'_>,
        arguments: &[Argument],
        span: Span,
    ) -> Option<Checked> {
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
            let _: Vec<Checked> = arguments
                .iter()
                .map(|argument| self.value(&argument.value))
                .collect();
            return Some(Err(self.mismatch(
                receiver.expr,
                &ty,
                &wanted,
                &format!("the value that `{name}` works on"),
            )));
        }
        if arguments.len() + 1 != function.count() {
            let _: Vec<Checked> = arguments
                .iter()
                .map(|argument| self.value(&argument.value))
                .collect();
            let problem = Diagnostic::new(
                ErrorCode::MissingArgument,
                span,
                format!("`{name}` takes {} values", function.count()),
            );
            return Some(Err(self.tell(
                problem
                    .mismatch(
                        function.count().to_string(),
                        (arguments.len() + 1).to_string(),
                    )
                    .hint(format!("the call is `{}`", function.signature)),
            )));
        }
        Some(self.core_value(function, receiver, arguments, span))
    }

    fn core_value(
        &mut self,
        function: &'static CoreFunction,
        receiver: &Receiver<'_>,
        arguments: &[Argument],
        span: Span,
    ) -> Checked {
        let own = &receiver.value;
        let real = |value: &Typed| match value.ty {
            Type::Whole => value
                .code::<i64>()
                .map(|code| code.map(|value| value as f64)),
            _ => value.code::<f64>(),
        };
        let place = format!("the other value of `{}`", function.name);
        Ok(match function.name {
            "abs" if own.ty == Type::Whole => Typed {
                ty: Type::Whole,
                code: own
                    .code::<i64>()
                    .map(|code| Kind::any(code.map(|value: i64| value.abs()))),
            },
            "abs" => Typed {
                ty: own.ty.clone(),
                code: own
                    .code::<f64>()
                    .map(|code| Kind::any(code.map(|value: f64| value.abs()))),
            },
            "min" | "max" | "clamp" => {
                let mut values = vec![own.clone()];
                for argument in arguments {
                    let value = self.expr(&argument.value, Some(&own.ty))?;
                    // whole numbers stay whole among each other
                    let whole = value.ty == Type::Whole && own.ty == Type::Whole;
                    let number = own.ty == Type::Whole && value.ty == Type::NUMBER;
                    if whole || number {
                        values.push(value);
                    } else {
                        let code = self.fitted(&value, &argument.value, &own.ty, &place);
                        values.push(Typed {
                            ty: own.ty.clone(),
                            code,
                        });
                    }
                }
                // `min(0, x)` has its unit on the other side
                let name = function.name;
                if values.iter().all(|value| value.ty == Type::Whole) {
                    let codes: Option<Vec<Code<i64>>> =
                        values.iter().map(|value| value.code::<i64>()).collect();
                    let code = codes.map(|codes| {
                        Code::new(move |machine: &mut Machine| {
                            let values = codes
                                .iter()
                                .map(|code| code.run(machine))
                                .collect::<Result<Vec<_>, _>>()?;
                            Ok(limited(name, &values))
                        })
                    });
                    return Ok(Typed {
                        ty: Type::Whole,
                        code: code.map(Kind::any),
                    });
                }
                let ty = if own.ty == Type::Whole {
                    Type::NUMBER
                } else {
                    own.ty.clone()
                };
                let codes: Option<Vec<Code<f64>>> = values.iter().map(real).collect();
                let code = codes.map(|codes| {
                    Code::new(move |machine: &mut Machine| {
                        let values = codes
                            .iter()
                            .map(|code| code.run(machine))
                            .collect::<Result<Vec<_>, _>>()?;
                        Ok(limited(name, &values))
                    })
                });
                Typed {
                    ty,
                    code: code.map(Kind::any),
                }
            }
            "sqrt" => {
                let dimension = own.ty.dimension().unwrap_or(Dimension::NONE);
                let Some(root) = dimension.root() else {
                    let problem = Diagnostic::new(
                        ErrorCode::UnitMismatch,
                        receiver.expr.span,
                        format!("a {} has no square root", own.ty),
                    )
                    .mismatch("a Number, an Area, or another square", own.ty.to_string());
                    return Err(self
                        .tell(problem.hint("take the root of a product, as in `(a * b).sqrt()`")));
                };
                self.computed_real(real(own), Type::Quantity(root), span, f64::sqrt)
            }
            "squared" | "cubed" => {
                let power = if function.name == "squared" { 2 } else { 3 };
                let dimension = own.ty.dimension().unwrap_or(Dimension::NONE);
                let ty = self.combined(span, dimension.power(power))?;
                self.computed_real(real(own), ty, span, move |value| {
                    value.powi(i32::from(power))
                })
            }
            "hypot" | "atan2" => {
                let own = Typed {
                    ty: Type::Quantity(own.ty.dimension().unwrap_or(Dimension::NONE)),
                    code: real(own).map(Kind::any),
                };
                let other = self
                    .value_of(&arguments[0].value, &own.ty, &place)
                    .and_then(f64::known);
                let angle = function.name == "atan2";
                let code = own.code::<f64>().zip(other).map(|(a, b)| {
                    Code::new(move |machine: &mut Machine| {
                        let (a, b) = (a.run(machine)?, b.run(machine)?);
                        finite(
                            if angle {
                                a.atan2(b).to_degrees()
                            } else {
                                a.hypot(b)
                            },
                            span,
                        )
                    })
                });
                Typed {
                    ty: if angle {
                        Type::Quantity(Dimension::ANGLE)
                    } else {
                        own.ty
                    },
                    code: code.map(Kind::any),
                }
            }
            "floor" | "ceil" | "round" => {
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
                let step: fn(f64) -> f64 = match function.name {
                    "floor" => f64::floor,
                    "ceil" => f64::ceil,
                    _ => f64::round,
                };
                let code = own.code::<f64>().map(|code| {
                    Code::new(move |machine: &mut Machine| {
                        let value = step(code.run(machine)?);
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
            "div" => {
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
                    .value_of(&arguments[0].value, &Type::Whole, &place)
                    .and_then(i64::known);
                let code = own.code::<i64>().zip(other).map(|(a, b)| {
                    Code::new(move |machine: &mut Machine| {
                        let (a, b) = (a.run(machine)?, b.run(machine)?);
                        if b == 0 {
                            return finite(f64::INFINITY, span).map(|_| 0);
                        }
                        Ok(a.div_euclid(b))
                    })
                });
                Typed {
                    ty: Type::Whole,
                    code: code.map(Kind::any),
                }
            }
            "pow" => {
                let exponent = self
                    .value_of(&arguments[0].value, &Type::NUMBER, &place)
                    .and_then(f64::known);
                let code = real(own).zip(exponent).map(|(a, b)| {
                    Code::new(move |machine: &mut Machine| {
                        finite(a.run(machine)?.powf(b.run(machine)?), span)
                    })
                });
                Typed {
                    ty: Type::NUMBER,
                    code: code.map(Kind::any),
                }
            }
            "exp" => self.computed_real(real(own), Type::NUMBER, span, f64::exp),
            "ln" => self.computed_real(real(own), Type::NUMBER, span, f64::ln),
            "asin" => {
                self.computed_real(real(own), Type::Quantity(Dimension::ANGLE), span, |value| {
                    value.asin().to_degrees()
                })
            }
            "acos" => {
                self.computed_real(real(own), Type::Quantity(Dimension::ANGLE), span, |value| {
                    value.acos().to_degrees()
                })
            }
            "atan" => {
                self.computed_real(real(own), Type::Quantity(Dimension::ANGLE), span, |value| {
                    value.atan().to_degrees()
                })
            }
            "sin" => self.computed_real(real(own), Type::NUMBER, span, |value| {
                Angle::degrees(value).sin()
            }),
            "cos" => self.computed_real(real(own), Type::NUMBER, span, |value| {
                Angle::degrees(value).cos()
            }),
            "tan" => self.computed_real(real(own), Type::NUMBER, span, |value| {
                Angle::degrees(value).tan()
            }),
            "radians" => self.computed_real(real(own), Type::NUMBER, span, |value| {
                Angle::degrees(value).radians()
            }),
            "or" => {
                let Type::Option(inner) = &own.ty else {
                    return Err(super::Told);
                };
                let inner = (**inner).clone();
                let other = self.value_of(&arguments[0].value, &inner, &place);
                let code = own.code::<Variant>().zip(other).map(|(own, other)| {
                    each!(other, other => Kind::any(Code::new(move |machine| {
                        let own = own.run(machine)?;
                        if own.tag == Variant::SOME { Ok(own.only()) } else { other.run(machine) }
                    })))
                });
                Typed { ty: inner, code }
            }
            "is_some" | "is_none" => {
                let tag = if function.name == "is_some" {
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
            "upper" => self.changed_text(own, span, |text| text.to_uppercase()),
            "lower" => self.changed_text(own, span, |text| text.to_lowercase()),
            "len" if own.ty == Type::Text => Typed {
                ty: Type::Whole,
                code: own
                    .code::<Text>()
                    .map(|code| Kind::any(code.map(|text: Text| text.chars().count() as i64))),
            },
            "chars" => {
                let code = own.code::<Text>().map(|code| {
                    Code::<Rc<[Text]>>::new(move |machine| {
                        let text = code.run(machine)?;
                        machine.elements(text.chars().count(), span)?;
                        Ok(text.chars().map(|c| Text::from(c.to_string())).collect())
                    })
                });
                Typed {
                    ty: Type::Text.list(),
                    code: code.map(Kind::any),
                }
            }
            "fault" => Typed {
                ty: Type::Geometry(KindId::Fault),
                code: own.code::<Text>().map(|code| {
                    Kind::any(code.map(move |reason: Text| Raised::new(Cause::Own(reason), span)))
                }),
            },
            "ensure" => {
                let reason = self
                    .value_of(&arguments[0].value, &Type::Text, "the reason of `ensure`")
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
            _ => self.list_value(function.name, receiver, arguments, span)?,
        })
    }

    fn computed_real(
        &self,
        code: Option<Code<f64>>,
        ty: Type,
        span: Span,
        step: impl Fn(f64) -> f64 + 'static,
    ) -> Typed {
        let code = code.map(|code| {
            Code::new(move |machine: &mut Machine| finite(step(code.run(machine)?), span))
        });
        Typed {
            ty,
            code: code.map(Kind::any),
        }
    }

    fn changed_text(&self, own: &Typed, span: Span, change: fn(&str) -> String) -> Typed {
        let code = own.code::<Text>().map(|code| {
            Code::new(move |machine: &mut Machine| {
                let text = change(&code.run(machine)?);
                machine.letters(text.len(), span)?;
                Ok(Text::from(text))
            })
        });
        Typed {
            ty: Type::Text,
            code: code.map(Kind::any),
        }
    }

    fn list_value(
        &mut self,
        name: &str,
        receiver: &Receiver<'_>,
        arguments: &[Argument],
        span: Span,
    ) -> Checked {
        let own = &receiver.value;
        let Type::List(element) = &own.ty else {
            return Err(super::Told);
        };
        let element = (**element).clone();
        let ty = match name {
            "len" => Type::Whole,
            "is_empty" => Type::Truth,
            "first" | "last" => element.clone().option(),
            "reversed" | "concat" => own.ty.clone(),
            "sum" => {
                if element.dimension().is_none() {
                    let problem = Diagnostic::new(
                        ErrorCode::TypeMismatch,
                        receiver.expr.span,
                        "only numbers and quantities have a sum",
                    )
                    .mismatch("a list of quantities", own.ty.to_string());
                    return Err(self.tell(problem.hint("join solids in a loop: `for more in list with all = first { all.join(more)? }`")));
                }
                element.clone()
            }
            _ => {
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
        let more = match (name, arguments) {
            ("concat", [more]) => {
                match self.value_of(&more.value, &own.ty, "the other value of `concat`") {
                    Some(more) => Some(more),
                    None => return Ok(Typed::told(ty)),
                }
            }
            _ => None,
        };
        let Some(code) = own.code.clone() else {
            return Ok(Typed::told(ty));
        };
        if name == "sum" {
            let code = if element == Type::Whole {
                <Rc<[i64]>>::known(code).map(|code| {
                    Kind::any(Code::<i64>::new(move |machine| {
                        let list = code.run(machine)?;
                        whole(
                            list.iter()
                                .try_fold(0_i64, |sum, value| sum.checked_add(*value)),
                            span,
                        )
                    }))
                })
            } else {
                <Rc<[f64]>>::known(code).map(|code| {
                    Kind::any(Code::<f64>::new(move |machine| {
                        finite(code.run(machine)?.iter().sum(), span)
                    }))
                })
            };
            return Ok(Typed { ty, code });
        }
        if name == "flat" {
            let kind = element.kind();
            let code = <Rc<[RecordValue]>>::known(code).map(|code| flat(kind, code, span));
            return Ok(Typed { ty, code });
        }
        let wrapped = element.kind();
        let code = of_element!(element_kind(&element), K => {
            <Rc<[K]>>::known(code).and_then(|code| match name {
                "len" => Some(Kind::any(code.map(|list| list.len() as i64))),
                "is_empty" => Some(Kind::any(code.map(|list| list.is_empty()))),
                "reversed" => Some(Kind::any(Code::<Rc<[K]>>::new(move |machine| {
                    let list = code.run(machine)?;
                    machine.elements(list.len(), span)?;
                    Ok(list.iter().rev().cloned().collect())
                }))),
                "concat" => {
                    let more = same_kind(&code, more?)?;
                    Some(Kind::any(Code::<Rc<[K]>>::new(move |machine| {
                        let (list, more) = (code.run(machine)?, more.run(machine)?);
                        machine.elements(list.len() + more.len(), span)?;
                        Ok(list.iter().chain(more.iter()).cloned().collect())
                    })))
                }
                _ => {
                    let first = name == "first";
                    let one = code.map(move |list| if first { list.first().cloned() } else { list.last().cloned() });
                    let is_list = wrapped.is_list();
                    Some(Kind::any(one.map(move |one| match one {
                        None => Variant::none(),
                        // the record around an inner list is just what a case holds
                        Some(one) if is_list => {
                            let mut banks = Banks::default();
                            K::bank_mut(&mut banks).push(one);
                            let around = RecordValue::bank(&banks).first().cloned();
                            Variant { tag: Variant::SOME, fields: around.unwrap_or_default() }
                        }
                        Some(one) => Variant::some(one),
                    })))
                }
            })
        });
        Ok(Typed { ty, code })
    }
}

/// The inner lists one behind the other
fn flat(inner: KindId, code: Code<Rc<[RecordValue]>>, span: Span) -> AnyCode {
    /// Joins lists of any kind that lie in records
    trait Joined: Kind {
        fn joined(lists: Vec<Self>) -> Self;
        fn count(&self) -> usize;
    }
    impl<K: crate::kinds::Element> Joined for Rc<[K]>
    where
        Rc<[K]>: Kind,
    {
        fn joined(lists: Vec<Self>) -> Self {
            lists.iter().flat_map(|list| list.iter().cloned()).collect()
        }
        fn count(&self) -> usize {
            self.len()
        }
    }
    of_element!(inner.element(), K => Kind::any(Code::<Rc<[K]>>::new(move |machine| {
        let lists: Vec<Rc<[K]>> = code.run(machine)?.iter().map(|record| <Rc<[K]>>::bank(record)[0].clone()).collect();
        machine.elements(lists.iter().map(Joined::count).sum(), span)?;
        Ok(Joined::joined(lists))
    })))
}

fn limited<T: PartialOrd + Copy>(name: &str, values: &[T]) -> T {
    let mut values = values.iter().copied();
    let Some(first) = values.next() else {
        unreachable!("a call has a first value")
    };
    match name {
        "min" => values.fold(first, |a, b| if b < a { b } else { a }),
        "max" => values.fold(first, |a, b| if b > a { b } else { a }),
        _ => {
            let low = values.next().unwrap_or(first);
            let high = values.next().unwrap_or(first);
            if first < low {
                low
            } else if first > high {
                high
            } else {
                first
            }
        }
    }
}
