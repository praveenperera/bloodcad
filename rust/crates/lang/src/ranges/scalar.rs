//! Bounds for explicit scalar guards, drawn from the checked model.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use feruscad::ranges::{GuardBound, GuardVerdict, InputDomain, Region};

use crate::lexer::MOST_INT;
use crate::machine::Real;
use crate::source::{Source, Span};
use crate::syntax::{Binary, Binding, Expr, ExprKind, Function, Statement, Target, Unary};
use crate::types::Type;

#[derive(Default)]
pub(crate) struct ScalarSyntax {
    pub build: Option<Rc<Function>>,
    pub globals: Vec<Rc<Binding>>,
    pub real_bindings: BTreeSet<Span>,
    pub divisor_checks: BTreeSet<Span>,
    pub guards: BTreeMap<Span, Expr>,
    pub math: BTreeMap<Span, (Math, Expr)>,
}

#[derive(Clone, Copy)]
pub(crate) enum Math {
    Abs,
    Squared,
}

impl ScalarSyntax {
    pub fn binding(&mut self, value: &Expr, ty: &Type) {
        if matches!(ty, Type::Quantity(_)) {
            self.real_bindings.insert(value.span);
        }
    }

    pub fn bounds(&self, source: &Source, region: &Region) -> Vec<GuardBound> {
        if self.guards.is_empty() && self.divisor_checks.is_empty() {
            return Vec::new();
        }
        let mut env = Environment {
            syntax: self,
            open_divisor: Cell::new(None),
            values: region
                .iter()
                .map(|(name, domain)| (name.as_str(), Value::of(domain)))
                .collect(),
        };
        let mut open_divisors = BTreeSet::new();
        for binding in &self.globals {
            open_divisors.extend(env.bind(binding));
        }
        let mut answers = BTreeMap::new();
        if let Some(build) = &self.build {
            for statement in &build.body.statements {
                let value = match statement {
                    Statement::Let(binding) => &binding.value,
                    Statement::Do(value) => value,
                };
                // Only direct guards in build are handled. A call inside a loop,
                // branch, helper or handled Result still gets an open answer.
                if let ExprKind::Try { value, .. } = &value.kind
                    && let Some(condition) = self.guards.get(&value.span)
                {
                    let verdict = match env.eval(condition) {
                        Some(Value::Truth(Truth::Yes)) => GuardVerdict::Holds,
                        Some(Value::Truth(Truth::No)) => GuardVerdict::Violates,
                        _ => GuardVerdict::Open,
                    };
                    answers.insert(value.span, verdict);
                }
                if let Statement::Let(binding) = statement {
                    open_divisors.extend(env.bind(binding));
                }
            }
        }
        self.guards
            .iter()
            .map(|(span, condition)| GuardBound {
                line: source.place(condition.span.start).line,
                condition: source.slice(condition.span).to_string(),
                verdict: answers.get(span).copied().unwrap_or(GuardVerdict::Open),
            })
            .chain(open_divisors.into_iter().map(|span| GuardBound {
                line: source.place(span.start).line,
                condition: source.slice(span).to_string(),
                verdict: GuardVerdict::Open,
            }))
            .collect()
    }
}

/// The closed hull is used even at an excluded edge, which can only weaken a bound.
#[derive(Clone, Copy)]
struct Interval {
    low: f64,
    high: f64,
}

impl Interval {
    fn point(value: f64) -> Self {
        Self {
            low: value,
            high: value,
        }
    }

    fn rounded(low: f64, high: f64) -> Option<Self> {
        let (low, high) = (low.next_down(), high.next_up());
        (low.is_finite() && high.is_finite()).then_some(Self { low, high })
    }

    fn contains_zero(self) -> bool {
        self.low <= 0.0 && self.high >= 0.0
    }

    fn valid_divisor(self) -> bool {
        self.low.is_finite() && self.high.is_finite() && !self.contains_zero()
    }

    fn arithmetic(self, op: Binary, other: Self) -> Option<Self> {
        match op {
            Binary::Add => Self::rounded(self.low + other.low, self.high + other.high),
            Binary::Subtract => Self::rounded(self.low - other.high, self.high - other.low),
            Binary::Multiply => self.corners(other, |a, b| a * b),
            Binary::Divide if other.valid_divisor() => self.corners(other, |a, b| a / b),
            _ => None,
        }
    }

    fn corners(self, other: Self, apply: impl Fn(f64, f64) -> f64) -> Option<Self> {
        let corners = [
            apply(self.low, other.low),
            apply(self.low, other.high),
            apply(self.high, other.low),
            apply(self.high, other.high),
        ];
        if corners.iter().any(|value| !value.is_finite()) {
            return None;
        }
        let low = corners.into_iter().fold(f64::INFINITY, f64::min);
        let high = corners.into_iter().fold(f64::NEG_INFINITY, f64::max);
        Self::rounded(low, high)
    }

    fn abs(self) -> Self {
        let a = self.low.abs();
        let b = self.high.abs();
        Self {
            low: if self.contains_zero() { 0.0 } else { a.min(b) },
            high: a.max(b),
        }
    }
}

#[derive(Clone, Copy)]
enum Truth {
    Yes,
    No,
    Either,
}

impl From<bool> for Truth {
    fn from(value: bool) -> Self {
        if value { Self::Yes } else { Self::No }
    }
}

impl Truth {
    fn not(self) -> Self {
        match self {
            Self::Yes => Self::No,
            Self::No => Self::Yes,
            Self::Either => Self::Either,
        }
    }

    fn and(self, other: Self) -> Self {
        match (self, other) {
            (Self::No, _) | (_, Self::No) => Self::No,
            (Self::Yes, own) | (own, Self::Yes) => own,
            _ => Self::Either,
        }
    }
}

#[derive(Clone, Copy)]
enum Value {
    Real(Interval),
    Whole(i64),
    Truth(Truth),
}

impl Value {
    fn of(domain: &InputDomain) -> Option<Self> {
        match domain {
            InputDomain::Continuous { low, high, .. } => Some(Self::Real(Interval {
                low: low.value,
                high: high.value,
            })),
            InputDomain::Whole { low, high } if low == high => Some(Self::Whole(*low)),
            InputDomain::Truth(values) if values.len() == 1 => Some(Self::Truth(values[0].into())),
            _ => None,
        }
    }

    fn real(self) -> Option<Interval> {
        match self {
            Self::Real(bounds) => Some(bounds),
            Self::Whole(value) => Some(Interval::point(Real::from(value).get())),
            Self::Truth(_) => None,
        }
    }

    fn truth(self) -> Option<Truth> {
        match self {
            Self::Truth(value) => Some(value),
            _ => None,
        }
    }

    fn whole(value: i64) -> Option<Self> {
        (-MOST_INT..=MOST_INT)
            .contains(&value)
            .then_some(Self::Whole(value))
    }

    fn unary(self, op: Unary) -> Option<Self> {
        match (op, self) {
            (Unary::Minus, Self::Whole(value)) => Self::whole(-value),
            (Unary::Minus, Self::Real(Interval { low, high })) => Some(Self::Real(Interval {
                low: -high,
                high: -low,
            })),
            (Unary::Not, Self::Truth(value)) => Some(Self::Truth(value.not())),
            _ => None,
        }
    }

    fn math(self, op: Math) -> Option<Self> {
        match (op, self) {
            (Math::Abs, Self::Whole(value)) => Self::whole(value.abs()),
            (Math::Abs, _) => Some(Self::Real(self.real()?.abs())),
            (Math::Squared, _) => {
                let Interval { low, high } = self.real()?.abs();
                Some(Self::Real(Interval::rounded(low * low, high * high)?))
            }
        }
    }

    fn binary(self, op: Binary, other: Self) -> Option<Self> {
        let truth = match (self, other) {
            (Self::Truth(a), Self::Truth(b)) => match (a, b) {
                (Truth::Yes | Truth::No, Truth::Yes | Truth::No) => compare(
                    op,
                    matches!(a, Truth::Yes),
                    matches!(a, Truth::Yes),
                    matches!(b, Truth::Yes),
                    matches!(b, Truth::Yes),
                )?,
                _ => Truth::Either,
            },
            (Self::Whole(a), Self::Whole(b)) if op != Binary::Divide => match op {
                Binary::Add => return Self::whole(a.checked_add(b)?),
                Binary::Subtract => return Self::whole(a.checked_sub(b)?),
                Binary::Multiply => return Self::whole(a.checked_mul(b)?),
                Binary::Remainder => return Self::whole(a.checked_rem_euclid(b)?),
                _ => compare(op, a, a, b, b)?,
            },
            _ => {
                let (a, b) = (self.real()?, other.real()?);
                if matches!(
                    op,
                    Binary::Add | Binary::Subtract | Binary::Multiply | Binary::Divide
                ) {
                    return Some(Self::Real(a.arithmetic(op, b)?));
                }
                compare(op, a.low, a.high, b.low, b.high)?
            }
        };
        Some(Self::Truth(truth))
    }
}

fn compare<T: PartialOrd>(
    op: Binary,
    low: T,
    high: T,
    other_low: T,
    other_high: T,
) -> Option<Truth> {
    let (yes, no) = match op {
        Binary::Less => (high < other_low, low >= other_high),
        Binary::AtMost => (high <= other_low, low > other_high),
        Binary::More => (low > other_high, high <= other_low),
        Binary::AtLeast => (low >= other_high, high < other_low),
        Binary::Equal | Binary::NotEqual => {
            let same = low == high && other_low == other_high && low == other_low;
            let apart = high < other_low || low > other_high;
            if op == Binary::Equal {
                (same, apart)
            } else {
                (apart, same)
            }
        }
        _ => return None,
    };
    Some(if yes {
        Truth::Yes
    } else if no {
        Truth::No
    } else {
        Truth::Either
    })
}

struct Environment<'a> {
    syntax: &'a ScalarSyntax,
    values: BTreeMap<&'a str, Option<Value>>,
    open_divisor: Cell<Option<Span>>,
}

impl<'a> Environment<'a> {
    fn bind(&mut self, binding: &'a Binding) -> Option<Span> {
        self.open_divisor.set(None);
        let mut value = self.eval(&binding.value);
        match &binding.target {
            Target::Name(name) => {
                if self.syntax.real_bindings.contains(&binding.value.span) {
                    value = value.and_then(Value::real).map(Value::Real);
                }
                self.values.insert(&name.text, value);
            }
            Target::Parts(names, _) => {
                for name in names {
                    self.values.insert(&name.text, None);
                }
            }
        }
        self.open_divisor.take()
    }

    fn eval(&self, expr: &Expr) -> Option<Value> {
        if let Some((op, input)) = self.syntax.math.get(&expr.span) {
            return self.eval(input)?.math(*op);
        }
        match &expr.kind {
            ExprKind::Real(value) => Some(Value::Real(Interval::point(value.value))),
            ExprKind::Whole(value) => Value::whole(*value),
            ExprKind::Bool(value) => Some(Value::Truth((*value).into())),
            ExprKind::Name(name) => self.values.get(&*name.text).copied().flatten(),
            ExprKind::Unary(op, value) => self.eval(value)?.unary(*op),
            ExprKind::Binary {
                operator,
                left,
                right,
                ..
            } => {
                let a = self.eval(left);
                match operator {
                    Binary::And | Binary::Or => {
                        let is_or = *operator == Binary::Or;
                        let a = a.and_then(Value::truth);
                        let a = if is_or { a.map(Truth::not) } else { a };
                        let answer = if matches!(a, Some(Truth::No)) {
                            Truth::No
                        } else {
                            // The right side may still run when the left is unknown.
                            let b = self.eval(right)?.truth()?;
                            a?.and(if is_or { b.not() } else { b })
                        };
                        Some(Value::Truth(if is_or { answer.not() } else { answer }))
                    }
                    _ => {
                        let b = self.eval(right);
                        let result = a.zip(b).and_then(|(a, b)| a.binary(*operator, b));
                        // Keep the first possible divisor halt. A bounded division
                        // with no result can also have overflowed.
                        if self.open_divisor.get().is_none()
                            && self.syntax.divisor_checks.contains(&expr.span)
                            && (!b.and_then(Value::real).is_some_and(Interval::valid_divisor)
                                || (*operator == Binary::Divide && a.is_some() && result.is_none()))
                        {
                            self.open_divisor.set(Some(expr.span));
                        }
                        result
                    }
                }
            }
            _ => None,
        }
    }
}
