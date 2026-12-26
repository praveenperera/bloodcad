//! Signs between values, with their dimensions

use feruscad_units::Dimension;

use super::expr::same_kind;
use super::{Checked, Checker, Told, Typed, article, usual_unit};
use crate::diagnostic::{Code as ErrorCode, Diagnostic};
use crate::kinds::{Code, Kind, KindId, Text, Variant};
use crate::machine::{Machine, Real, whole};
use crate::source::Span;
use crate::syntax::{Binary, Expr, ExprKind, Unary};
use crate::types::Type;

/// Two values as fractions
type Reals = Option<(Code<Real>, Code<Real>)>;

impl Checker<'_> {
    pub(super) fn unary(&mut self, operator: Unary, value: &Expr, span: Span) -> Checked {
        if operator == Unary::Not {
            let code = self
                .value_of(value, &Type::Truth, "the value behind `!`")
                .and_then(bool::known);
            return Ok(Typed {
                ty: Type::Truth,
                code: code.map(|code| Kind::any(code.map(|value: bool| !value))),
            });
        }
        let own = self.value(value)?.into_base();
        let code = match &own.ty {
            Type::Quantity(_) => own
                .code::<Real>()
                .map(|code| Kind::any(code.map(|value: Real| -value))),
            Type::Whole => own
                .code::<i64>()
                .map(|code| Kind::any(code.map(|value: i64| -value))),
            Type::Point2 => own
                .code::<[Real; 2]>()
                .map(|code| Kind::any(code.map(|point: [Real; 2]| point.map(|part| -part)))),
            Type::Point3 => own
                .code::<[Real; 3]>()
                .map(|code| Kind::any(code.map(|point: [Real; 3]| point.map(|part| -part)))),
            // a direction the other way round
            Type::Geometry(_)
                if self.registry.named("reversed").any(|function| {
                    function
                        .parameters
                        .first()
                        .is_some_and(|first| first.ty == own.ty)
                }) =>
            {
                return self.call_for_sign("reversed", vec![own], span);
            }
            _ => {
                let problem = Diagnostic::new(
                    ErrorCode::TypeMismatch,
                    value.span,
                    "`-` stands before a number, a point or a direction",
                )
                .mismatch("a number, a point or a direction", own.ty.to_string());
                let hint = matches!(own.ty, Type::Result(_)).then_some("write `?` behind it");
                let mut problem = problem;
                problem.hint = hint.map(str::to_string);
                return Err(self.tell(problem));
            }
        };
        Ok(Typed { ty: own.ty, code })
    }

    pub(super) fn binary(
        &mut self,
        operator: Binary,
        sign: Span,
        left: &Expr,
        right: &Expr,
        span: Span,
    ) -> Checked {
        if matches!(operator, Binary::And | Binary::Or) {
            let a = self
                .value_of(left, &Type::Truth, "both sides of the sign")
                .and_then(bool::known);
            let b = self
                .value_of(right, &Type::Truth, "both sides of the sign")
                .and_then(bool::known);
            let all = operator == Binary::And;
            // the right side runs only if the left one does not decide
            let code = a.zip(b).map(|(a, b)| {
                Kind::any(Code::new(move |machine: &mut Machine| {
                    if a.run(machine)? == all {
                        b.run(machine)
                    } else {
                        Ok(!all)
                    }
                }))
            });
            return Ok(Typed {
                ty: Type::Truth,
                code,
            });
        }
        let compares = matches!(
            operator,
            Binary::Equal
                | Binary::NotEqual
                | Binary::Less
                | Binary::AtMost
                | Binary::More
                | Binary::AtLeast
        );
        let a = self.expr(left, None);
        // the left side of a comparison tells what `.Case` is one of
        let hint = a.as_ref().ok().map(|a| a.ty.closed()).filter(|_| compares);
        let b = self.expr(right, hint.as_ref());
        let (a, b) = (a?.into_base(), b?.into_base());
        for (value, expr) in [(&a, left), (&b, right)] {
            if let Type::Result(_) = value.ty {
                let written = self.slice(expr.span).to_string();
                let problem = Diagnostic::new(
                    ErrorCode::IgnoredFailure,
                    expr.span,
                    "this step can fail, so it has no value yet",
                )
                .mismatch("a value", value.ty.to_string());
                return Err(self.tell(problem.hint(if written.len() < 40 {
                    format!("write `{written}?`")
                } else {
                    "write `?` behind it".to_string()
                })));
            }
        }
        // a bare zero takes the unit of the other side. As a factor it is a number like any other
        let of_one_kind = !matches!(operator, Binary::Multiply | Binary::Divide);
        let (one, other) = (a.ty.closed(), b.ty.closed());
        let a = self.operand(a, left, of_one_kind.then_some(&other));
        let b = self.operand(b, right, of_one_kind.then_some(&one));
        if compares {
            return self.compare(operator, sign, (&a, left), (&b, right), span);
        }
        self.arithmetic(operator, sign, (&a, left), (&b, right), span)
    }

    /// One side of a sign. A bare zero is a zero of the other side, if that is a quantity
    fn operand(&mut self, value: Typed, from: &Expr, other: Option<&Type>) -> Typed {
        let zero = other
            .filter(|other| value.ty == Type::Zero && other.dimension().is_some())
            .and_then(|other| self.turned(&value, other, from.span));
        zero.unwrap_or_else(|| self.closed(value, from.span))
    }

    fn reals(&self, a: &Typed, b: &Typed) -> Reals {
        let real = |value: &Typed| match value.ty {
            Type::Whole => value.code::<i64>().map(|code| code.map(Real::from)),
            _ => value.code::<Real>(),
        };
        real(a).zip(real(b))
    }

    fn compare(
        &mut self,
        operator: Binary,
        sign: Span,
        (a, left): (&Typed, &Expr),
        (b, right): (&Typed, &Expr),
        span: Span,
    ) -> Checked {
        let equality = matches!(operator, Binary::Equal | Binary::NotEqual);
        let wanted = operator == Binary::Equal;
        let code = match (&a.ty, &b.ty) {
            (Type::Whole, Type::Whole) => a
                .code::<i64>()
                .zip(b.code::<i64>())
                .map(|(a, b)| ordered(operator, a, b)),
            (one, other) if one.dimension().is_some() && other.dimension().is_some() => {
                if one.dimension() != other.dimension() {
                    return Err(self.unlike("compares", sign, (a, left), (b, right), span));
                }
                self.reals(a, b).map(|(a, b)| ordered(operator, a, b))
            }
            (Type::Truth, Type::Truth) if equality => a
                .code::<bool>()
                .zip(b.code::<bool>())
                .map(|(a, b)| ordered(operator, a, b)),
            (Type::Text, Type::Text) if equality => {
                a.code::<Text>().zip(b.code::<Text>()).map(|(a, b)| {
                    Code::new(move |machine| {
                        let (a, b) = (a.run(machine)?, b.run(machine)?);
                        Ok(a.is_same(&b, machine, span)? == wanted)
                    })
                })
            }
            (Type::Enum(one), Type::Enum(other))
                if equality
                    && a.ty == b.ty
                    && one.cases.iter().all(|case| case.fields.is_empty()) =>
            {
                let _ = other;
                a.code::<Variant>().zip(b.code::<Variant>()).map(|(a, b)| {
                    Code::new(move |machine| {
                        Ok((a.run(machine)?.tag == b.run(machine)?.tag) == wanted)
                    })
                })
            }
            _ => {
                let sign = self.slice(sign);
                if a.ty == b.ty {
                    let message = format!("`{sign}` does not work on {}", article(&a.ty));
                    let expected = if equality {
                        "numbers, quantities, texts or plain cases"
                    } else {
                        "numbers or quantities"
                    };
                    let problem = Diagnostic::new(ErrorCode::TypeMismatch, span, message)
                        .mismatch(expected, a.ty.to_string());
                    let is_same = self
                        .registry
                        .named("is_same")
                        .filter_map(|own| own.parameters.first())
                        .any(|first| first.ty == a.ty);
                    let hint = match &a.ty {
                        _ if is_same && equality => "write `a.is_same(b)`",
                        Type::Text | Type::Truth | Type::Enum(_) if !equality => {
                            "only `==` and `!=` work on it, as it has no order"
                        }
                        Type::Point2 | Type::Point3 if equality => {
                            "write `a.distance_to(b) < 0.001mm`"
                        }
                        Type::Geometry(_) => "compare sizes of them, such as a volume or a place",
                        _ => "look at its cases or its parts with `match`",
                    };
                    return Err(self.tell(problem.hint(hint)));
                }
                let message = format!(
                    "`{sign}` cannot compare {} and {}",
                    article(&a.ty),
                    article(&b.ty)
                );
                let problem = Diagnostic::new(ErrorCode::TypeMismatch, span, message)
                    .mismatch(a.ty.to_string(), b.ty.to_string());
                let hint = "both sides need the same type";
                return Err(self.tell(problem.hint(hint)));
            }
        };
        Ok(Typed {
            ty: Type::Truth,
            code: code.map(Kind::any),
        })
    }

    fn arithmetic(
        &mut self,
        operator: Binary,
        sign: Span,
        (a, left): (&Typed, &Expr),
        (b, right): (&Typed, &Expr),
        span: Span,
    ) -> Checked {
        if let (Some(one), Some(other)) = (a.ty.dimension(), b.ty.dimension()) {
            if matches!(operator, Binary::Divide | Binary::Remainder)
                && let Some(ranges) = &mut self.ranges
            {
                ranges.divisor_checks.insert(span);
            }
            if a.ty == Type::Whole && b.ty == Type::Whole && operator != Binary::Divide {
                let zip = a.code::<i64>().zip(b.code::<i64>());
                let code = zip.map(|(a, b)| {
                    Code::new(move |machine: &mut Machine| {
                        let (a, b) = (a.run(machine)?, b.run(machine)?);
                        if operator == Binary::Remainder && b == 0 {
                            return Real::new(f64::NAN, span).map(|_| 0);
                        }
                        let value = match operator {
                            Binary::Add => a.checked_add(b),
                            Binary::Subtract => a.checked_sub(b),
                            Binary::Remainder => a.checked_rem_euclid(b),
                            _ => a.checked_mul(b),
                        };
                        whole(value, span)
                    })
                });
                return Ok(Typed {
                    ty: Type::Whole,
                    code: code.map(Kind::any),
                });
            }
            let dimension = match operator {
                Binary::Multiply => one.times(other),
                Binary::Divide => one.over(other),
                _ if one == other => Ok(one),
                _ => {
                    let what = match operator {
                        Binary::Add => "adds",
                        Binary::Subtract => "subtracts",
                        _ => "divides",
                    };
                    return Err(self.unlike(what, sign, (a, left), (b, right), span));
                }
            };
            let dimension = match dimension {
                Ok(dimension) => dimension,
                Err(error) => {
                    return Err(self.tell(Diagnostic::new(
                        ErrorCode::UnitMismatch,
                        span,
                        error.to_string(),
                    )));
                }
            };
            let code = self.reals(a, b).map(|(a, b)| {
                Code::new(move |machine: &mut Machine| {
                    let (one, other) = (a.run(machine)?, b.run(machine)?);
                    let (a, b) = (one.get(), other.get());
                    let value = match operator {
                        Binary::Add => a + b,
                        Binary::Subtract => a - b,
                        Binary::Multiply => a * b,
                        Binary::Divide => a / b,
                        _ => return one.remainder(other, span),
                    };
                    Real::new(value, span)
                })
            });
            return Ok(Typed {
                ty: Type::Quantity(dimension),
                code: code.map(Kind::any),
            });
        }
        let is_way = |own: &Typed| own.ty == Type::Geometry(KindId::Direction);
        let is_length = |own: &Typed| own.ty == Type::Quantity(Dimension::LENGTH);
        if operator == Binary::Multiply {
            if is_way(a) && is_length(b) {
                return self.call_for_sign("step", vec![a.clone(), b.clone()], span);
            }
            if is_length(a) && is_way(b) {
                return self.call_for_sign("step", vec![b.clone(), a.clone()], span);
            }
        }
        let code = match (operator, &a.ty, &b.ty) {
            (Binary::Add, Type::Point2, Type::Point2) => points::<2>(a, b, span, |a, b| a + b),
            (Binary::Subtract, Type::Point2, Type::Point2) => points::<2>(a, b, span, |a, b| a - b),
            (Binary::Add, Type::Point3, Type::Point3) => points::<3>(a, b, span, |a, b| a + b),
            (Binary::Subtract, Type::Point3, Type::Point3) => points::<3>(a, b, span, |a, b| a - b),
            (Binary::Multiply | Binary::Divide, Type::Point2, other)
                if other.dimension() == Some(Dimension::NONE) =>
            {
                scaled::<2>(a, &self.number(b), span, operator)
            }
            (Binary::Multiply | Binary::Divide, Type::Point3, other)
                if other.dimension() == Some(Dimension::NONE) =>
            {
                scaled::<3>(a, &self.number(b), span, operator)
            }
            (Binary::Multiply, other, Type::Point2)
                if other.dimension() == Some(Dimension::NONE) =>
            {
                scaled::<2>(b, &self.number(a), span, operator)
            }
            (Binary::Multiply, other, Type::Point3)
                if other.dimension() == Some(Dimension::NONE) =>
            {
                scaled::<3>(b, &self.number(a), span, operator)
            }
            _ => return Err(self.no_operator(operator, sign, a, b, span)),
        };
        let ty = if matches!(a.ty, Type::Point2 | Type::Point3) {
            a.ty.clone()
        } else {
            b.ty.clone()
        };
        Ok(Typed { ty, code })
    }

    fn number(&self, value: &Typed) -> Typed {
        let code = match value.ty {
            Type::Whole => value.code::<i64>().map(|code| code.map(Real::from)),
            _ => value.code::<Real>(),
        };
        Typed {
            ty: Type::NUMBER,
            code: code.map(Kind::any),
        }
    }

    fn no_operator(
        &mut self,
        operator: Binary,
        sign: Span,
        a: &Typed,
        b: &Typed,
        span: Span,
    ) -> Told {
        let written = self.slice(sign).to_string();
        let message = format!(
            "`{written}` does not work with {} and {}",
            article(&a.ty),
            article(&b.ty)
        );
        let is = |name: &str| a.ty.to_string() == name && b.ty.to_string() == name;
        let (one, other) = (
            self.slice(Span {
                start: span.start,
                end: sign.start,
            })
            .trim()
            .to_string(),
            self.slice(Span {
                start: sign.end,
                end: span.end,
            })
            .trim()
            .to_string(),
        );
        let has_way = [a, b]
            .iter()
            .any(|own| own.ty == Type::Geometry(KindId::Direction));
        let hint = match operator {
            _ if has_way => "a direction times a length is a step to add to a point: `at + Z * 5mm`".to_string(),
            _ if is("Solid") || is("Drawing") => {
                let call = match operator {
                    Binary::Add => "join",
                    Binary::Subtract => "cut",
                    _ => "common",
                };
                format!("write `{one}.{call}({other})?`")
            }
            Binary::Add if a.ty == Type::Text || b.ty == Type::Text => "put values into a text with curly brackets: \"pin-{i}\"".to_string(),
            Binary::Add if matches!(a.ty, Type::List(_)) => format!("write `{one}.concat({other})`"),
            _ if matches!(a.ty, Type::Option(_)) || matches!(b.ty, Type::Option(_)) => "take another value for a missing one with `.or(..)`".to_string(),
            _ if matches!(a.ty, Type::Point2 | Type::Point3) || matches!(b.ty, Type::Point2 | Type::Point3) => "a point adds to a point of the same length, and scales by a plain number".to_string(),
            _ => "numbers, quantities and points have signs between them. For all else there are calls: `a.f(b)`".to_string(),
        };
        self.tell(
            Diagnostic::new(ErrorCode::TypeMismatch, span, message)
                .mismatch("two values of like types", format!("{} and {}", a.ty, b.ty))
                .hint(hint),
        )
    }

    /// Tells about two quantities that do not add up
    fn unlike(
        &mut self,
        what: &str,
        _sign: Span,
        (a, left): (&Typed, &Expr),
        (b, right): (&Typed, &Expr),
        span: Span,
    ) -> Told {
        let message = format!("this {what} {} and {}", article(&a.ty), article(&b.ty));
        // the side without a unit is the likely slip
        let plain = [(a, left, b), (b, right, a)]
            .into_iter()
            .find(|(one, ..)| one.ty.dimension() == Some(Dimension::NONE));
        if let Some((_, expr, other)) = plain {
            let unit = other.ty.dimension().and_then(usual_unit);
            let written = self.slice(expr.span).to_string();
            let literal = matches!(expr.kind, ExprKind::Whole(_) | ExprKind::Real(_));
            let mut problem = Diagnostic::new(ErrorCode::MissingUnit, expr.span, message)
                .mismatch(other.ty.to_string(), "Number");
            problem.hint = match unit {
                Some("deg") if !literal => Some("angles and plain numbers do not mix. Write `angle.radians()` for the plain number, or `* 1rad` and `* 1deg` for the angle".into()),
                Some(unit) if literal => Some(format!("write `{written}{unit}`, or another unit")),
                Some(unit) => Some(format!("multiply it by a unit, as in `{written} * 1{unit}`")),
                None => None,
            };
            return self.tell(problem);
        }
        let hint = match (a.ty.dimension(), b.ty.dimension()) {
            (Some(Dimension::ANGLE), Some(Dimension::LENGTH))
            | (Some(Dimension::LENGTH), Some(Dimension::ANGLE)) => {
                "an arc has the length `radius * angle.radians()`"
            }
            (Some(Dimension::AREA), Some(Dimension::LENGTH))
            | (Some(Dimension::LENGTH), Some(Dimension::AREA)) => {
                "a product of two lengths is an area. Divide it by a length, or take `.sqrt()`"
            }
            _ => "only quantities of one dimension go together",
        };
        self.tell(
            Diagnostic::new(ErrorCode::UnitMismatch, span, message)
                .mismatch(a.ty.to_string(), b.ty.to_string())
                .note(right.span, format!("this is {}", article(&b.ty)))
                .hint(hint),
        )
    }
}

fn ordered<T: PartialOrd + 'static>(operator: Binary, a: Code<T>, b: Code<T>) -> Code<bool> {
    Code::new(move |machine| {
        let (a, b) = (a.run(machine)?, b.run(machine)?);
        Ok(match operator {
            Binary::NotEqual => a != b,
            Binary::Less => a < b,
            Binary::AtMost => a <= b,
            Binary::More => a > b,
            Binary::AtLeast => a >= b,
            _ => a == b,
        })
    })
}

fn points<const N: usize>(
    a: &Typed,
    b: &Typed,
    span: Span,
    with: fn(f64, f64) -> f64,
) -> Option<crate::kinds::AnyCode>
where
    [Real; N]: Kind,
{
    let a = a.code::<[Real; N]>()?;
    let b = same_kind(&a, b.code.clone()?)?;
    Some(Kind::any(Code::<[Real; N]>::new(move |machine| {
        let (mut a, b) = (a.run(machine)?, b.run(machine)?);
        for (a, b) in a.iter_mut().zip(b) {
            *a = Real::new(with(a.get(), b.get()), span)?;
        }
        Ok(a)
    })))
}

fn scaled<const N: usize>(
    point: &Typed,
    by: &Typed,
    span: Span,
    operator: Binary,
) -> Option<crate::kinds::AnyCode>
where
    [Real; N]: Kind,
{
    let (point, by) = (point.code::<[Real; N]>()?, by.code::<Real>()?);
    Some(Kind::any(Code::<[Real; N]>::new(move |machine| {
        let (mut point, by) = (point.run(machine)?, by.run(machine)?.get());
        for part in &mut point {
            *part = Real::new(
                if operator == Binary::Divide {
                    part.get() / by
                } else {
                    part.get() * by
                },
                span,
            )?;
        }
        Ok(point)
    })))
}
