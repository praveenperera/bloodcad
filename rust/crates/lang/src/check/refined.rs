//! A scalar type and the check that makes a value of it

use std::rc::Rc;

use feruscad::InputValue;
use feruscad_units::Quantity;

use super::{Checker, Faults, IfUnread, Told};
use crate::diagnostic::{Code as ErrorCode, Diagnostic, Note};
use crate::kinds::{AnyCode, Code, Kind};
use crate::machine::{Flow, Machine, Real, Stop, halt, whole};
use crate::source::Span;
use crate::syntax::{Expr, ExprKind, Name, Refined};
use crate::types::{Refinement, Type};

impl Checker<'_> {
    pub(super) fn refinement(&mut self, own: &Refined) -> Result<Type, Told> {
        let base = self.type_named(&own.base)?;
        if !matches!(base, Type::Quantity(_) | Type::Whole) {
            return Err(self.tell(
                Diagnostic::new(
                    ErrorCode::BadRefinement,
                    own.base.span,
                    "a type with a condition needs a scalar base",
                )
                .mismatch("a quantity, Number or Int", base.to_string()),
            ));
        }
        self.check_condition(&own.condition)?;
        let span = own.condition.span;
        let name = Name {
            text: "value".into(),
            span,
        };
        let ((value, condition), body) = self.in_body(Faults::EndTheRun, |checker| {
            let value = checker.declare(&name, &base, IfUnread::Nothing);
            let condition =
                checker.value_of(&own.condition, &Type::Truth, "the condition of the type");
            (value, condition.and_then(bool::known))
        });
        Ok(Type::Refined(Rc::new(Refinement {
            name: Rc::clone(&own.name.text),
            base,
            condition: condition.ok_or(Told)?,
            written: self.slice(span).into(),
            span,
            frame: body.places,
            value,
        })))
    }

    /// A condition sees one scalar. Its operators are checked and evaluated like those in a function.
    fn check_condition(&mut self, expr: &Expr) -> Result<(), Told> {
        match &expr.kind {
            ExprKind::Name(name) if &*name.text == "value" => Ok(()),
            ExprKind::Real(_) | ExprKind::Whole(_) | ExprKind::Bool(_) => Ok(()),
            ExprKind::Unary(_, value) => self.check_condition(value),
            ExprKind::Binary { left, right, .. } => {
                self.check_condition(left)?;
                self.check_condition(right)
            }
            _ => Err(self.tell(
                Diagnostic::new(
                    ErrorCode::BadRefinement,
                    expr.span,
                    "the condition of a type can only use `value`, scalar literals and operators",
                )
                .hint("write a comparison, such as `value > 0mm`"),
            )),
        }
    }
}

impl Refinement {
    /// Gives the scalar the checked type without changing its representation
    pub(crate) fn checked(self: &Rc<Self>, code: AnyCode, span: Span) -> Option<AnyCode> {
        match self.base {
            Type::Quantity(dimension) => {
                let raw = Real::known(code)?;
                let own = Rc::clone(self);
                Some(Kind::any(Code::new(move |machine| {
                    let value = raw.run(machine)?;
                    own.test(value, machine, span, || {
                        Quantity::new(value.get(), dimension).to_string()
                    })
                })))
            }
            Type::Whole => {
                let raw = i64::known(code)?;
                let own = Rc::clone(self);
                Some(Kind::any(Code::new(move |machine| {
                    own.test_whole(raw.run(machine)?, machine, span)
                })))
            }
            _ => None,
        }
    }

    pub(crate) fn check_input(
        &self,
        value: &InputValue,
        machine: &mut Machine,
        span: Span,
    ) -> Flow<()> {
        match value {
            InputValue::Quantity(quantity) => {
                let value = Real::new(quantity.value, span)?;
                self.test(value, machine, span, || quantity.to_string())?;
            }
            InputValue::Count(value) => {
                self.test_whole(*value, machine, span)?;
            }
            _ => {
                return halt(Diagnostic::new(
                    ErrorCode::Internal,
                    span,
                    "a refined input must be a scalar",
                ));
            }
        }
        Ok(())
    }

    fn test_whole(&self, value: i64, machine: &mut Machine, span: Span) -> Flow<i64> {
        let value = whole(Some(value), span)?;
        self.test(value, machine, span, || value.to_string())
    }

    fn test<K: Kind>(
        &self,
        value: K,
        machine: &mut Machine,
        span: Span,
        shown: impl FnOnce() -> String,
    ) -> Flow<K> {
        machine.call(span)?;
        let mut frame = self.frame.empty();
        self.value.write(&mut frame, value.clone())?;
        let holds = machine.within(frame, |machine| self.condition.run(machine));
        match holds {
            Ok(true) => Ok(value),
            Ok(false) => {
                let found = shown();
                halt(
                    Diagnostic::new(
                        ErrorCode::RefinementFailed,
                        span,
                        format!(
                            "`{found}` does not satisfy `{}`: `{}`",
                            self.name, self.written
                        ),
                    )
                    .mismatch(&self.written, found)
                    .note(self.span, format!("the condition of `{}`", self.name)),
                )
            }
            Err(mut stop) => {
                if let Stop::Halt(problem) = stop.as_mut() {
                    let note = format!("while checking `{}` with value `{}`", self.name, shown());
                    problem.notes.push(Note { span, text: note });
                }
                Err(stop)
            }
        }
    }
}
