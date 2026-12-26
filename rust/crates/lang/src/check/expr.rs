//! Expressions, blocks, branches and loops

use std::rc::Rc;

use super::fit::listed_hint;
use super::{Checked, Checker, Faults, IfUnread, Loop, Steps, Told, Typed, article};
use crate::diagnostic::{Code as ErrorCode, Diagnostic};
use crate::host::caller_printer;
use crate::kinds::{
    AnyCode, Code, Element, Elements, Kind, KindId, Record as RecordValue, Variant, each,
    of_element, of_kind,
};
use crate::machine::{Flow, GrowingList, Machine, Raised, Real, halt};
use crate::nearest::nearest;
use crate::place::{Place, Variable, alone, misplaced, record};
use crate::source::Span;
use crate::syntax::{
    Argument, Binding, Block, Expr, ExprKind, For, Name, Series, Statement, Target,
};
use crate::types::{MustUse, Type};

/// `if done { return x }` before the rest of a function, one inside of the other
const MOST_EARLY_ENDS: u32 = 60;

/// What the place of an expression takes
#[derive(Clone, Copy)]
pub(super) enum Want<'t> {
    /// Anything
    Any,
    /// This type, which fits is up to the caller. It helps `[]`, `None` and `.Case`
    Hint(&'t Type),
    /// The end of a function that gives this type
    End(&'t Type),
    /// The end of a function that gives a `Result` of this type
    EndOfResult(&'t Type),
}

impl Want<'_> {
    /// Whether the value is the one of the whole function
    pub(super) fn ends(self) -> bool {
        matches!(self, Self::End(_) | Self::EndOfResult(_))
    }

    /// The whole type that it asks for
    pub(super) fn ty(self) -> Option<Type> {
        match self {
            Self::Any => None,
            Self::Hint(ty) | Self::End(ty) => Some(ty.clone()),
            Self::EndOfResult(inner) => Some(inner.clone().result()),
        }
    }
}

impl Checker<'_> {
    /// The body of a function
    pub(super) fn function_body(&mut self, body: &Block, result: &Type) -> Option<AnyCode> {
        let want = match result {
            Type::Result(inner) => Want::EndOfResult(inner),
            other => Want::End(other),
        };
        self.block(body, want).ok()?.code
    }

    /// An expression by itself. Nothing asks for a type, so a bare zero in it is a whole number
    pub(super) fn value(&mut self, expr: &Expr) -> Checked {
        let value = self.expr(expr, None)?;
        Ok(self.closed(value, expr.span))
    }

    /// The code of an expression that has to be of a type. `place` says what takes it
    pub(super) fn value_of(&mut self, expr: &Expr, ty: &Type, place: &str) -> Option<AnyCode> {
        let value = self.expr(expr, Some(ty)).ok()?;
        self.fitted(&value, expr, ty, place)
    }

    /// The value of a `let`
    pub(super) fn binding_value(&mut self, binding: &Binding) -> Checked {
        let value = self.binding_value_of(binding)?;
        if let Some(ranges) = &mut self.ranges {
            ranges.binding(&binding.value, &value.ty);
        }
        Ok(value)
    }

    fn binding_value_of(&mut self, binding: &Binding) -> Checked {
        let Some(name) = &binding.ty else {
            let value = self.value(&binding.value)?;
            if value.ty == Type::Nothing {
                let problem = Diagnostic::new(
                    ErrorCode::MissingValue,
                    binding.value.span,
                    "this gives no value that could get a name",
                );
                return Err(self.tell(problem.hint("leave out `let` and the name")));
            }
            return Ok(value);
        };
        let ty = self.type_named(name);
        let Ok(ty) = ty else {
            // the value may have problems of its own
            let _ = self.value(&binding.value);
            return Err(Told);
        };
        let code = self.value_of(&binding.value, &ty, "the type of the name");
        Ok(Typed { ty, code })
    }

    pub(super) fn end(&mut self, expr: &Expr, want: Want<'_>) -> Checked {
        // each branch of the last line ends the function too, so one can be a value and the other an `Err`
        if want.ends() {
            match &expr.kind {
                ExprKind::Block(block) => return self.block(block, want),
                ExprKind::Match { value, arms } => {
                    return self.match_value(value, arms, want, expr.span);
                }
                ExprKind::If {
                    condition,
                    then,
                    otherwise: Some(otherwise),
                } => {
                    let condition =
                        self.value_of(condition, &Type::Truth, "the condition of an `if`");
                    let (then, otherwise) = (self.block(then, want), self.block(otherwise, want));
                    let (then, otherwise) = (then?, otherwise?);
                    return Ok(Typed {
                        ty: then.ty,
                        code: choose(condition, then.code, otherwise.code),
                    });
                }
                _ => {}
            }
        }
        match want {
            Want::Any => self.expr(expr, None),
            Want::Hint(ty) => self.hinted(expr, ty),
            Want::End(ty) => {
                let value = self.expr(expr, Some(ty))?;
                if *ty == Type::Nothing && value.ty != Type::Nothing {
                    return self.dropped(expr, value);
                }
                let code = self.fitted(&value, expr, ty, "the value of the function");
                Ok(Typed {
                    ty: ty.clone(),
                    code,
                })
            }
            Want::EndOfResult(inner) => {
                let whole = inner.clone().result();
                let hint = if matches!(&expr.kind, ExprKind::Call { name, .. } if matches!(&*name.text, "Ok" | "Err"))
                {
                    &whole
                } else {
                    inner
                };
                let value = self.expr(expr, Some(hint))?;
                if value.ty == whole {
                    return Ok(value);
                }
                let value = if *inner == Type::Nothing && value.ty != Type::Nothing {
                    self.dropped(expr, value)?
                } else {
                    value
                };
                // a `Result` of something that can stand for the value, such as an outline for a drawing
                let value = match &value.ty {
                    Type::Result(own) if **own != *inner && self.stands_for(own, inner) => {
                        handed_on(&value, own)
                    }
                    Type::Result(_) if !matches!(inner, Type::Result(_)) => {
                        return Err(self.mismatch(
                            expr,
                            &value.ty,
                            &whole,
                            "the value of the function",
                        ));
                    }
                    _ => value,
                };
                let code = self.fitted(&value, expr, inner, "the value of the function");
                let code = code.map(|code| each!(code, code => Kind::any(code.map(|value| Variant::of(Variant::OK, value)))));
                Ok(Typed { ty: whole, code })
            }
        }
    }

    // blocks

    pub(super) fn block(&mut self, block: &Block, want: Want<'_>) -> Checked {
        self.in_block(|own| {
            own.statements(
                &block.statements,
                block.result.as_deref(),
                block.span,
                want,
                0,
            )
        })
    }

    fn statements(
        &mut self,
        statements: &[Statement],
        result: Option<&Expr>,
        span: Span,
        want: Want<'_>,
        early: u32,
    ) -> Checked {
        let mut steps = Steps::default();
        for (at, statement) in statements.iter().enumerate() {
            let expr = match statement {
                Statement::Let(binding) => {
                    self.let_step(binding, &mut steps);
                    continue;
                }
                Statement::Do(expr) => expr,
            };
            let rest = &statements[at + 1..];
            match &expr.kind {
                // `return x` as the last step
                ExprKind::Return(_) if rest.is_empty() && result.is_none() && want.ends() => {
                    let value = self.returned(expr, want)?;
                    return Ok(Typed {
                        ty: value.ty,
                        code: steps.before(value.code),
                    });
                }
                // `if done { return x }` and the rest is the other branch
                ExprKind::If {
                    condition,
                    then,
                    otherwise: None,
                } if want.ends() && ends_in_return(then) => {
                    if early >= MOST_EARLY_ENDS {
                        let problem = Diagnostic::new(
                            ErrorCode::TooDeep,
                            expr.span,
                            "the function has too many early ends",
                        );
                        return Err(self
                            .tell(problem.hint("move some of them into a function of their own")));
                    }
                    let condition =
                        self.value_of(condition, &Type::Truth, "the condition of an `if`");
                    let then = self.block(then, want);
                    let rest =
                        self.in_block(|own| own.statements(rest, result, span, want, early + 1));
                    let (then, rest) = (then?, rest?);
                    let code = choose(condition, then.code, rest.code);
                    return Ok(Typed {
                        ty: then.ty,
                        code: steps.before(code),
                    });
                }
                _ => {}
            }
            let step = self.expr(expr, Some(&Type::Nothing));
            let Ok(step) = step else {
                steps.broken = true;
                continue;
            };
            self.unused(expr, &step);
            steps.drop_value(step.code);
        }
        let value = match result {
            Some(
                expr @ Expr {
                    kind: ExprKind::Return(_),
                    ..
                },
            ) if want.ends() => self.returned(expr, want)?,
            Some(expr) => self.end(expr, want)?,
            None => self.no_result(statements, span, want)?,
        };
        Ok(Typed {
            ty: value.ty,
            code: steps.before(value.code),
        })
    }

    /// A block without a value, where that is right
    fn no_result(&mut self, statements: &[Statement], span: Span, want: Want<'_>) -> Checked {
        let nothing = Typed::new(Type::Nothing, Code::constant(()));
        let expected = match want {
            Want::Any | Want::Hint(Type::Nothing) | Want::End(Type::Nothing) => return Ok(nothing),
            Want::EndOfResult(Type::Nothing) => {
                return Ok(Typed::new(
                    Type::Nothing.result(),
                    Code::constant(Variant::of(Variant::OK, ())),
                ));
            }
            Want::Hint(ty) | Want::End(ty) => ty.clone(),
            Want::EndOfResult(ty) => ty.clone().result(),
        };
        let end = Span {
            start: span.end.saturating_sub(1),
            end: span.end,
        };
        let hint = match statements.last() {
            Some(Statement::Let(Binding {
                target: Target::Name(name),
                ..
            })) => format!("write the value in the last line, perhaps `{}`", name.text),
            _ => "write the value in the last line".to_string(),
        };
        Err(self.tell(
            Diagnostic::new(
                ErrorCode::MissingValue,
                end,
                "the block ends without a value",
            )
            .mismatch(expected.to_string(), "nothing")
            .hint(hint),
        ))
    }

    fn returned(&mut self, expr: &Expr, want: Want<'_>) -> Checked {
        match &expr.kind {
            ExprKind::Return(Some(value)) => self.end(value, want),
            _ => self.no_result(&[], expr.span, want),
        }
    }

    /// An expression that is probably of this type. A `dbg` where nothing is wanted gives nothing
    pub(super) fn hinted(&mut self, expr: &Expr, ty: &Type) -> Checked {
        let value = self.expr(expr, Some(ty))?;
        if *ty == Type::Nothing && is_dbg(expr) {
            return self.dropped(expr, value);
        }
        Ok(value)
    }

    /// A step in the place of nothing: `dbg` may stand there, and everything else tells
    fn dropped(&mut self, expr: &Expr, value: Typed) -> Checked {
        if !self.unused(expr, &value) {
            let code = value
                .code
                .map(|code| each!(code, code => Kind::any(code.map(|_| ()))));
            return Ok(Typed {
                ty: Type::Nothing,
                code,
            });
        }
        Err(Told)
    }

    /// Tells about a step whose value nobody takes, if that matters
    fn unused(&mut self, expr: &Expr, value: &Typed) -> bool {
        // a step without code has a problem of its own, which comes first
        if value.code.is_none() {
            return true;
        }
        let ty = &value.ty;
        let printed = is_dbg(expr);
        let problem = match ty {
            Type::Nothing => return false,
            _ if matches!(ty, Type::Result(_)) || printed && ty.holds(MustUse::Failure) => {
                let hint = if printed {
                    "write `?` behind the step in it, as in `dbg(step()?)`, so that the function ends with the fault"
                } else if matches!(self.body.faults, Faults::NotAllowed(..)) {
                    "write `?` behind it, and let the function give a `Result<..>`"
                } else {
                    "write `?` behind it, so that the function ends with the fault"
                };
                Diagnostic::new(
                    ErrorCode::IgnoredFailure,
                    expr.span,
                    "this step can fail, and nobody looks at that",
                )
                .mismatch("a step without a value", ty.to_string())
                .hint(hint)
            }
            _ if printed => return false,
            _ => {
                let hint = if ty.holds(MustUse::Ask) {
                    "a fit goes into `design(.., fits: [..])`, and a requirement into `design(.., requirements: [..])`"
                } else {
                    "nothing changes a value after it is made. Give the new one a name with `let`, or write it in the last line"
                };
                Diagnostic::new(
                    ErrorCode::UnusedValue,
                    expr.span,
                    format!("nobody takes this {ty}"),
                )
                .mismatch("a step without a value", ty.to_string())
                .hint(hint)
            }
        };
        self.tell(problem);
        true
    }

    fn let_step(&mut self, binding: &Binding, steps: &mut Steps) {
        let value = self.binding_value(binding);
        let start = self.body.locals.len();
        self.bind(&binding.target, value, steps, binding.value.span);
        for own in &mut self.body.locals[start..] {
            if own.if_unread == IfUnread::Tell {
                own.if_unread = IfUnread::TellOfLet;
            }
        }
    }

    /// Gives names to a value or to its parts
    fn bind(&mut self, target: &Target, value: Checked, steps: &mut Steps, span: Span) {
        let value = match value {
            Ok(value) => value,
            Err(Told) => {
                steps.broken = true;
                let names = match target {
                    Target::Name(name) => std::slice::from_ref(name),
                    Target::Parts(names, _) => names,
                };
                names.iter().for_each(|name| self.declare_broken(name));
                return;
            }
        };
        match target {
            Target::Name(name) => {
                self.keep(name, value, steps);
            }
            Target::Parts(names, place) => {
                let parts = self.parts_of(&value.ty, names.len(), *place, span);
                let from = self.keep_hidden(value, steps).code();
                match parts {
                    Err(Told) => {
                        steps.broken = true;
                        names.iter().for_each(|name| self.declare_broken(name));
                    }
                    Ok(parts) => {
                        for (name, (ty, part)) in names.iter().zip(parts) {
                            let code = part(from.clone());
                            if !name.is_nothing() {
                                self.keep(name, Typed { ty, code }, steps);
                            }
                        }
                    }
                }
            }
        }
    }

    /// How to take each part out of a point or a tuple
    fn parts_of(
        &mut self,
        ty: &Type,
        count: usize,
        place: Span,
        value: Span,
    ) -> Result<Vec<(Type, Part)>, Told> {
        let types: Vec<Type> = match ty {
            Type::Point2 => vec![Type::LENGTH; 2],
            Type::Point3 => vec![Type::LENGTH; 3],
            Type::Tuple(parts) => parts.to_vec(),
            _ => {
                let problem = Diagnostic::new(
                    ErrorCode::TypeMismatch,
                    value,
                    "only a point or a tuple has parts to name",
                )
                .mismatch("a point or a tuple", ty.to_string());
                return Err(self.tell(
                    problem.hint("give the whole value one name, and take its fields with a dot"),
                ));
            }
        };
        if types.len() != count {
            let problem = Diagnostic::new(
                ErrorCode::TypeMismatch,
                place,
                format!(
                    "the value has {} parts, and there are {count} names",
                    types.len()
                ),
            );
            return Err(self.tell(
                problem
                    .mismatch(format!("{} names", types.len()), count.to_string())
                    .hint("name a part `_` that you do not need"),
            ));
        }
        Ok((0..count)
            .map(|at| (types[at].clone(), part_of(ty, at)))
            .collect())
    }

    // expressions

    /// An expression whose place wants a type, which is only a hint here
    pub(super) fn expr(&mut self, expr: &Expr, want: Option<&Type>) -> Checked {
        let value = self.any_expr(expr, want)?;
        self.in_bounds(&value.ty, expr.span)?;
        Ok(value)
    }

    fn any_expr(&mut self, expr: &Expr, want: Option<&Type>) -> Checked {
        let span = expr.span;
        Ok(match &expr.kind {
            ExprKind::Broken => return Err(Told),
            ExprKind::Real(quantity) => {
                let ty = Type::Quantity(quantity.dimension);
                // the lexer has refused a number that is too large
                let value = Real::finite(quantity.value).ok_or(Told)?;
                Typed::new(ty, Code::constant(value))
            }
            // it has the type that its place asks for, and only the place knows that
            ExprKind::Whole(0) => Typed::new(Type::Zero, Code::constant(())),
            ExprKind::Whole(value) => Typed::new(Type::Whole, Code::constant(*value)),
            ExprKind::Bool(value) => Typed::new(Type::Truth, Code::constant(*value)),
            ExprKind::Text(pieces) => self.text(pieces, span),
            ExprKind::Name(name) => return self.name(name, want),
            ExprKind::Case {
                ty,
                case,
                arguments,
            } => return self.case(ty.as_ref(), case, arguments, want, span),
            ExprKind::Call { name, arguments } => return self.call(name, arguments, want, span),
            ExprKind::Method {
                target,
                name,
                arguments,
            } => return self.method(target, name, arguments, want, span),
            ExprKind::Field { target, name } => return self.field(target, name, span),
            ExprKind::Index { target, index } => return self.index(target, index, span),
            ExprKind::Unary(operator, value) => return self.unary(*operator, value, span),
            ExprKind::Binary {
                operator,
                sign,
                left,
                right,
            } => return self.binary(*operator, *sign, left, right, span),
            ExprKind::Try { value, sign } => return self.question_mark(value, want, *sign),
            ExprKind::If {
                condition,
                then,
                otherwise,
            } => {
                let condition = self.value_of(condition, &Type::Truth, "the condition of an `if`");
                let Some(otherwise) = otherwise else {
                    let then = self.block(then, Want::Hint(&Type::Nothing))?;
                    if then.ty != Type::Nothing {
                        let problem = Diagnostic::new(
                            ErrorCode::MissingValue,
                            span,
                            "an `if` with a value needs an `else`",
                        )
                        .mismatch("an `else` with a value", "nothing");
                        return Err(self.tell(
                            problem.hint(format!("add `else {{ .. }}` with another {}", then.ty)),
                        ));
                    }
                    let nothing = Some(Kind::any(Code::constant(())));
                    return Ok(Typed {
                        ty: Type::Nothing,
                        code: choose(condition, then.code, nothing),
                    });
                };
                let [then, otherwise] =
                    self.branches([Branch::Block(then), Branch::Block(otherwise)], want)?;
                Typed {
                    ty: then.ty.clone(),
                    code: choose(condition, then.code, otherwise.code),
                }
            }
            ExprKind::Match { value, arms } => {
                return self.match_value(value, arms, want.map_or(Want::Any, Want::Hint), span);
            }
            ExprKind::For(step) => return self.for_each(step, want, span),
            ExprKind::Block(block) => return self.block(block, want.map_or(Want::Any, Want::Hint)),
            ExprKind::List(parts) => return self.list(parts, want, span),
            ExprKind::Tuple(parts) => return self.tuple(parts, want, span),
            ExprKind::Return(value) => return self.early_fault(value.as_deref(), want, span),
        })
    }

    /// `return Err(fault)` in the middle of a function, which is the one early end that any place allows
    fn early_fault(&mut self, value: Option<&Expr>, want: Option<&Type>, span: Span) -> Checked {
        let refused = |own: &mut Self| {
            let problem =
                Diagnostic::new(ErrorCode::ForeignSyntax, span, "`return` cannot stand here");
            Err(own.tell(problem.hint("the last line of a function is its value. Before it, `if condition { return value }` ends the function, and so does `ensure(condition, \"reason\")?`")))
        };
        let Some(Expr {
            kind: ExprKind::Call { name, arguments },
            ..
        }) = value
        else {
            return refused(self);
        };
        let (
            [
                Argument {
                    name: None,
                    value: fault,
                },
            ],
            "Err",
            Faults::HandedOn,
        ) = (arguments.as_slice(), &*name.text, &self.body.faults)
        else {
            return refused(self);
        };
        let code = self
            .value_of(fault, &Type::Geometry(KindId::Fault), "`Err`")
            .and_then(Raised::known);
        let Some(want) = want else {
            return refused(self);
        };
        let code = code.map(|fault| {
            of_kind!(want.kind(), K => K::any(Code::new(move |machine: &mut Machine| {
                let fault = fault.run(machine)?;
                Err(fault.into_stop())
            })))
        });
        Ok(Typed {
            ty: want.clone(),
            code,
        })
    }

    fn name(&mut self, name: &Name, want: Option<&Type>) -> Checked {
        if name.is_nothing() {
            let problem = Diagnostic::new(ErrorCode::UnknownName, name.span, "`_` has no value");
            return Err(
                self.tell(problem.hint("`_` throws a value away, give it a name to use it"))
            );
        }
        if let Some(at) = self
            .body
            .locals
            .iter()
            .rposition(|own| own.name == name.text)
        {
            let own = &mut self.body.locals[at];
            own.used = true;
            let (ty, variable) = own.value.clone().ok_or(Told)?;
            return Ok(Typed {
                ty,
                code: Some(variable.code()),
            });
        }
        if let Some((ty, code)) = self.registry.constant_named(&name.text)
            && !self.globals.contains(&name.text)
        {
            return Ok(Typed {
                ty: ty.clone(),
                code: Some(code.clone()),
            });
        }
        if self.globals.contains(&name.text) || &*name.text == "printer" {
            self.reads(&name.text, name.span)?;
        }
        if self.globals.contains(&name.text) {
            let ready = self.global_item(&name.text, name.span, true)?;
            self.needs(ready.calls, &name.text, name.span)?;
            return Ok(Typed {
                ty: ready.ty,
                code: Some(ready.variable.code()),
            });
        }
        match &*name.text {
            "printer" => {
                return Ok(Typed {
                    ty: Type::Geometry(KindId::Printer),
                    code: Some(Kind::any(caller_printer(name.span))),
                });
            }
            "None" => {
                let inner = match want {
                    Some(Type::Option(inner)) => inner,
                    _ => {
                        let problem = Diagnostic::new(
                            ErrorCode::CannotInfer,
                            name.span,
                            "nothing here says what is missing",
                        );
                        return Err(self.tell(
                            problem.hint("write the type: `let depth: Option<Length> = None`"),
                        ));
                    }
                };
                return Ok(Typed::new(
                    inner.as_ref().clone().option(),
                    Code::constant(Variant::none()),
                ));
            }
            _ => {}
        }
        Err(self.unknown_name(name))
    }

    fn unknown_name(&mut self, name: &Name) -> Told {
        let own: &str = &name.text;
        let known: Vec<Rc<str>> = self
            .body
            .locals
            .iter()
            .rev()
            .map(|own| Rc::clone(&own.name))
            .chain(self.globals.names().cloned())
            .filter(|name| &**name != "_")
            .collect();
        let mut known: Vec<&str> = known.iter().map(|name| &**name).collect();
        for constant in self
            .registry
            .constants()
            .map(|(name, ..)| name)
            .chain(["printer"])
        {
            known.push(constant);
        }
        let found = nearest(own, known).map(str::to_string);
        let is_function =
            self.functions.contains(&name.text) || self.registry.named(own).next().is_some();
        let hint = match own {
            _ if is_function => format!("`{own}` is a function: write `{own}(..)`"),
            "pi" | "PI" => {
                "angles need no pi: write `180deg`, or `angle.radians()` for a plain number"
                    .to_string()
            }
            "up" | "Up" | "UP" => "write `Z`".to_string(),
            "down" | "Down" | "DOWN" => "write `-Z`".to_string(),
            "null" | "nil" | "none" | "undefined" => "write `None`".to_string(),
            "True" | "False" => format!("write `{}`", own.to_lowercase()),
            "self" | "this" => "name the value as a parameter".to_string(),
            _ => match found {
                Some(found) => format!("write `{found}`"),
                None => format!(
                    "give it a value with `let {own} = ..`, or let the caller choose with `input {own}: Length = ..`"
                ),
            },
        };
        self.tell(
            Diagnostic::new(
                ErrorCode::UnknownName,
                name.span,
                format!("there is no `{own}`"),
            )
            .hint(hint),
        )
    }

    fn question_mark(&mut self, value: &Expr, want: Option<&Type>, sign: Span) -> Checked {
        let hint = want.map(|want| want.clone().result());
        let result = self.expr(value, hint.as_ref())?;
        let Type::Result(inner) = &result.ty else {
            if let Type::Option(_) = result.ty {
                let problem = Diagnostic::new(
                    ErrorCode::BadQuestionMark,
                    sign,
                    "`?` hands on a fault, and a missing value is none",
                )
                .mismatch("Result<..>", result.ty.to_string());
                return Err(self.tell(problem.hint(
                    "write `.ok_or(\"why it has to be there\")?`, take another value with `.or(..)`, or look at both cases with `match`",
                )));
            }
            let problem = Diagnostic::new(ErrorCode::BadQuestionMark, sign, "this cannot fail")
                .mismatch("Result<..>", result.ty.to_string());
            self.tell(problem.hint("leave `?` out"));
            return Ok(result);
        };
        let ty = (**inner).clone();
        if let Faults::NotAllowed(name, place) = &self.body.faults {
            let problem = Diagnostic::new(
                ErrorCode::BadQuestionMark,
                sign,
                format!("`{name}` cannot hand on a fault"),
            )
            .note(*place, "it gives a plain value");
            let given = self.slice(*place).to_string();
            self.tell(problem.hint(format!("let it give `Result<{given}>`")));
            return Ok(Typed::told(ty));
        }
        Ok(handed_on(&result, &ty))
    }

    fn index(&mut self, target: &Expr, index: &Expr, span: Span) -> Checked {
        let list = self.value(target);
        let index = self
            .value_of(index, &Type::Whole, "the place in a list")
            .and_then(i64::known);
        let list = list?;
        let Type::List(element) = &list.ty else {
            let problem = Diagnostic::new(
                ErrorCode::TypeMismatch,
                target.span,
                "only a list has places",
            )
            .mismatch("List<..>", list.ty.to_string());
            let usual = "a point has `.x`, `.y` and `.z`, and a record its fields";
            return Err(self.tell(problem.hint(listed_hint(&list.ty).unwrap_or(usual))));
        };
        let element = (**element).clone();
        let code = list.code.clone().zip(index).and_then(|(list, index)| {
            of_element!(element_kind(&element), K => {
                let list = <Elements<K>>::known(list)?;
                Some(from_element(&element, K::any(Code::new(move |machine: &mut Machine| {
                    let (list, at) = (list.run(machine)?, index.run(machine)?);
                    match usize::try_from(at).ok().and_then(|at| list.get(at)) {
                        Some(value) => Ok(value.clone()),
                        None => halt(Diagnostic::new(ErrorCode::BadIndex, span, format!("the list has {} elements, and there is none at {at}", list.len()))
                            .mismatch(if list.is_empty() { "a list with elements".to_string() } else { format!("a place from 0 to {}", list.len() - 1) }, at.to_string())
                            .hint("places count from 0. Go over all elements with `for x in list { .. }`")),
                    }
                }))))
            })
        });
        Ok(Typed { ty: element, code })
    }

    fn list(&mut self, parts: &[Expr], want: Option<&Type>, span: Span) -> Checked {
        let wanted = element_wanted(want);
        if parts.is_empty() {
            let Some(element) = wanted else {
                let problem = Diagnostic::new(
                    ErrorCode::CannotInfer,
                    span,
                    "nothing here says what the list holds",
                );
                return Err(
                    self.tell(problem.hint("write the type: `let holes: List<Solid> = []`"))
                );
            };
            let code = of_element!(element_kind(element), K => Kind::any(Code::<Elements<K>>::constant(Elements::none())));
            return Ok(Typed {
                ty: element.clone().list(),
                code: Some(code),
            });
        }
        let branches: Vec<Branch<'_>> = parts.iter().map(Branch::Value).collect();
        let values = parts;
        let parts = self.branch_values(&branches, wanted, "every element of the list")?;
        if let Some(wanted) = wanted {
            // the element is the better place for this than the whole list
            let mut told = None;
            for (part, expr) in parts.iter().zip(values) {
                if matches!(&part.ty, Type::Result(inner) if self.stands_for(inner, wanted))
                    && !matches!(wanted, Type::Result(_))
                {
                    told = Some(self.mismatch(expr, &part.ty, wanted, "every element of the list"));
                }
            }
            if let Some(told) = told {
                return Err(told);
            }
        }
        let element = parts[0].ty.clone();
        if element == Type::Nothing {
            return Err(self.tell(Diagnostic::new(
                ErrorCode::MissingValue,
                span,
                "a list needs values",
            )));
        }
        let codes: Option<Vec<AnyCode>> = parts
            .into_iter()
            .map(|part| Some(to_element(&element, part.code?)))
            .collect();
        let code = codes.and_then(|codes| {
            of_element!(element_kind(&element), K => {
                let codes: Vec<Code<K>> = codes.into_iter().map(K::known).collect::<Option<_>>()?;
                Some(Kind::any(Code::<Elements<K>>::new(move |machine| {
                    let mut all = GrowingList::default();
                    for code in &codes {
                        let value = code.run(machine)?;
                        all.push(machine, value, span)?;
                    }
                    Ok(all.done())
                })))
            })
        });
        Ok(Typed {
            ty: element.list(),
            code,
        })
    }

    fn tuple(&mut self, parts: &[Expr], want: Option<&Type>, span: Span) -> Checked {
        // what the place takes once the value is there: a point for a place that may be empty, or for a move
        let plain = match want {
            Some(Type::Option(inner)) => Some(&**inner),
            other => other,
        };
        let stands_for =
            |own: &Self, point: &Type| plain.is_some_and(|ty| own.stands_for(point, ty));
        let is_point_wanted = match parts.len() {
            2 => stands_for(self, &Type::Point2),
            3 => stands_for(self, &Type::Point3),
            _ => false,
        };
        if is_point_wanted {
            let codes: Vec<Option<AnyCode>> = parts
                .iter()
                .map(|part| self.value_of(part, &Type::LENGTH, "a part of a point"))
                .collect();
            return Ok(point(codes));
        }
        let wanted: Vec<Type> = match plain {
            Some(Type::Tuple(types)) if parts.len() == types.len() => types.to_vec(),
            _ => Vec::new(),
        };
        let values: Vec<Checked> = parts
            .iter()
            .enumerate()
            .map(|(at, part)| self.expr(part, wanted.get(at)))
            .collect();
        let values: Vec<Typed> = values.into_iter().collect::<Result<_, _>>()?;
        if values.is_empty() {
            return Ok(Typed::new(Type::Nothing, Code::constant(())));
        }
        // zeros beside a length are lengths too
        let is_point = matches!(parts.len(), 2 | 3)
            && wanted.is_empty()
            && values.iter().any(|value| value.ty == Type::LENGTH)
            && values
                .iter()
                .all(|value| self.stands_for(&value.ty, &Type::LENGTH));
        if is_point {
            let lengths = values
                .iter()
                .zip(parts)
                .map(|(value, part)| self.fitted(value, part, &Type::LENGTH, "a part of a point"))
                .collect();
            return Ok(point(lengths));
        }
        // a point that lacks a unit is likelier than a tuple of a length and a number
        if matches!(parts.len(), 2 | 3)
            && wanted.is_empty()
            && values.iter().any(|value| value.ty == Type::LENGTH)
            && values.iter().all(|value| {
                value.ty.dimension().is_some_and(|own| own.is_none()) || value.ty == Type::LENGTH
            })
        {
            let types: Vec<String> = values.iter().map(|value| value.ty.to_string()).collect();
            let types = types.join(", ");
            let hint = format!(
                "write `1mm`, or another unit, for a point. A number beside a length needs its type written: `let both: ({types}) = ..`"
            );
            let mut told = Told;
            for (value, part) in values.iter().zip(parts) {
                if !self.stands_for(&value.ty, &Type::LENGTH) {
                    let problem = Diagnostic::new(
                        ErrorCode::MissingUnit,
                        part.span,
                        format!(
                            "a part of a point is a Length, and this is {}",
                            article(&value.ty)
                        ),
                    );
                    let problem = problem.mismatch("Length", value.ty.to_string());
                    told = self.tell(problem.hint(hint.clone()));
                }
            }
            return Err(told);
        }
        let mut widened = Vec::new();
        for (at, (value, part)) in values.into_iter().zip(parts).enumerate() {
            widened.push(match wanted.get(at) {
                Some(ty) => Typed {
                    code: self.fitted(&value, part, ty, "a part of the tuple"),
                    ty: ty.clone(),
                },
                None => value,
            });
        }
        let _ = span;
        let ty = Type::Tuple(widened.iter().map(|value| value.ty.clone()).collect());
        let fields = widened
            .into_iter()
            .map(|value| Some((value.ty, value.code?)));
        let code = fields.collect::<Option<_>>().and_then(record);
        Ok(Typed {
            ty,
            code: code.map(Kind::any),
        })
    }

    // branches

    pub(super) fn branches<const N: usize>(
        &mut self,
        branches: [Branch<'_>; N],
        want: Option<&Type>,
    ) -> Result<[Typed; N], Told> {
        let values = self.branch_values(&branches, want, "every branch")?;
        values.try_into().map_err(|_| Told)
    }

    /// Values of which a run takes one, or which lie in one list, brought to one type
    pub(super) fn branch_values(
        &mut self,
        branches: &[Branch<'_>],
        want: Option<&Type>,
        place: &str,
    ) -> Result<Vec<Typed>, Told> {
        // those that say nothing about their type wait for the others
        let mut values: Vec<Option<Checked>> = branches.iter().map(|_| None).collect();
        let mut ty: Option<Type> = want.cloned();
        for waiting in [false, true] {
            for (value, branch) in values.iter_mut().zip(branches) {
                if value.is_some() || !waiting && want.is_none() && branch.is_vague() {
                    continue;
                }
                let checked = self.branch(branch, ty.as_ref());
                // a bare zero says nothing about the others
                if let (Ok(own), true) = (&checked, ty.is_none()) {
                    ty = Some(own.ty.clone()).filter(|ty| !ty.is_open());
                }
                *value = Some(checked);
            }
            let known = values.iter().flatten().flatten().next();
            ty = ty.or(known.map(|own| own.ty.clone()));
        }
        let values: Vec<Typed> = values.into_iter().flatten().collect::<Result<_, _>>()?;
        self.fit_branches(values, branches, want, place)
    }

    /// Brings values to the type that all of them can stand for
    pub(super) fn fit_branches(
        &mut self,
        values: Vec<Typed>,
        branches: &[Branch<'_>],
        want: Option<&Type>,
        place: &str,
    ) -> Result<Vec<Typed>, Told> {
        let joined = self.joined(&values, branches, want);
        let mut fitted = Vec::new();
        for (value, branch) in values.iter().zip(branches) {
            let code = match branch.last() {
                Some(last) => self.fitted(value, last, &joined, place),
                None if value.ty == joined => value.code.clone(),
                None => {
                    let problem = Diagnostic::new(
                        ErrorCode::MissingValue,
                        branch.span(),
                        format!("{place} needs a value, and this one ends without"),
                    )
                    .mismatch(joined.to_string(), value.ty.to_string());
                    return Err(self.tell(problem.hint("write the value in its last line")));
                }
            };
            fitted.push(Typed {
                ty: joined.clone(),
                code,
            });
        }
        Ok(fitted)
    }

    /// The type that all values can stand for. The first one decides if there is none
    fn joined(&self, values: &[Typed], branches: &[Branch<'_>], want: Option<&Type>) -> Type {
        let fits_all = |ty: &Type| {
            values.iter().zip(branches).all(|(value, branch)| {
                value.ty == *ty || branch.last().is_some() && self.stands_for(&value.ty, ty)
            })
        };
        let own = values.iter().map(|value| &value.ty);
        want.into_iter()
            .chain(own)
            .find(|ty| fits_all(ty))
            .or(values.first().map(|value| &value.ty))
            .cloned()
            .unwrap_or(Type::Nothing)
    }

    fn branch(&mut self, branch: &Branch<'_>, want: Option<&Type>) -> Checked {
        match branch {
            Branch::Value(expr) => match want {
                Some(ty) => self.hinted(expr, ty),
                None => self.expr(expr, None),
            },
            Branch::Block(block) => self.block(block, want.map_or(Want::Any, Want::Hint)),
        }
    }

    // loops

    fn for_each(&mut self, step: &For, want: Option<&Type>, span: Span) -> Checked {
        let end = match (&step.guard, &step.source) {
            (Some(guard), _) => guard.span,
            (None, Series::Range { to, .. }) => to.span,
            (None, Series::List(list)) => list.span,
        };
        let own = Loop {
            start: self.body.locals.len(),
            head: span.to(end),
            has_state: step.state.is_some(),
        };
        self.looped(step, own, want, span)
    }

    fn looped(&mut self, step: &For, whole: Loop, want: Option<&Type>, span: Span) -> Checked {
        self.in_block(|own| {
            let mut around = Steps::default();
            let (element, rounds) = match own.source(&step.source, &mut around) {
                Ok(Over { element, round, count }) => (Ok(element), Some((round, count))),
                Err(Told) => (Err(Told), None),
            };
            let state = step.state.as_ref().map(|(name, start)| own.state(name, start, want, &mut around));
            // what stands before the rounds runs once, and a name in there is not one of each round
            own.body.loops.push(whole);
            let each_round = own.in_block(|own| {
                let mut inner = Steps::default();
                let place = match &step.target {
                    Target::Name(name) => name.span,
                    Target::Parts(_, span) => *span,
                };
                own.bind(&step.target, element, &mut inner, place);
                let guard = step.guard.as_ref().map(|guard| own.value_of(guard, &Type::Truth, "the condition of a loop").and_then(bool::known));
                inner.broken |= matches!(guard, Some(None));
                let body = match &state {
                    Some(Ok((ty, _))) => own.next_state(step, ty),
                    Some(Err(Told)) => own.block(&step.body, Want::Any).and(Err(Told)),
                    None => own.listed(step, want),
                };
                body.map(|body| (body, inner, guard.flatten()))
            });
            own.body.loops.pop();
            let (body, inner, guard) = each_round?;
            let rounds = rounds.filter(|_| !inner.broken).map(|(round, count)| Rounds { round, count, inner, guard, span });
            let (ty, code) = match state {
                Some(state) => {
                    let (ty, variable) = state?;
                    let code = rounds.zip(body.code).map(|(rounds, body)| each!(body, body => Kind::any(rounds.hand_on(variable, body))));
                    (ty, code)
                }
                None if body.ty == Type::Nothing => {
                    let code = rounds.zip(body.code::<()>()).map(|(rounds, body)| Kind::any(rounds.run_all(body)));
                    (Type::Nothing, code)
                }
                None => {
                    let code = rounds.zip(body.code).and_then(|(rounds, code)| {
                        let code = to_element(&body.ty, code);
                        of_element!(element_kind(&body.ty), K => {
                            let code = K::known(code)?;
                            Some(Kind::any(rounds.collect(code)))
                        })
                    });
                    (body.ty.list(), code)
                }
            };
            Ok(Typed { ty, code: around.before(code) })
        })
    }

    /// What a loop goes over
    fn source(&mut self, source: &Series, around: &mut Steps) -> Result<Over, Told> {
        match source {
            Series::Range { from, to, with_end } => {
                let mut end = |expr: &Expr, what: &str| {
                    let value = Typed {
                        ty: Type::Whole,
                        code: self.value_of(expr, &Type::Whole, what),
                    };
                    self.keep_hidden(value, around)
                };
                let start = end(from, "the start of a range");
                let end = end(to, "the end of a range");
                let round = self.round();
                let element = Code::new(move |machine: &mut Machine| {
                    Ok(start.read::<i64>(machine)? + round.read::<i64>(machine)?)
                });
                let more = i64::from(*with_end);
                let count = Code::new(move |machine: &mut Machine| {
                    Ok(end.read::<i64>(machine)? - start.read::<i64>(machine)? + more)
                });
                Ok(Over {
                    element: Typed::new(Type::Whole, element),
                    round,
                    count,
                })
            }
            Series::List(list) => {
                let value = self.value(list)?;
                let Type::List(element) = &value.ty else {
                    let problem = Diagnostic::new(
                        ErrorCode::TypeMismatch,
                        list.span,
                        "a loop goes over a range or a list",
                    )
                    .mismatch("a list, or a range such as 0..10", value.ty.to_string());
                    let hint = if value.ty == Type::Whole {
                        format!("write `0..{}`", self.slice(list.span))
                    } else if let Some(known) = listed_hint(&value.ty) {
                        known.to_string()
                    } else {
                        "put the values in a list: `[a, b]`".to_string()
                    };
                    return Err(self.tell(problem.hint(hint)));
                };
                let element = (**element).clone();
                Ok(self.over_list(value, &element, around))
            }
        }
    }

    /// Goes over a list with elements of a type
    pub(super) fn over_list(&mut self, list: Typed, element: &Type, around: &mut Steps) -> Over {
        let list = self.keep_hidden(list, around);
        let round = self.round();
        let (code, count) = of_element!(element_kind(element), K => (
            K::any(Code::new(move |machine: &mut Machine| {
                let at = round.read::<i64>(machine)? as usize;
                list.read::<Elements<K>>(machine)?.get(at).cloned().map_or_else(misplaced, Ok)
            })),
            Code::new(move |machine: &mut Machine| Ok(list.read::<Elements<K>>(machine)?.len() as i64)),
        ));
        Over {
            element: Typed {
                ty: element.clone(),
                code: Some(from_element(element, code)),
            },
            round,
            count,
        }
    }

    /// Where a loop writes the number of its round
    fn round(&mut self) -> Variable {
        Variable::Local(self.body.places.next(KindId::Whole))
    }

    /// The value that goes from round to round, before the first one
    fn state(
        &mut self,
        name: &Name,
        start: &Expr,
        want: Option<&Type>,
        around: &mut Steps,
    ) -> Result<(Type, Variable), Told> {
        let hint = want.filter(|want| **want != Type::Nothing && !want.is_open());
        let value = self.expr(start, hint);
        let value = value.map(|value| {
            hint.and_then(|hint| self.turned(&value, hint, start.span))
                .unwrap_or_else(|| self.closed(value, start.span))
        });
        match value {
            Ok(value) => {
                let ty = value.ty.clone();
                Ok((ty, self.keep(name, value, around)))
            }
            Err(told) => {
                self.declare_broken(name);
                Err(told)
            }
        }
    }

    /// One round of a loop that hands a value on
    fn next_state(&mut self, step: &For, ty: &Type) -> Checked {
        let body = self.block(&step.body, Want::Hint(ty))?;
        let last = step.body.result.as_deref();
        if let (Some((_, start)), Type::Whole, Some(last)) = (&step.state, ty, last)
            && body.ty == Type::NUMBER
        {
            let problem = Diagnostic::new(
                ErrorCode::TypeMismatch,
                last.span,
                "a round starts with a whole number, and hands on one with a fraction",
            )
            .mismatch("Int", "Number")
            .note(start.span, "the start");
            let hint = format!("start with `{}.0`", self.slice(start.span));
            return Err(self.tell(problem.hint(hint)));
        }
        if let (Some((_, start)), Type::Geometry(KindId::Loop), Some(last)) =
            (&step.state, ty, last)
            && body.ty == Type::Geometry(KindId::Drawing)
        {
            let problem = Diagnostic::new(
                ErrorCode::TypeMismatch,
                last.span,
                "a round starts with a Loop, and hands on a Drawing",
            )
            .mismatch("Loop", "Drawing")
            .note(start.span, "the start");
            let hint = format!("start with `{}.drawing()`", self.slice(start.span));
            return Err(self.tell(problem.hint(hint)));
        }
        let code = match last {
            Some(last) => self.fitted(&body, last, ty, "the value that a round hands on"),
            None => body.code,
        };
        Ok(Typed {
            ty: ty.clone(),
            code,
        })
    }

    /// One round of a loop that gives a list
    fn listed(&mut self, step: &For, want: Option<&Type>) -> Checked {
        let Some(wanted) = element_wanted(want) else {
            // a loop in the place of a step makes no list
            let steps = want.filter(|want| **want == Type::Nothing);
            return self.block(&step.body, steps.map_or(Want::Any, Want::Hint));
        };
        let body = self.block(&step.body, Want::Hint(wanted))?;
        let wider = step
            .body
            .result
            .as_deref()
            .and_then(|last| self.turned(&body, wanted, last.span));
        Ok(wider.unwrap_or(body))
    }
}

fn is_dbg(expr: &Expr) -> bool {
    matches!(&expr.kind, ExprKind::Call { name, .. } | ExprKind::Method { name, .. } if &*name.text == "dbg")
}

/// What a list should hold, also where the list may be left out or the step may fail
fn element_wanted(want: Option<&Type>) -> Option<&Type> {
    match want? {
        Type::List(element) => Some(element),
        Type::Option(inner) | Type::Result(inner) => element_wanted(Some(inner)),
        _ => None,
    }
}

/// What a loop goes over: the element of the running round, where the number of that lies, and how many there are
pub(super) struct Over {
    pub element: Typed,
    pub round: Variable,
    pub count: Code<i64>,
}

/// The rounds of a loop
pub(super) struct Rounds {
    pub round: Variable,
    pub count: Code<i64>,
    pub inner: Steps,
    pub guard: Option<Code<bool>>,
    pub span: Span,
}

impl Rounds {
    /// Runs a step in every round that the guard lets through
    fn each<K: Kind>(
        &self,
        machine: &mut Machine,
        body: &Code<K>,
        mut take: impl FnMut(&mut Machine, K) -> Flow<()>,
    ) -> Flow<()> {
        let count = self.count.run(machine)?;
        for round in 0..count {
            machine.step(self.span)?;
            self.round.write(machine, round)?;
            let value = self.inner.around(machine, |machine| {
                let runs = match &self.guard {
                    Some(guard) => guard.run(machine)?,
                    None => true,
                };
                runs.then(|| body.run(machine)).transpose()
            })?;
            if let Some(value) = value {
                take(machine, value)?;
            }
        }
        Ok(())
    }

    /// The value of the last round, or the start without one
    fn hand_on<K: Kind>(self, state: Variable, body: Code<K>) -> Code<K> {
        Code::new(move |machine| {
            self.each(machine, &body, |machine, value| state.write(machine, value))?;
            state.read(machine)
        })
    }

    /// The values of all rounds
    pub(super) fn collect<K: Element>(self, body: Code<K>) -> Code<Elements<K>>
    where
        Elements<K>: Kind,
    {
        Code::new(move |machine| {
            let mut all = GrowingList::default();
            let span = self.span;
            self.each(machine, &body, |machine, value| {
                all.push(machine, value, span)
            })?;
            Ok(all.done())
        })
    }

    /// Only what the rounds do
    fn run_all(self, body: Code<()>) -> Code<()> {
        Code::new(move |machine| self.each(machine, &body, |_, ()| Ok(())))
    }
}

/// One of several values that have to go together
pub(super) enum Branch<'s> {
    /// An element of a list or an arm
    Value(&'s Expr),
    /// A branch of an `if`
    Block(&'s Block),
}

impl<'s> Branch<'s> {
    /// The expression that decides the type
    fn last(&self) -> Option<&'s Expr> {
        let mut expr = match self {
            Self::Value(expr) => expr,
            Self::Block(block) => block.result.as_deref()?,
        };
        while let ExprKind::Block(block) = &expr.kind {
            expr = block.result.as_deref()?;
        }
        Some(expr)
    }

    fn span(&self) -> Span {
        match self {
            Self::Value(expr) => expr.span,
            Self::Block(block) => block.span,
        }
    }

    /// Whether the value needs others to know its type
    pub(super) fn is_vague(&self) -> bool {
        self.last().is_some_and(|last| match &last.kind {
            ExprKind::Match { arms, .. } => {
                arms.iter().all(|arm| Self::Value(&arm.value).is_vague())
            }
            ExprKind::If {
                then,
                otherwise: Some(otherwise),
                ..
            } => [then, otherwise]
                .map(Self::Block)
                .iter()
                .all(Self::is_vague),
            ExprKind::Name(name) => &*name.text == "None",
            ExprKind::Call { name, .. } => &*name.text == "Err",
            ExprKind::List(parts) => parts.is_empty(),
            ExprKind::Return(_) | ExprKind::Case { ty: None, .. } => true,
            _ => false,
        })
    }
}

fn ends_in_return(block: &Block) -> bool {
    let last = match (&block.result, block.statements.last()) {
        (Some(result), _) => result,
        (None, Some(Statement::Do(last))) => last,
        _ => return false,
    };
    matches!(last.kind, ExprKind::Return(_))
}

/// One of two values
fn choose(
    condition: Option<AnyCode>,
    then: Option<AnyCode>,
    otherwise: Option<AnyCode>,
) -> Option<AnyCode> {
    let condition = bool::known(condition?)?;
    let otherwise = otherwise?;
    each!(then?, then => {
        let otherwise = same_kind(&then, otherwise)?;
        Some(Kind::any(Code::new(move |machine| if condition.run(machine)? { then.run(machine) } else { otherwise.run(machine) })))
    })
}

/// A code of the kind that another one has
pub(super) fn same_kind<K: Kind>(_: &Code<K>, other: AnyCode) -> Option<Code<K>> {
    K::known(other)
}

/// The value of a `Result`, whose fault ends the function
fn handed_on(result: &Typed, ty: &Type) -> Typed {
    let code = result.code::<Variant>().map(|code| {
        of_kind!(ty.kind(), K => K::any(Code::new(move |machine: &mut Machine| {
            let value = code.run(machine)?;
            if value.tag == Variant::ERR {
                return Err(value.only::<Raised>()?.into_stop());
            }
            value.only::<K>()
        })))
    });
    Typed {
        ty: ty.clone(),
        code,
    }
}

/// Reads one part of a point or a tuple
type Part = Box<dyn Fn(AnyCode) -> Option<AnyCode>>;

fn part_of(ty: &Type, at: usize) -> Part {
    match ty {
        Type::Point2 => Box::new(move |code| {
            Some(Kind::any(
                <[Real; 2]>::known(code)?.map(move |point| point[at]),
            ))
        }),
        Type::Point3 => Box::new(move |code| {
            Some(Kind::any(
                <[Real; 3]>::known(code)?.map(move |point| point[at]),
            ))
        }),
        Type::Tuple(parts) => {
            let place = Place::of_field(parts.iter(), at);
            Box::new(move |code| Some(place?.of_record(RecordValue::known(code)?)))
        }
        _ => Box::new(|_| None),
    }
}

/// Two or three lengths as a point
pub(super) fn point(parts: Vec<Option<AnyCode>>) -> Typed {
    let ty = if parts.len() == 2 {
        Type::Point2
    } else {
        Type::Point3
    };
    let codes: Option<Vec<Code<Real>>> = parts.into_iter().map(|part| Real::known(part?)).collect();
    let code = codes.and_then(|codes| match <[Code<Real>; 2]>::try_from(codes) {
        Ok([x, y]) => Some(Kind::any(Code::new(move |machine| {
            Ok([x.run(machine)?, y.run(machine)?])
        }))),
        Err(codes) => {
            let [x, y, z] = <[Code<Real>; 3]>::try_from(codes).ok()?;
            Some(Kind::any(Code::new(move |machine| {
                Ok([x.run(machine)?, y.run(machine)?, z.run(machine)?])
            })))
        }
    });
    Typed { ty, code }
}

/// The kind that holds an element of a list. A list in a list lies in a record of its own
pub(super) fn element_kind(element: &Type) -> KindId {
    let kind = element.kind();
    if kind.is_list() { KindId::Record } else { kind }
}

/// Puts a value into the form that a list holds
pub(super) fn to_element(element: &Type, code: AnyCode) -> AnyCode {
    if !element.kind().is_list() {
        return code;
    }
    each!(code, code => Kind::any(code.map(alone)))
}

/// Takes a value out of the form that a list holds
pub(super) fn from_element(element: &Type, code: AnyCode) -> AnyCode {
    match code {
        AnyCode::Record(record) if element.kind().is_list() => {
            Place::only(element.kind()).of_record(record)
        }
        code => code,
    }
}
