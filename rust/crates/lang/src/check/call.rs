//! Calls: which function is meant, and which value goes to which parameter

use std::collections::BTreeSet;
use std::rc::Rc;

use feruscad_units::UNITS;

use super::choose::Values;
use super::core::Rest;
use super::fit::{listed_hint, solid_hint};
use super::show::debugged;
use super::{Checked, Checker, Local, Signature, Told, Typed, article, core};
use crate::asks::given_up;
use crate::diagnostic::{Code as ErrorCode, Diagnostic};
use crate::host::{Function, Parameter};
use crate::kinds::{
    AnyCode, Banks, Code, Kind, KindId, Record as RecordValue, Text, Variant, each, of_kind,
};
use crate::machine::{Cause, Flow, Machine, Raised, Real, Stop, Wanted};
use crate::nearest::nearest;
use crate::place::{Place, Places, Store, record};
use crate::source::Span;
use crate::syntax::{Argument, Block, Expr, ExprKind, Name, Pattern, PatternKind};
use crate::types::{Choice, Record, Type};

/// The value before the dot of a call
pub(super) struct Receiver<'s> {
    pub value: Typed,
    pub expr: &'s Expr,
    /// Its name, if a call without a dot gives it one
    pub name: Option<&'s Name>,
}

impl Checker<'_> {
    pub(super) fn call(
        &mut self,
        name: &Name,
        arguments: &[Argument],
        want: Option<&Type>,
        span: Span,
    ) -> Checked {
        match &*name.text {
            "Some" | "Ok" | "Err" => return self.wrap(name, arguments, want, span),
            "dbg" => return self.printed(None, name, arguments, want, span),
            _ => {}
        }
        if let Some(function) = self.model_function(&name.text) {
            return self.call_model(name, &function, None, arguments, span);
        }
        // a closure is refused where it is made, so its calls have nothing to add
        let told = |own: &&mut Local| own.name == name.text && own.value.is_none();
        if let Some(own) = self.body.locals.iter_mut().rev().find(told) {
            own.used = true;
            self.check_loose(arguments);
            return Err(Told);
        }
        if self.types.contains(&name.text) {
            let ty = self.model_type(&name.text, name.span)?;
            return match &ty {
                Type::Struct(record) => self.make_record(record, ty.clone(), arguments, span),
                Type::Refined(own) => {
                    let parameter = Parameter {
                        name: "value".into(),
                        ty: own.base.clone(),
                        name_needed: false,
                    };
                    let code = self
                        .arguments(
                            &own.name,
                            &[parameter],
                            None,
                            Values::new(arguments),
                            span,
                            None,
                        )
                        .and_then(|mut codes| own.checked(codes.pop()?, span));
                    Ok(Typed { ty, code })
                }
                _ => {
                    self.check_loose(arguments);
                    let problem = Diagnostic::new(
                        ErrorCode::UnknownCall,
                        name.span,
                        format!("`{}` is an enum, and its cases make the values", name.text),
                    );
                    Err(self.tell(problem.hint(format!("write `.{}`", self.first_case(&ty)))))
                }
            };
        }
        let candidates: Vec<Function> = self.registry.named(&name.text).cloned().collect();
        let of_core = core::find(&name.text);
        if let (None, [only]) = (of_core, candidates.as_slice()) {
            return self.call_host(only, None, Values::new(arguments), span);
        }
        if let (Some(own), []) = (of_core, candidates.as_slice()) {
            let values = self.in_order(own, 0, arguments, span)?;
            let Some((first, rest)) = values.split_first() else {
                return Err(self.unknown_call(name, None));
            };
            let value = match self.expr(first, None) {
                Ok(value) => value,
                Err(told) => {
                    rest.iter().for_each(|value| _ = self.value(value));
                    return Err(told);
                }
            };
            let receiver = Receiver {
                value,
                expr: first,
                name: None,
            };
            return match self.call_core(own, &receiver, Rest::Ordered(rest), span) {
                Some(value) => value,
                None => Err(self.wrong_receiver(&receiver, name, &candidates)),
            };
        }
        if !candidates.is_empty() {
            return self.call_one_of(name, &candidates, arguments, span);
        }
        self.check_loose(arguments);
        Err(self.unknown_call(name, None))
    }

    /// Checks values that no parameter takes, for problems of their own. A name alone may be one that only the wrong call knows
    pub(super) fn check_loose(&mut self, arguments: &[Argument]) {
        for argument in arguments {
            match &argument.value.kind {
                ExprKind::Name(_) => {}
                // the right call would say which enum is meant
                ExprKind::Case {
                    ty: None,
                    arguments,
                    ..
                } => self.check_loose(arguments),
                _ => {
                    let _ = self.value(&argument.value);
                }
            }
        }
    }

    /// What gives a value of a type, for those who look for its constructor
    fn how_to_make(&self, name: &str) -> String {
        const MOST_NAMES: usize = 4;
        if let Some(item) = self.types.get(name)
            && matches!(item.syntax, Some(crate::syntax::Item::Refined(_)))
        {
            return format!("write `{name}(value)` to check its condition");
        }
        let Some(ty) = self.registry.type_named(name) else {
            return format!(
                "write its value: `{name} {{ field: value }}` for a struct, `{name}.Case` for an enum"
            );
        };
        let mut names: Vec<&str> = Vec::new();
        for own in self.registry.functions() {
            let gives = own.result == ty || own.result == ty.clone().result();
            let from_itself = own
                .parameters
                .first()
                .is_some_and(|first| first.ty == ty || first.ty == ty.clone().list());
            if gives && !from_itself && !names.contains(&own.name) {
                names.push(own.name);
            }
        }
        if names.is_empty() {
            return format!("`feruscad calls {name}` lists what works with one");
        }
        let more = if names.len() > MOST_NAMES {
            format!(". `feruscad calls {name}` lists more")
        } else {
            String::new()
        };
        let names: Vec<String> = names
            .iter()
            .take(MOST_NAMES)
            .map(|name| format!("`{name}(..)`"))
            .collect();
        format!("these make one: {}{more}", names.join(", "))
    }

    pub(super) fn method(
        &mut self,
        target: &Expr,
        name: &Name,
        arguments: &[Argument],
        want: Option<&Type>,
        span: Span,
    ) -> Checked {
        if let ExprKind::Name(ty) = &target.kind
            && ty.text.starts_with(char::is_uppercase)
            && self.is_type(&ty.text)
        {
            self.check_loose(arguments);
            let owner = &ty.text;
            let makes =
                ["new", "start", "make", "create", "of", "from", "default"].contains(&&*name.text);
            let hint = if makes {
                self.how_to_make(owner)
            } else if self.registry.named(&name.text).next().is_some()
                || self.functions.contains(&name.text)
            {
                format!("write `{}(..)`", name.text)
            } else {
                match self.nearest_call(&name.text, None) {
                    Some(near) => format!("write `{near}(..)`"),
                    None => self.how_to_make(owner),
                }
            };
            return Err(self.tell(
                Diagnostic::new(
                    ErrorCode::ForeignSyntax,
                    ty.span,
                    "a function has no type before it",
                )
                .hint(hint),
            ));
        }
        let value = match self.expr(target, None) {
            Ok(value) => value,
            Err(told) => {
                self.check_loose(arguments);
                return Err(told);
            }
        };
        let receiver = Receiver {
            value,
            expr: target,
            name: None,
        };
        if &*name.text == "dbg" {
            return self.printed(Some(receiver), name, arguments, want, span);
        }
        self.call_on(receiver, name, arguments, span)
    }

    fn is_type(&self, name: &str) -> bool {
        self.types.contains(name)
            || Type::plain_names().any(|own| own == name)
            || self.registry.type_named(name).is_some()
    }

    /// A call whose first value is known
    pub(super) fn call_on(
        &mut self,
        receiver: Receiver<'_>,
        name: &Name,
        arguments: &[Argument],
        span: Span,
    ) -> Checked {
        if let Some(function) = self.model_function(&name.text) {
            return self.call_model(name, &function, Some(receiver), arguments, span);
        }
        let candidates: Vec<Function> = self.registry.named(&name.text).cloned().collect();
        let fits = |own: &Self, function: &Function| match function.parameters.first() {
            Some(first) => own.stands_for(&receiver.value.ty, &first.ty),
            None => false,
        };
        let ty = receiver.value.ty.base().closed();
        let exact = candidates
            .iter()
            .find(|function| matches!(function.parameters.first(), Some(first) if first.ty == ty));
        if let Some(function) =
            exact.or_else(|| candidates.iter().find(|function| fits(self, function)))
        {
            return self.call_host(function, Some(receiver), Values::new(arguments), span);
        }
        // a list of faces takes no conditions on faces, and `flat` is one of them besides what it is for lists of lists
        let is_described = !matches!(&ty, Type::List(inner) if matches!(**inner, Type::List(_)))
            && described(&ty, &works_on(&candidates), &name.text).is_some();
        if let Some(own) = core::find(&name.text).filter(|_| !is_described)
            && let Some(result) = self.call_core(own, &receiver, Rest::Written(arguments), span)
        {
            return result;
        }
        self.check_loose(arguments);
        Err(self.wrong_receiver(&receiver, name, &candidates))
    }

    /// Tells that a function of this name does not work on the value before the dot
    pub(super) fn wrong_receiver(
        &mut self,
        receiver: &Receiver<'_>,
        name: &Name,
        candidates: &[Function],
    ) -> Told {
        if let Type::Result(inner) = &receiver.value.ty {
            let known = candidates.iter().any(|function| {
                let first = function.parameters.first();
                first.is_some_and(|first| self.stands_for(inner, &first.ty))
            });
            if known
                || core::names_for(inner).any(|own| own == &*name.text)
                || matches!(&**inner, Type::Struct(_) | Type::Point2 | Type::Point3)
                || candidates.is_empty() && core::find(&name.text).is_none()
            {
                let written = self.slice(receiver.expr.span).to_string();
                let hint = if written.len() < 40 && !written.contains('\n') {
                    format!("write `{written}?`")
                } else {
                    format!("write `?` before `.{}`", name.text)
                };
                let problem = Diagnostic::new(
                    ErrorCode::IgnoredFailure,
                    receiver.expr.span,
                    "this step can fail, so it has no value yet",
                )
                .mismatch(inner.to_string(), receiver.value.ty.to_string());
                return self.tell(problem.hint(hint));
            }
        }
        // the name exists for another type, so the value before the dot is what is wrong
        let takes = works_on(candidates);
        let open_path = receiver.value.ty == Type::Geometry(KindId::Path);
        let verified = receiver.value.ty == Type::Geometry(KindId::Verified);
        let drawing = Type::Geometry(KindId::Drawing);
        let expected = if open_path && takes.contains(&drawing) {
            Some(&drawing)
        } else {
            takes
                .first()
                .filter(|_| takes.len() == 1 && (open_path || verified))
        };
        if let Some(expected) = expected {
            let found = receiver.value.ty.clone();
            return self.mismatch(
                receiver.expr,
                &found,
                expected,
                &format!("the value that `{}` works on", name.text),
            );
        }
        // a list has its own calls for what lists have elsewhere, such as a length
        let of_list =
            matches!(receiver.value.ty, Type::List(_)) && list_habit(&name.text).is_some();
        if !takes.is_empty() && !verified && !of_list {
            let known = takes
                .iter()
                .map(Type::to_string)
                .collect::<Vec<_>>()
                .join(" or ");
            let expected = match &takes[..] {
                [_] => known,
                _ => format!("one of {known}"),
            };
            let problem = Diagnostic::new(
                ErrorCode::TypeMismatch,
                receiver.expr.span,
                format!(
                    "`{}` does not work on {}",
                    name.text,
                    article(&receiver.value.ty)
                ),
            );
            let found = receiver.value.ty.to_string();
            let hint = kept_together(&receiver.value.ty, &name.text)
                .or_else(|| other_shape(&receiver.value.ty, &takes, &name.text))
                .map(String::from)
                .or_else(|| described(&receiver.value.ty, &takes, &name.text))
                .or_else(|| habit(&name.text).map(String::from))
                .unwrap_or_else(|| {
                    let there = match &receiver.value.ty {
                        Type::Option(inner) => format!("it may be missing. Write `.ok_or(\"why it has to be there\")?` or `.or(other)` first, and `feruscad calls {inner}`"),
                        _ => format!("`feruscad calls {found}`"),
                    };
                    format!("{there} lists what works on it")
                });
            return self.tell(problem.mismatch(expected, found).hint(hint));
        }
        if verified {
            let problem = Diagnostic::new(
                ErrorCode::VerifiedDesign,
                name.span,
                "a verified design does not change, so that its report stays true",
            );
            return self.tell(
                problem
                    .mismatch("Design", "Verified")
                    .hint("change the parts, and make a new `design(..)` from them"),
            );
        }
        self.unknown_call(name, Some(&receiver.value.ty))
    }

    pub(super) fn field(&mut self, target: &Expr, name: &Name, span: Span) -> Checked {
        let value = self.value(target)?;
        let at = |fields: &[(Rc<str>, Type)]| fields.iter().position(|(own, _)| *own == name.text);
        let known: Vec<String> = match &value.ty {
            Type::Struct(record) => {
                if let Some(at) = at(&record.fields) {
                    self.looks_into(&value.ty, 0, [at]);
                    let place = Place::of_field(record.fields.iter().map(|(_, ty)| ty), at);
                    let whole = value.code::<RecordValue>();
                    return Ok(Typed {
                        ty: record.fields[at].1.clone(),
                        code: place
                            .zip(whole)
                            .map(|(place, whole)| place.of_record(whole)),
                    });
                }
                record
                    .fields
                    .iter()
                    .map(|(name, _)| name.to_string())
                    .collect()
            }
            Type::Point2 | Type::Point3 => {
                let names = if value.ty == Type::Point2 {
                    vec!["x", "y"]
                } else {
                    vec!["x", "y", "z"]
                };
                if let Some(at) = names.iter().position(|own| *own == &*name.text) {
                    let code = match value.ty {
                        Type::Point2 => value
                            .code::<[Real; 2]>()
                            .map(|code| Kind::any(code.map(move |point| point[at]))),
                        _ => value
                            .code::<[Real; 3]>()
                            .map(|code| Kind::any(code.map(move |point| point[at]))),
                    };
                    return Ok(Typed {
                        ty: Type::LENGTH,
                        code,
                    });
                }
                names.into_iter().map(String::from).collect()
            }
            _ => Vec::new(),
        };
        // a call that takes nothing more reads like a field
        let calls = self.calls_on(&value.ty);
        let is_call =
            self.functions.contains(&name.text) || calls.iter().any(|own| *own == *name.text);
        if is_call || known.is_empty() {
            return self.call_on(
                Receiver {
                    value,
                    expr: target,
                    name: None,
                },
                name,
                &[],
                span,
            );
        }
        let near = nearest(
            &name.text,
            known
                .iter()
                .map(String::as_str)
                .chain(calls.iter().map(String::as_str)),
        );
        let hint = match near {
            Some(near) => format!("write `.{near}`"),
            None => format!("it has {}", known.join(", ")),
        };
        Err(self.tell(
            Diagnostic::new(
                ErrorCode::UnknownField,
                name.span,
                format!("{} has no `{}`", article(&value.ty), name.text),
            )
            .hint(hint),
        ))
    }

    /// The names of all calls that work on a type
    fn calls_on(&self, ty: &Type) -> Vec<String> {
        let own = self.registry.functions().iter().filter(|function| {
            let first = function.parameters.first();
            first.is_some_and(|first| {
                first.ty == *ty || self.registry.widen(ty, &first.ty).is_some()
            })
        });
        own.map(|function| function.name.to_string())
            .chain(core::names_for(ty).map(String::from))
            .collect()
    }

    fn nearest_call(&self, name: &str, ty: Option<&Type>) -> Option<String> {
        let own: Vec<String> = match ty {
            Some(ty) => self.calls_on(ty),
            None => self
                .registry
                .functions()
                .iter()
                .map(|function| function.name.to_string())
                .chain(self.functions.names().map(|name| name.to_string()))
                .collect(),
        };
        nearest(name, own.iter().map(String::as_str)).map(String::from)
    }

    fn unknown_call(&mut self, name: &Name, ty: Option<&Type>) -> Told {
        let own: &str = &name.text;
        let is_field = matches!(ty, Some(Type::Struct(record)) if record.fields.iter().any(|(field, _)| **field == *own));
        let of_list = matches!(ty, Some(Type::List(_))).then(|| list_habit(own));
        let known = of_list
            .flatten()
            .or_else(|| kept_together(ty?, own))
            .or_else(|| habit(own))
            .map(String::from);
        let hint = match known.or_else(|| unit_habit(own, ty)) {
            Some(known) => known,
            None if is_field => format!("`{own}` is a field: leave out the brackets"),
            None => match self.nearest_call(own, ty) {
                Some(near) => format!("write `{near}`"),
                None => match ty {
                    Some(ty) => format!("`feruscad calls {ty}` lists what works on it"),
                    None => format!(
                        "`feruscad calls` lists all, and `feruscad calls {own}` searches them"
                    ),
                },
            },
        };
        let message = match ty {
            Some(ty) => format!("nothing named `{own}` works on {}", article(ty)),
            None => format!("there is no function `{own}`"),
        };
        self.tell(Diagnostic::new(ErrorCode::UnknownCall, name.span, message).hint(hint))
    }

    // the kinds of calls

    fn model_function(&mut self, name: &Rc<str>) -> Option<Rc<str>> {
        self.functions.contains(name).then(|| Rc::clone(name))
    }

    fn call_model(
        &mut self,
        name: &Name,
        function: &Rc<str>,
        receiver: Option<Receiver<'_>>,
        arguments: &[Argument],
        span: Span,
    ) -> Checked {
        let signature = match self.signature(function) {
            Ok(signature) => signature,
            Err(told) => {
                self.check_loose(arguments);
                return Err(told);
            }
        };
        if let Some(problem) = self.hides(name, &signature, receiver.as_ref(), arguments) {
            self.check_loose(arguments);
            return Err(self.tell(problem));
        }
        let codes = self.arguments(
            &name.text,
            &signature.parameters,
            receiver,
            Values::new(arguments),
            span,
            None,
        );
        self.call_with(function, &signature, codes, name.span, span)
    }

    /// The problem of a call that was meant for one of the language, where the model has a function with the same name
    fn hides(
        &self,
        name: &Name,
        signature: &Signature,
        receiver: Option<&Receiver<'_>>,
        arguments: &[Argument],
    ) -> Option<Diagnostic> {
        let mut hidden = self.registry.named(&name.text);
        let has = |parameters: &[Parameter], written: &Name| {
            parameters.iter().any(|own| own.name == written.text)
        };
        let problem = match receiver {
            Some(receiver) => {
                let found = &receiver.value.ty;
                let takes = |parameters: &[Parameter]| {
                    let first = parameters.first();
                    first.is_some_and(|first| self.stands_for(found, &first.ty))
                };
                let of_core = core::find(&name.text).is_some_and(|own| own.takes(found));
                let is_hidden = of_core || hidden.any(|own| takes(&own.parameters));
                if !is_hidden || takes(&signature.parameters) {
                    return None;
                }
                let expected = match signature.parameters.first() {
                    Some(first) => first.ty.to_string(),
                    None => "nothing".into(),
                };
                let text = format!(
                    "`{}` is a function of this model, and it does not work on {}",
                    name.text,
                    article(found)
                );
                Diagnostic::new(ErrorCode::TypeMismatch, receiver.expr.span, text)
                    .mismatch(expected, found.to_string())
            }
            None => {
                let names = || arguments.iter().filter_map(|own| own.name.as_ref());
                let odd = names().find(|own| !has(&signature.parameters, own))?;
                if !hidden.any(|own| names().all(|written| has(&own.parameters, written))) {
                    return None;
                }
                let text = format!(
                    "`{}` is a function of this model, and it has no `{}`",
                    name.text, odd.text
                );
                Diagnostic::new(ErrorCode::UnknownArgument, odd.span, text)
            }
        };
        let place = self.functions.get(&name.text)?.syntax.name.span;
        let hint = format!(
            "for the `{}` of the language, give the function of the model another name",
            name.text
        );
        let note = "the function of the model, which hides the other one";
        Some(problem.hint(hint).note(place, note))
    }

    /// A call of a function of the model whose values are ready
    pub(super) fn call_function(
        &mut self,
        function: &Rc<str>,
        signature: &Signature,
        codes: Vec<AnyCode>,
        span: Span,
    ) -> Checked {
        self.call_with(function, signature, Some(codes), span, span)
    }

    fn call_with(
        &mut self,
        function: &Rc<str>,
        signature: &Signature,
        codes: Option<Vec<AnyCode>>,
        place: Span,
        span: Span,
    ) -> Checked {
        let ty = signature.result.clone();
        let Ok(ready) = self.function_ready(function, place) else {
            return Ok(Typed::told(ty));
        };
        self.needs(ready.calls, function, place)?;
        if let Some(what) = &ready.outside {
            self.reads(what, place)?;
        }
        let Some((body, codes)) = ready.code.zip(codes) else {
            return Ok(Typed::told(ty));
        };
        let places = ready.parameters.iter().zip(codes);
        let stores: Option<Vec<Store>> = places.map(|(place, code)| place.store(code)).collect();
        let Some(values) = stores else {
            return Ok(Typed::told(ty));
        };
        let call = Call {
            values,
            frame: ready.frame,
            span,
        };
        let name = Rc::clone(function);
        // where `build` fails, the run ends, and whoever repairs the model wants to hear of all failures at once
        let has_caller = &**function != "build";
        let wanted = match &ty {
            Type::Result(inner) => Some(Wanted::of(inner)),
            _ => None,
        };
        let code = match (body, wanted) {
            (AnyCode::Variant(body), Some(wanted)) => {
                Kind::any(Code::<Variant>::new(move |machine| {
                    // a fault of an argument belongs to the caller, so it is not caught here
                    let frame = call.frame(machine)?;
                    let since = machine.marks();
                    let raised = match machine.within(frame, |machine| body.run(machine)) {
                        Ok(value) if value.tag == Variant::ERR => value.only::<Raised>()?,
                        Err(stop) => match *stop {
                            Stop::Fail(raised) => raised,
                            halted @ Stop::Halt(_) => return Err(Box::new(halted)),
                        },
                        value => return value,
                    };
                    if has_caller {
                        machine.forget(since, &raised);
                    }
                    // the `?` inside answered for it only up to here
                    raised
                        .through(&name, span)
                        .into_value(wanted, machine, span)
                }))
            }
            (body, _) => each!(body, body => Kind::any(Code::new(move |machine| {
                let frame = call.frame(machine)?;
                machine.within(frame, |machine| body.run(machine))
            }))),
        };
        Ok(Typed {
            ty,
            code: Some(code),
        })
    }

    /// Calls the function of the SDK that takes values of just these types, for a sign that means it
    pub(super) fn call_for_sign(&mut self, name: &str, values: Vec<Typed>, span: Span) -> Checked {
        let function = self
            .registry
            .named(name)
            .find(|function| {
                let takes = function.parameters.iter().map(|own| &own.ty);
                takes.eq(values.iter().map(|own| &own.ty))
            })
            .cloned();
        let Some(function) = function else {
            return Err(Told);
        };
        let codes: Option<Vec<AnyCode>> = values.into_iter().map(|own| own.code).collect();
        let code = codes.and_then(|codes| (function.make)(codes, span));
        Ok(Typed {
            ty: function.result,
            code,
        })
    }

    pub(super) fn call_host(
        &mut self,
        function: &Function,
        receiver: Option<Receiver<'_>>,
        values: Values<'_>,
        span: Span,
    ) -> Checked {
        let codes = self.arguments(
            function.name,
            &function.parameters,
            receiver,
            values,
            span,
            Some(function),
        );
        if function.takes_printer {
            self.reads(&"printer".into(), span)?;
        }
        let code = codes.and_then(|codes| (function.make)(codes, span));
        Ok(Typed {
            ty: function.result.clone(),
            code,
        })
    }

    fn make_record(
        &mut self,
        record: &Rc<Record>,
        ty: Type,
        arguments: &[Argument],
        span: Span,
    ) -> Checked {
        let parameters: Vec<Parameter> = record
            .fields
            .iter()
            .map(|(name, ty)| Parameter {
                name: Rc::clone(name),
                ty: ty.clone(),
                name_needed: false,
            })
            .collect();
        let codes = self.arguments(
            &record.name,
            &parameters,
            None,
            Values::new(arguments),
            span,
            None,
        );
        let code = codes
            .and_then(|codes| fields_code(&parameters, codes))
            .map(Kind::any);
        Ok(Typed { ty, code })
    }

    /// `.Case(..)`, whose enum is written before the dot or follows from its place
    pub(super) fn case(
        &mut self,
        named: Option<&Name>,
        case: &Name,
        arguments: &[Argument],
        want: Option<&Type>,
        span: Span,
    ) -> Checked {
        let ty = match named {
            Some(name) => {
                let ty = self.plain_type(name, &[]);
                if ty.is_err() {
                    self.check_loose(arguments);
                }
                ty?
            }
            None => {
                let mut wanted = want;
                while let Some(Type::Option(inner) | Type::Result(inner)) = wanted {
                    wanted = Some(inner);
                }
                match wanted.filter(|ty| self.has_case(ty, &case.text)).cloned() {
                    Some(ty) => ty,
                    None => self.only_type_with(case, wanted)?,
                }
            }
        };
        if let Type::Enum(choice) = &ty {
            let choice: &Rc<Choice> = choice;
            let Some(tag) = choice.cases.iter().position(|own| own.name == case.text) else {
                self.check_loose(arguments);
                return Err(self.unknown_case(case, &ty));
            };
            let fields = Rc::clone(&choice.cases[tag]);
            let parameters: Vec<Parameter> = fields
                .fields
                .iter()
                .map(|(name, ty)| Parameter {
                    name: Rc::clone(name),
                    ty: ty.clone(),
                    name_needed: false,
                })
                .collect();
            let codes = self.arguments(
                &case.text,
                &parameters,
                None,
                Values::new(arguments),
                span,
                None,
            );
            let code = codes.and_then(|codes| fields_code(&parameters, codes));
            let code =
                code.map(|fields| Kind::any(fields.map(move |fields| Variant { tag, fields })));
            return Ok(Typed { ty, code });
        }
        let own = self
            .registry
            .cases_of(&ty)
            .find(|own| *own.name == *case.text)
            .cloned();
        match own {
            Some(own) => self.call_host(&own, None, Values::new(arguments), span),
            None => {
                self.check_loose(arguments);
                Err(self.unknown_case(case, &ty))
            }
        }
    }

    fn has_case(&self, ty: &Type, case: &str) -> bool {
        self.case_names(ty).iter().any(|own| own == case)
    }

    fn case_names(&self, ty: &Type) -> Vec<String> {
        match ty {
            Type::Enum(choice) => choice
                .cases
                .iter()
                .map(|case| case.name.to_string())
                .collect(),
            _ => self
                .registry
                .cases_of(ty)
                .map(|case| case.name.to_string())
                .collect(),
        }
    }

    fn first_case(&self, ty: &Type) -> String {
        self.case_names(ty)
            .into_iter()
            .next()
            .unwrap_or_else(|| "Case".into())
    }

    /// The type of a case that nothing else tells: the only one that has it
    fn only_type_with(&mut self, case: &Name, want: Option<&Type>) -> Result<Type, Told> {
        if let Some(want) = want.filter(|want| !self.case_names(want).is_empty()) {
            let want = want.clone();
            return Err(self.unknown_case(case, &want));
        }
        let names: Vec<Rc<str>> = self.types.names().cloned().collect();
        let own: Vec<Type> = names
            .iter()
            .filter_map(|name| self.model_type(name, case.span).ok())
            .collect();
        let mut all: Vec<Type> = own
            .into_iter()
            .chain(self.registry.types())
            .filter(|ty| self.has_case(ty, &case.text))
            .collect();
        all.dedup();
        // what the SDK only answers is likely not what a model means, unless nothing else has the case
        let is_answer =
            |ty: &Type| self.registry.types().any(|own| own == *ty) && !self.registry.takes(ty);
        if !all.iter().all(is_answer) {
            all.retain(|ty| !is_answer(ty));
        }
        match all.as_slice() {
            [only] => Ok(only.clone()),
            [] => Err(self.tell(
                Diagnostic::new(
                    ErrorCode::UnknownCase,
                    case.span,
                    format!("no enum has a case `{}`", case.text),
                )
                .hint("declare it: `enum Side { Left, Right }`"),
            )),
            more => {
                let hint = more
                    .iter()
                    .map(|ty| format!("`{ty}.{}`", case.text))
                    .collect::<Vec<_>>()
                    .join(" or ");
                Err(self.tell(
                    Diagnostic::new(
                        ErrorCode::CannotInfer,
                        case.span,
                        format!("more than one enum has a case `{}`", case.text),
                    )
                    .hint(format!("write {hint}")),
                ))
            }
        }
    }

    fn unknown_case(&mut self, case: &Name, ty: &Type) -> Told {
        let names = self.case_names(ty);
        let hint = match nearest(&case.text, names.iter().map(String::as_str)) {
            Some(near) => format!("write `.{near}`"),
            None if names.is_empty() => format!("{} has no cases", article(ty)),
            None => format!("the cases are {}", names.join(", ")),
        };
        self.tell(
            Diagnostic::new(
                ErrorCode::UnknownCase,
                case.span,
                format!("{ty} has no case `{}`", case.text),
            )
            .hint(hint),
        )
    }

    /// `Some(x)`, `Ok(x)` and `Err(fault)`
    fn wrap(
        &mut self,
        name: &Name,
        arguments: &[Argument],
        want: Option<&Type>,
        span: Span,
    ) -> Checked {
        let nothing = Expr::new(ExprKind::Tuple(Vec::new()), span);
        self.only_value(name, arguments)?;
        let value = match arguments {
            [Argument { value, .. }] => value,
            [] if &*name.text == "Ok" => &nothing,
            _ => {
                self.check_loose(arguments);
                let problem = Diagnostic::new(
                    ErrorCode::MissingArgument,
                    span,
                    format!("`{}` holds one value", name.text),
                );
                return Err(self.tell(
                    problem
                        .mismatch("1", arguments.len().to_string())
                        .hint(format!("write `{}(value)`", name.text)),
                ));
            }
        };
        let inner = match (want, &*name.text) {
            (Some(Type::Option(inner)), "Some") | (Some(Type::Result(inner)), "Ok" | "Err") => {
                Some((**inner).clone())
            }
            _ => None,
        };
        if &*name.text == "Err" {
            let code = self
                .value_of(value, &Type::Geometry(KindId::Fault), "`Err`")
                .and_then(Raised::known);
            let Some(inner) = inner else {
                let problem = Diagnostic::new(
                    ErrorCode::CannotInfer,
                    span,
                    "nothing here says what this would be without the fault",
                );
                return Err(self.tell(problem.hint("write the type: `let size: Result<Length> = Err(..)`. At the end of a function its result says so")));
            };
            let wanted = Wanted::of(&inner);
            return Ok(Typed {
                ty: inner.result(),
                code: code.map(|code| {
                    Kind::any(Code::<Variant>::new(move |machine| {
                        code.run(machine)?.into_value(wanted, machine, span)
                    }))
                }),
            });
        }
        let checked = self.expr(value, inner.as_ref())?;
        let checked = match inner {
            Some(inner) => Typed {
                code: self.fitted(&checked, value, &inner, &format!("`{}`", name.text)),
                ty: inner,
            },
            None => checked,
        };
        let (tag, ty) = if &*name.text == "Some" {
            (Variant::SOME, checked.ty.option())
        } else {
            (Variant::OK, checked.ty.result())
        };
        let code = checked.code.map(
            |code| each!(code, code => Kind::any(code.map(move |value| Variant::of(tag, value)))),
        );
        Ok(Typed { ty, code })
    }

    /// Refuses a wrong name for the one value of `Some`, `Ok`, `Err` and `dbg`
    fn only_value(&mut self, name: &Name, arguments: &[Argument]) -> Result<(), Told> {
        let before = self.problems.len();
        let signature = format!("{}(value)", name.text);
        self.named_places(&name.text, &["value"], &signature, arguments, &mut [true]);
        if self.has_error_since(before) {
            self.check_loose(arguments);
            return Err(Told);
        }
        Ok(())
    }

    /// `dbg(value)` prints a value and gives it back
    fn printed(
        &mut self,
        receiver: Option<Receiver<'_>>,
        name: &Name,
        arguments: &[Argument],
        want: Option<&Type>,
        span: Span,
    ) -> Checked {
        self.only_value(name, arguments)?;
        let want = want.filter(|want| **want != Type::Nothing);
        // where a value may be missing, the place wraps one that is there, outside of the `dbg`
        let plain = want.map(|mut want| {
            while let Type::Option(inner) = want {
                want = inner;
            }
            want
        });
        let (value, place) = match (receiver, arguments) {
            (Some(receiver), []) => (receiver.value, receiver.expr.span),
            (None, [Argument { value, .. }]) => {
                let is_plain = plain.is_some_and(|plain| !self.may_be_missing(value, plain));
                let want = if is_plain { plain } else { want };
                (self.expr(value, want)?, value.span)
            }
            _ => {
                self.check_loose(arguments);
                return Err(self.tell(
                    Diagnostic::new(
                        ErrorCode::MissingArgument,
                        name.span,
                        "`dbg` takes one value",
                    )
                    .hint("write `dbg(value)`"),
                ));
            }
        };
        // a bare zero prints as what it stands for, as it does where a branch gave it
        let wanted = match value.ty {
            Type::Option(_) => want,
            _ => plain,
        };
        let value = wanted
            .filter(|_| value.ty.is_open())
            .and_then(|want| self.turned(&value, want, place))
            .unwrap_or(value);
        let written = self.slice(place).to_string();
        let code = value.code.map(|code| {
            of_kind!(value.ty.kind(), K => {
                let code = K::known(code);
                let ty = value.ty.clone();
                K::any(Code::new(move |machine: &mut Machine| {
                    // the kind is the one of the type, so there is a code
                    let Some(code) = &code else { return crate::machine::halt(Diagnostic::new(ErrorCode::Geometry, span, "nothing to print")) };
                    let value = code.run(machine)?;
                    machine.print(debugged(&written, &ty, &value)?, span)?;
                    Ok(value)
                }))
            })
        });
        Ok(Typed { ty: value.ty, code })
    }

    // which value goes where

    /// The codes of all parameters in their order, or none after a problem
    fn arguments(
        &mut self,
        function: &str,
        parameters: &[Parameter],
        receiver: Option<Receiver<'_>>,
        values: Values<'_>,
        span: Span,
        host: Option<&Function>,
    ) -> Option<Vec<AnyCode>> {
        let Values {
            written: arguments,
            mut seen,
        } = values;
        let before = self.problems.len();
        if let (Some(receiver), []) = (&receiver, parameters) {
            let problem = Diagnostic::new(
                ErrorCode::UnknownArgument,
                receiver.expr.span,
                format!("`{function}` takes no value, and this one stands before it"),
            );
            self.tell(
                problem
                    .mismatch("nothing", receiver.value.ty.to_string())
                    .hint(format!("write `{function}()` alone")),
            );
        }
        let mut codes: Vec<Option<Option<AnyCode>>> = vec![None; parameters.len()];
        if let Some(receiver) = &receiver
            && let Some(first) = parameters.first()
        {
            codes[0] = Some(self.fitted(
                &receiver.value,
                receiver.expr,
                &first.ty,
                &format!("the value that `{function}` works on"),
            ));
        }
        // written names first, so that the rest knows what is still open
        let mut open: Vec<bool> = codes.iter().map(Option::is_none).collect();
        let names: Vec<&str> = parameters.iter().map(|own| &*own.name).collect();
        let signature = parameters
            .iter()
            .map(|own| format!("{}: {}", own.name, own.ty))
            .collect::<Vec<_>>()
            .join(", ");
        let mut places = self.named_places(function, &names, &signature, arguments, &mut open);
        // a variable that is named like a parameter
        let mut elsewhere: Vec<(usize, usize)> = Vec::new();
        for (index, (place, argument)) in places.iter_mut().zip(arguments).enumerate() {
            if let (None, None, ExprKind::Name(name)) =
                (&argument.name, &place, &argument.value.kind)
                && let Some(at) = parameters.iter().position(|own| own.name == name.text)
                && open[at]
                && self.fits_name(name, &parameters[at].ty)
            {
                open[at] = false;
                *place = Some(at);
                // the value before the dot is the first one
                if at != index + usize::from(receiver.is_some()) {
                    elsewhere.push((index, at));
                }
            }
        }
        // a reader may take one of these for the value at its place, as `7` in `div(7, count)`
        let by_name: Vec<usize> = elsewhere.iter().map(|(_, at)| *at).collect();
        let mut unclear: Vec<(usize, Vec<usize>)> = Vec::new();
        // whether the first value went by its place alone. Another one that this parameter could take may be meant for it
        let mut by_place = false;
        // what a value without a name could be meant for: all that no name took, also where an earlier value lies already. So each
        // value has one place whatever the order of the others is, or the call is refused
        let nameless: Vec<usize> = (0..parameters.len()).filter(|own| open[*own]).collect();
        // the problem of a value is told, and nobody knows where it goes
        let mut told = false;
        for (at, argument) in arguments.iter().enumerate() {
            let named = argument.name.is_some();
            let seen = seen[at].take();
            let (place, seen) = match places[at] {
                Some(place) => (place, seen),
                None if named => {
                    self.check_alone(seen, &argument.value);
                    continue;
                }
                None => {
                    // the first value of a call without one before the dot needs no name
                    let is_first = at == 0 && receiver.is_none() && open.first() == Some(&true);
                    let left: Vec<usize> = (0..parameters.len()).filter(|own| open[*own]).collect();
                    // the next one of a call whose values go in order, and those that always take their names, which the value may
                    // be meant for where the next one cannot take it
                    let mut in_order = None;
                    let only = match left.as_slice() {
                        _ if is_first => Some(0),
                        [] => {
                            self.check_alone(seen, &argument.value);
                            let problem = Diagnostic::new(
                                ErrorCode::UnknownArgument,
                                argument.value.span,
                                match (parameters.len(), &receiver) {
                                    (1, Some(_)) => format!(
                                        "`{function}` takes nothing besides the value before the dot"
                                    ),
                                    (1, None) => format!(
                                        "`{function}` takes one value, and this is one more"
                                    ),
                                    (count, _) => format!(
                                        "`{function}` takes {count} values, and this is one more"
                                    ),
                                },
                            );
                            let names = parameters
                                .iter()
                                .map(|own| format!("{}: {}", own.name, own.ty))
                                .collect::<Vec<_>>()
                                .join(", ");
                            self.tell(
                                problem
                                    .mismatch(names, "one more value")
                                    .hint("leave it out"),
                            );
                            continue;
                        }
                        [next, ..] if host.is_some_and(|host| host.in_order) => {
                            let is_plain = |at: &&usize| !parameters[**at].name_needed;
                            let place = *left.iter().find(is_plain).unwrap_or(next);
                            let mut could = left.clone();
                            could.retain(|at| *at == place || parameters[*at].name_needed);
                            let only = (could.len() == 1).then_some(place);
                            in_order = Some(could);
                            only
                        }
                        // the call has no other parameter without a name
                        [only] if nameless.len() == 1 => Some(*only),
                        _ => None,
                    };
                    match only {
                        Some(only) if by_name.is_empty() => {
                            by_place |= is_first;
                            (only, seen)
                        }
                        _ => {
                            let own = in_order.or(only.map(|only| vec![only]));
                            let (nameless, left) = match own {
                                Some(own) => (own.clone(), own),
                                None => (nameless.clone(), left),
                            };
                            let taken = self.by_type(
                                (&argument.value, seen),
                                parameters,
                                &nameless,
                                &by_name,
                                &left,
                            );
                            match taken {
                                ByType::One(place, value) => {
                                    by_place |= is_first;
                                    open[place] = false;
                                    let parameter = &parameters[place];
                                    if self.needs_name(parameter, argument) {
                                        unclear.push((at, vec![place]));
                                    }
                                    codes[place] = Some(self.given(
                                        value,
                                        &argument.value,
                                        &parameter.ty,
                                        &format!("`{}` of `{function}`", parameter.name),
                                    ));
                                    continue;
                                }
                                ByType::Several(all) => {
                                    unclear.push((at, all));
                                    continue;
                                }
                                ByType::Told => {
                                    told = true;
                                    continue;
                                }
                            }
                        }
                    }
                }
            };
            open[place] = false;
            let parameter = &parameters[place];
            if !named && self.needs_name(parameter, argument) {
                unclear.push((at, vec![place]));
            }
            codes[place] = Some(self.given(
                seen,
                &argument.value,
                &parameter.ty,
                &format!("`{}` of `{function}`", parameter.name),
            ));
        }
        // where a value could be meant for the parameter of such a variable, both need their names
        for &(index, at) in &elsewhere {
            if let Some((_, all)) = unclear.iter().find(|(_, all)| all.contains(&at)) {
                let all = all.clone();
                unclear.push((index, all));
                open[at] = true;
            }
        }
        unclear.sort_by_key(|(index, _)| *index);
        let meant_for_first = unclear.iter().find(|(_, all)| by_place && all.contains(&0));
        if let Some((_, all)) = meant_for_first
            && !unclear.iter().any(|(at, _)| *at == 0)
        {
            // the value that lies there needs its name as well
            unclear.insert(0, (0, all.clone()));
            open[0] = true;
        }
        if !unclear.is_empty() {
            let _ = self.unnamed(function, &names, arguments, &unclear, &open, &elsewhere);
        } else if !told && !self.has_error_since(before) {
            self.missing(function, parameters, &open, span, host);
        }
        if told || self.has_error_since(before) {
            return None;
        }
        let filled = codes
            .into_iter()
            .zip(parameters)
            .map(|(code, parameter)| match code {
                // a field or a parameter that begins with `_` takes a value that nobody has to use
                Some(code) => code.map(|code| given_up(&parameter.name, &parameter.ty, code, span)),
                // only an `Option` may still be open here
                None => matches!(parameter.ty, Type::Option(_))
                    .then(|| Kind::any(Code::constant(Variant::none()))),
            });
        filled.collect()
    }

    /// The code of a value for a parameter, which the choice of the call may have checked already
    fn given(
        &mut self,
        seen: Option<Typed>,
        value: &Expr,
        ty: &Type,
        place: &str,
    ) -> Option<AnyCode> {
        match seen {
            Some(seen) => self.fitted(&seen, value, ty, place),
            None => self.value_of(value, ty, place),
        }
    }

    /// Checks a value that no parameter takes, for problems of its own
    fn check_alone(&mut self, seen: Option<Typed>, value: &Expr) {
        if seen.is_none() {
            let _ = self.value(value);
        }
    }

    /// The parameters that written names say. Tells about names that no parameter has, or that come twice
    pub(super) fn named_places(
        &mut self,
        function: &str,
        names: &[&str],
        signature: &str,
        arguments: &[Argument],
        open: &mut [bool],
    ) -> Vec<Option<usize>> {
        let mut places = vec![None; arguments.len()];
        for (place, argument) in places.iter_mut().zip(arguments) {
            let Some(name) = &argument.name else { continue };
            match names.iter().position(|own| *own == &*name.text) {
                Some(at) if open[at] => {
                    open[at] = false;
                    *place = Some(at);
                }
                Some(_) => {
                    let problem = Diagnostic::new(
                        ErrorCode::DuplicateArgument,
                        name.span,
                        format!("`{}` has a value already", name.text),
                    );
                    self.tell(problem.hint("leave one of them out"));
                }
                None => self.unknown_argument(function, names, signature, name, open),
            }
        }
        places
    }

    pub(super) fn has_error_since(&self, before: usize) -> bool {
        self.problems[before..].iter().any(Diagnostic::is_error)
    }

    /// Whether a variable can go to a parameter that is named like it, without saying anything if not
    pub(super) fn fits_name(&mut self, name: &Name, ty: &Type) -> bool {
        let own = self
            .body
            .locals
            .iter()
            .rev()
            .find(|own| own.name == name.text)
            .map(|own| own.value.as_ref().map(|(ty, _)| ty.clone()));
        let own = match own {
            Some(own) => own,
            None if self.globals.contains(&name.text) => self
                .global_item(&name.text, name.span, true)
                .ok()
                .map(|ready| ready.ty),
            None => return false,
        };
        // a variable with a problem says nothing more
        let Some(own) = own else { return true };
        self.stands_for(&own, ty)
    }

    /// Whether a reader could take a value for another one without its name
    fn needs_name(&self, parameter: &Parameter, argument: &Argument) -> bool {
        let same =
            matches!(&argument.value.kind, ExprKind::Name(name) if name.text == parameter.name);
        parameter.name_needed && !same
    }

    /// Finds the parameter for a value without a name by the type of the value
    ///
    /// It is the only one of `nameless` that could take the value in any way, so also as an `Option`, a wider number or another type
    /// that the value can stand for. `left` are those of them that no earlier value took, and `by_name` those that a variable took by
    /// its name, though it stands at another place
    fn by_type(
        &mut self,
        (value, seen): (&Expr, Option<Typed>),
        parameters: &[Parameter],
        nameless: &[usize],
        by_name: &[usize],
        left: &[usize],
    ) -> ByType {
        let could: BTreeSet<usize> = nameless.iter().chain(by_name).copied().collect();
        // some values only know their type from the parameter
        let by_form: Option<Vec<bool>> = could
            .iter()
            .map(|at| self.has_form(value, &parameters[*at].ty, Around::Outer))
            .collect();
        let (fits, checked) = match by_form {
            Some(fits) if seen.is_none() => (fits, None),
            _ => {
                let checked = match seen {
                    Some(seen) => seen,
                    None => match self.expr(value, None) {
                        Ok(checked) => checked,
                        Err(Told) => return ByType::Told,
                    },
                };
                let fits = could
                    .iter()
                    .map(|at| self.stands_for(&checked.ty, &parameters[*at].ty));
                (fits.collect(), Some(checked))
            }
        };
        let fits = could.iter().zip(fits).filter(|(_, fits)| *fits);
        let fits: Vec<usize> = fits.map(|(at, _)| *at).collect();
        // one that always takes its name takes no value without it, and is only told where nothing else is meant
        let plain = fits.iter().copied();
        let plain: Vec<usize> = plain
            .filter(|at| !parameters[*at].name_needed || by_name.contains(at))
            .collect();
        let fits = if plain.is_empty() { fits } else { plain };
        match fits.as_slice() {
            [only] if left.contains(only) => ByType::One(*only, checked),
            // it fits nowhere, or only where another value lies, which the first open parameter tells best. One that always takes its name
            // would ask for that as well, though no name helps this value
            [] | [_] => {
                let plain = |at: &usize| !parameters[*at].name_needed;
                let required = |at: &usize| !matches!(parameters[*at].ty, Type::Option(_));
                let nearest = left.iter().max_by_key(|at| {
                    // the first of those that are alike
                    (plain(at), required(at), std::cmp::Reverse(**at))
                });
                ByType::One(*nearest.unwrap_or(&left[0]), checked)
            }
            _ => ByType::Several(fits),
        }
    }

    /// Whether a value that gets its type from its parameter can have this one. None for a value with a type of its own
    pub(super) fn has_form(&self, value: &Expr, ty: &Type, around: Around) -> Option<bool> {
        let inner = match ty {
            Type::Option(inner) => inner,
            _ => ty,
        };
        match &value.kind {
            ExprKind::Case { ty: None, case, .. } => Some(self.has_case(inner, &case.text)),
            ExprKind::List(parts) => Some(match inner {
                Type::List(element) => {
                    let mut parts = parts.iter();
                    parts.all(|part| self.could_be(part, element, around))
                }
                _ => false,
            }),
            // with a state it gives that, and not a list
            ExprKind::For(step) if step.state.is_none() => Some(matches!(inner, Type::List(_))),
            ExprKind::Text(_) => Some(self.stands_for(&Type::Text, ty)),
            ExprKind::Bool(_) => Some(self.stands_for(&Type::Truth, ty)),
            ExprKind::Name(name) if &*name.text == "None" => Some(matches!(ty, Type::Option(_))),
            ExprKind::Call { name, arguments } if &*name.text == "Some" => {
                match (ty, arguments.as_slice()) {
                    (Type::Option(held), [only]) => Some(self.could_be(&only.value, held, around)),
                    (_, [_]) => Some(false),
                    _ => None,
                }
            }
            ExprKind::Call { name, arguments } if &*name.text == "dbg" => {
                match arguments.as_slice() {
                    [only] => self.has_form(&only.value, ty, around),
                    _ => None,
                }
            }
            ExprKind::Method {
                target,
                name,
                arguments,
            } if &*name.text == "dbg" && arguments.is_empty() => self.has_form(target, ty, around),
            ExprKind::Tuple(parts) => Some(match inner {
                Type::Tuple(types) => {
                    let mut both = parts.iter().zip(&**types);
                    types.len() == parts.len()
                        && both.all(|(part, ty)| self.could_be(part, ty, around))
                }
                // a point can stand for something wider, such as a move
                other => {
                    let point = match parts.len() {
                        2 => Type::Point2,
                        3 => Type::Point3,
                        _ => return Some(false),
                    };
                    let is_length = |part| self.could_be(part, &Type::LENGTH, around);
                    self.stands_for(&point, other) && parts.iter().all(is_length)
                }
            }),
            ExprKind::Match { arms, .. } => {
                let arms = arms.iter().map(|arm| match has_names(&arm.pattern) {
                    true => (&arm.value, Around::Inner),
                    false => (&arm.value, around),
                });
                self.branches_have_form(&arms.collect::<Vec<_>>(), ty)
            }
            ExprKind::If {
                then,
                otherwise: Some(otherwise),
                ..
            } => {
                let (then, otherwise) = (around.end_of(then)?, around.end_of(otherwise)?);
                self.branches_have_form(&[then, otherwise], ty)
            }
            ExprKind::Block(block) => {
                let (end, around) = around.end_of(block)?;
                self.has_form(end, ty, around)
            }
            _ => None,
        }
    }

    /// Whether a value where one of this type may be missing has to know that, as one of its ends is `None` or could become it
    fn may_be_missing(&self, value: &Expr, ty: &Type) -> bool {
        let ends_so = |block: &Block| {
            let end = block.result.as_deref();
            end.is_some_and(|end| self.may_be_missing(end, ty))
        };
        match &value.kind {
            // the type of a state comes from its start alone, and a later round may have none
            ExprKind::For(step) => step.state.is_some(),
            ExprKind::Block(block) => ends_so(block),
            ExprKind::If {
                then, otherwise, ..
            } => ends_so(then) || otherwise.as_ref().is_some_and(ends_so),
            ExprKind::Match { arms, .. } => {
                let mut arms = arms.iter();
                arms.any(|arm| self.may_be_missing(&arm.value, ty))
            }
            ExprKind::Call { name, arguments } if &*name.text == "dbg" => {
                let mut all = arguments.iter();
                all.any(|own| self.may_be_missing(&own.value, ty))
            }
            _ => self.has_form(value, ty, Around::Inner) == Some(false),
        }
    }

    /// [`Self::has_form`] of a value that is one of these. One that gets its type from the parameter is enough, since the others then get it too
    fn branches_have_form(&self, branches: &[(&Expr, Around)], ty: &Type) -> Option<bool> {
        // each is looked at once, as branches lie in branches
        let forms = branches.iter();
        let forms = forms.map(|(value, around)| self.has_form(value, ty, *around));
        let forms: Vec<Option<bool>> = forms.collect();
        forms.iter().any(Option::is_some).then(|| {
            let mut all = forms.iter().zip(branches);
            all.all(|(form, (value, around))| {
                form.unwrap_or_else(|| self.could_be_without_form(value, ty, *around))
            })
        })
    }

    /// Whether a value in a list, a tuple or a branch may have a type there. It is not checked yet, so a doubt is a yes: then the call asks for
    /// a name that it could do without, and takes none for another one
    pub(super) fn could_be(&self, value: &Expr, ty: &Type, around: Around) -> bool {
        self.has_form(value, ty, around)
            .unwrap_or_else(|| self.could_be_without_form(value, ty, around))
    }

    /// The same for a value that does not get its type from its place
    fn could_be_without_form(&self, value: &Expr, ty: &Type, around: Around) -> bool {
        let own = match &value.kind {
            ExprKind::Real(number) => Type::Quantity(number.dimension),
            ExprKind::Whole(0) => Type::Zero,
            ExprKind::Whole(_) => Type::Whole,
            ExprKind::Unary(_, inner) => return self.could_be(inner, ty, around),
            ExprKind::Call { name, arguments } if &*name.text == "dbg" => {
                if let [only] = arguments.as_slice() {
                    return self.could_be(&only.value, ty, around);
                }
                return true;
            }
            ExprKind::Method {
                target,
                name,
                arguments,
            } if &*name.text == "dbg" && arguments.is_empty() => {
                return self.could_be(target, ty, around);
            }
            // a pattern or a step in it may have given the name to something else
            ExprKind::Name(_) if around == Around::Inner => return true,
            ExprKind::Name(name) => {
                let mut locals = self.body.locals.iter().rev();
                match locals.find(|own| own.name == name.text) {
                    Some(Local {
                        value: Some((own, _)),
                        ..
                    }) => own.clone(),
                    _ => return true,
                }
            }
            _ => return true,
        };
        self.stands_for(&own, ty)
    }

    pub(super) fn unknown_argument(
        &mut self,
        function: &str,
        names: &[&str],
        signature: &str,
        name: &Name,
        open: &[bool],
    ) {
        let left: Vec<&str> = names
            .iter()
            .zip(open)
            .filter(|(_, open)| **open)
            .map(|(own, _)| *own)
            .collect();
        let hint = match nearest(&name.text, left.iter().copied()) {
            _ if argument_habit(function, &name.text).is_some() => {
                argument_habit(function, &name.text)
                    .unwrap_or_default()
                    .to_string()
            }
            Some(near) => format!("write `{near}:`"),
            None if left.is_empty() => format!(
                "leave it out. `{function}` takes {}",
                if names.is_empty() {
                    "nothing".to_string()
                } else {
                    names.join(", ")
                }
            ),
            None => match left.as_slice() {
                [one] => format!("the only name that is left is `{one}`"),
                left => format!("the names that are left are {}", left.join(", ")),
            },
        };
        let problem = Diagnostic::new(
            ErrorCode::UnknownArgument,
            name.span,
            format!("`{function}` has no `{}`", name.text),
        )
        .mismatch(signature, format!("`{}`", name.text));
        self.tell(problem.hint(hint));
    }

    /// Values that need a name, in one problem
    pub(super) fn unnamed(
        &mut self,
        function: &str,
        parameters: &[&str],
        arguments: &[Argument],
        unclear: &[(usize, Vec<usize>)],
        open: &[bool],
        elsewhere: &[(usize, usize)],
    ) -> Told {
        let spans = unclear.iter().map(|(at, _)| arguments[*at].value.span);
        let span = spans.reduce(Span::to).unwrap_or_default();
        // the order of the call is the best guess for the hint, unless a variable that stands elsewhere is meant by its name
        let free = || (0..parameters.len()).filter(|at| open[*at]).collect();
        let by_place = self.with_names(parameters, arguments, unclear, free(), &[]);
        let by_name = self.with_names(parameters, arguments, unclear, free(), elsewhere);
        let names = unclear[0]
            .1
            .iter()
            .map(|at| format!("`{}`", parameters[*at]))
            .collect::<Vec<_>>()
            .join(" or ");
        let problem = Diagnostic::new(
            ErrorCode::UnnamedArgument,
            span,
            if unclear[0].1.len() > 1 {
                format!("this could be {names} of `{function}`")
            } else {
                format!(
                    "`{function}` always takes {names} by name, so that a radius is never meant as a diameter, or a place as a size"
                )
            },
        );
        self.tell(problem.mismatch("a name for each", "a value alone").hint(
            if by_name == by_place {
                format!("write `{by_place}`")
            } else {
                format!("write `{by_place}`, or `{by_name}` if that is meant")
            },
        ))
    }

    /// Values without a name, each with one of the names that are free. The variables in `elsewhere` get their own
    fn with_names(
        &self,
        parameters: &[&str],
        arguments: &[Argument],
        unclear: &[(usize, Vec<usize>)],
        mut free: Vec<usize>,
        elsewhere: &[(usize, usize)],
    ) -> String {
        free.retain(|at| !elsewhere.iter().any(|(_, own)| own == at));
        let mut written = Vec::new();
        for (index, places) in unclear {
            let text = self.slice(arguments[*index].value.span);
            let text = if text.len() > 40 || text.contains('\n') {
                ".."
            } else {
                text
            };
            let own = elsewhere.iter().find(|(variable, _)| variable == index);
            let place = match (own, places.as_slice()) {
                (Some((_, own)), _) => Some(*own),
                (None, [only]) => Some(*only),
                (None, _) => {
                    let next = free.iter().position(|own| places.contains(own));
                    next.map(|next| free.remove(next))
                }
            };
            written
                .push(place.map_or(text.to_string(), |at| format!("{}: {text}", parameters[at])));
        }
        written.join(", ")
    }

    fn missing(
        &mut self,
        function: &str,
        parameters: &[Parameter],
        open: &[bool],
        span: Span,
        host: Option<&Function>,
    ) {
        let missing: Vec<&Parameter> = parameters
            .iter()
            .zip(open)
            .filter(|(own, open)| **open && !matches!(own.ty, Type::Option(_)))
            .map(|(own, _)| own)
            .collect();
        if missing.is_empty() {
            return;
        }
        let names = missing
            .iter()
            .map(|own| format!("{}: {}", own.name, own.ty))
            .collect::<Vec<_>>()
            .join(", ");
        let shown = missing
            .iter()
            .map(|own| format!("`{}`", own.name))
            .collect::<Vec<_>>()
            .join(" and ");
        let mut problem = Diagnostic::new(
            ErrorCode::MissingArgument,
            span,
            format!("`{function}` needs {shown}"),
        )
        .mismatch(names, "nothing");
        problem.hint = Some(match host {
            Some(_) if function == "revolve" => {
                "write `drawing.revolve(around: Z, on: FRONT)?` for a turned part. The x of the drawing is the distance from the axis, and its y the height".to_string()
            }
            Some(_) if matches!(missing[..], [Parameter { ty: Type::Geometry(KindId::EdgeChoice), .. }]) => {
                "say which edges, as in `edges().along(Z)` or `edges().convex()`".to_string()
            }
            Some(host) => format!("the call is `{}`", host.signature()),
            None => format!(
                "add {}",
                missing
                    .iter()
                    .map(|own| format!("`{}: ..`", own.name))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        });
        self.tell(problem);
    }

    /// `ensure(condition, "reason")` and `fault("reason")`
    pub(super) fn ensure(condition: Code<bool>, reason: Code<Text>, span: Span) -> Code<Variant> {
        Code::new(move |machine| {
            if condition.run(machine)? {
                return Ok(Variant::of(Variant::OK, ()));
            }
            let reason = reason.run(machine)?;
            Raised::new(Cause::Own(reason), span).into_value(Wanted::Nothing, machine, span)
        })
    }
}

/// A call of a function of the model
struct Call {
    values: Vec<Store>,
    frame: Places,
    span: Span,
}

impl Call {
    /// The frame of the function with the values of its parameters, which are computed in the frame of the caller
    fn frame(&self, machine: &mut Machine) -> Flow<Banks> {
        machine.step(self.span)?;
        let mut frame = self.frame.empty();
        for value in &self.values {
            value(machine, &mut frame)?;
        }
        Ok(frame)
    }
}

/// A record or a case from the values of its fields
fn fields_code(fields: &[Parameter], codes: Vec<AnyCode>) -> Option<Code<RecordValue>> {
    record(fields.iter().map(|own| own.ty.clone()).zip(codes).collect())
}

/// What the type of a value says about its parameter
enum ByType {
    /// Only this one takes it. The value is there if it is checked already
    One(usize, Option<Typed>),
    /// More than one takes it
    Several(Vec<usize>),
    /// It has a problem of its own
    Told,
}

/// Where a value stands that is looked at before it is checked
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Around {
    /// All names in it are those around the call
    Outer,
    /// It may use names from a pattern or a block in the value, which nobody knows yet
    Inner,
}

impl Around {
    /// What a block comes to, and where that stands
    fn end_of(self, block: &Block) -> Option<(&Expr, Self)> {
        let around = match block.statements.as_slice() {
            [] => self,
            _ => Self::Inner,
        };
        Some((block.result.as_deref()?, around))
    }
}

/// Whether a pattern gives a name to something
fn has_names(pattern: &Pattern) -> bool {
    match &pattern.kind {
        PatternKind::Name(_) => true,
        PatternKind::Case { parts, .. } => parts.iter().any(|part| has_names(&part.pattern)),
        PatternKind::Either(all) => all.iter().any(has_names),
        _ => false,
    }
}

/// The types that calls of one name work on
fn works_on(candidates: &[Function]) -> Vec<Type> {
    candidates
        .iter()
        .filter_map(|function| function.parameters.first())
        // a call that makes a shape works on nothing
        .filter(|first| !first.name_needed)
        .map(|first| first.ty.clone())
        .collect()
}

/// What to write for a call that works on another shape, which this one can become or has a call of its own for
fn other_shape(found: &Type, takes: &[Type], name: &str) -> Option<&'static str> {
    let is_part_of_point = matches!(found, Type::Tuple(_) | Type::Whole | Type::Quantity(_));
    if name == "direction" && is_part_of_point {
        return Some(
            "write a point, such as `direction(toward: (1mm, 0mm, 1mm))?`, or `(cos(turn) * 1mm, sin(turn) * 1mm, 0mm)`. Only its way counts, not how far it is",
        );
    }
    let is_flat = matches!(found, Type::Geometry(KindId::Drawing | KindId::Loop));
    if is_flat && name == "with_holes" {
        return Some(
            "it is no single loop any more. Write `drawing.cut(hole)?`, or for a list `for hole in holes with rest = drawing { rest.cut(hole)? }`",
        );
    }
    match (found, name) {
        (Type::Geometry(KindId::MeshFile), "repaired" | "voxel_repaired" | "faults" | "solids") => {
            return Some(
                "`parts()` gives its parts. Take one, as in `file.parts()[0].repaired()?`, or go through all of them with `for part in file.parts() { part.repaired()?.solid }`",
            );
        }
        (Type::Geometry(KindId::Solid), "mirror") => {
            return Some("write `a.moved(mirror(through: plane))?`");
        }
        (Type::Geometry(KindId::Solid), "split") => {
            return Some(
                "write `split(\"long\", a, seams: [seam(plane, .Flat)?])?` for a part in pieces with pins, and `a.halved(plane)?` for both sides of a plane",
            );
        }
        (Type::Geometry(KindId::EdgeFinder), "on")
        | (Type::Geometry(KindId::FaceFinder), "edges") => {
            return Some("write `edges().beside(faces().flat())` for the edges around faces");
        }
        _ => {}
    }
    let are_flat = matches!(found, Type::List(inner) if matches!(**inner, Type::Geometry(KindId::Drawing | KindId::Loop)));
    if are_flat && name == "loft" {
        return Some(
            "for a solid, lay each on a plane as in `loft([section(outline, on: GROUND), section(other, on: level)])?`. For a surface write `outline.on(GROUND)`",
        );
    }
    if is_flat && name == "filled" {
        return Some("leave `.filled()` out. A closed loop is an area already");
    }
    let is_for_solids = takes.contains(&Type::Geometry(KindId::Solid));
    is_for_solids.then(|| solid_hint(found)).flatten()
}

/// What to write for a condition on faces, edges or corners that stands behind a solid or a list, and not in a description
fn described(found: &Type, takes: &[Type], name: &str) -> Option<String> {
    let found = match found {
        Type::Result(inner) => inner,
        other => other,
    };
    let kinds = [
        (KindId::Face, KindId::FaceFinder, "faces"),
        (KindId::Edge, KindId::EdgeFinder, "edges"),
        (KindId::Corner, KindId::CornerFinder, "corners"),
    ];
    let (.., all) = kinds.into_iter().find(|(part, finder, _)| {
        let is_solid = *found == Type::Geometry(KindId::Solid);
        (is_solid || *found == Type::Geometry(*part).list())
            && takes.contains(&Type::Geometry(*finder))
    })?;
    Some(format!(
        "a description says which {all}: write `solid.{all}({all}().{name}(..))?`"
    ))
}

/// What to write for a call that works on lists, behind faces or edges that are kept together
fn kept_together(found: &Type, name: &str) -> Option<&'static str> {
    let is_for_lists = core::find(name).is_some() || list_habit(name).is_some();
    listed_hint(found).filter(|_| is_for_lists)
}

/// What to write for a call that lists have elsewhere
fn list_habit(name: &str) -> Option<&'static str> {
    match name {
        "map" | "filter" | "for_each" | "forEach" | "iter" | "flat_map" => {
            Some("write a loop, which gives a list: `for x in list if x > 0mm { x * 2 }`")
        }
        "fold" | "reduce" => Some("write `for x in list with sum = 0mm { sum + x }`"),
        "push" | "append" | "add" | "extend" => Some(
            "a list does not change. A loop gives one, `for x in xs { f(x) }`, and `a.concat(b)` puts two together",
        ),
        "length" | "size" | "count" => Some("write `list.len()`"),
        "get" | "at" => Some("write `list[0]`"),
        "reverse" | "rev" => Some("write `list.reversed()`"),
        "flatten" => Some("write `list.flat()`"),
        "min" | "max" => {
            Some("write `for x in list with most = 0mm { max(most, x) }`, or the same with `min`")
        }
        _ => None,
    }
}

/// What to write for a call with the name of a unit, which makes a quantity from a number elsewhere, or a number from a quantity
fn unit_habit(name: &str, ty: Option<&Type>) -> Option<String> {
    let name = ["to_", "as_", "in_"]
        .iter()
        .find_map(|start| name.strip_prefix(start))
        .unwrap_or(name);
    let unit = UNITS.iter().find(|unit| {
        // a single letter is likelier a name than a unit
        let is_symbol = name.len() > 1 && name == unit.symbol;
        let is_word = name == unit.name || unit.name.strip_suffix('s') == Some(name);
        is_symbol || is_word || name == "inch" && unit.symbol == "in"
    })?;
    let symbol = unit.symbol;
    match ty.map(Type::dimension) {
        Some(Some(own)) if own == unit.dimension => Some(format!(
            "divide by the unit for a number of {}: `x / 1{symbol}`",
            unit.name
        )),
        Some(Some(own)) if !own.is_none() => None,
        Some(None) => None,
        _ => Some(format!(
            "write the unit right behind the number: `5{symbol}`, or multiply by it: `x * 1{symbol}`"
        )),
    }
}

/// The teeth of a gear that do not stand straight
const LEAN: &str = "write `lean: .Helical(20deg, .Right)` or `lean: .Herringbone(20deg, .Right)`";

/// An outline with equal sides
const REGULAR: &str = "write `regular(sides: 6, across: 7mm)?`, with the size from flat to flat. It stands on a side, and `drawing.turned(30deg)?` puts it on a corner";

/// What to write for an argument that a call has elsewhere, and here has another name or form
fn argument_habit(function: &str, name: &str) -> Option<&'static str> {
    Some(match (function, name) {
        ("cylinder", "axis" | "along" | "direction" | "facing" | "on" | "to" | "around") => {
            "it stands upright. For another way write `cylinder_along(from: (0mm, 0mm, 0mm), to: (9mm, 0mm, 0mm), radius: 1mm)?`"
        }
        ("cone", "axis" | "along" | "direction" | "facing" | "on" | "around") => {
            "it stands upright. Turn it behind the call, with `.moved(turn(90deg, around: Y))?`"
        }
        ("plane", "x" | "right" | "x_axis" | "x_direction" | "along") => {
            "write it behind the call, as in `plane(at: (0mm, 0mm, 0mm), facing: -Y)?.with_x(X)?`"
        }
        ("slot", "length" | "width" | "height" | "depth" | "size") => {
            "for a hole that is longer than wide, extrude `rounded_rectangle(width: 10mm, height: 3mm, radius: 1.5mm)?`, with half of its width as the radius"
        }
        (
            "cylinder" | "cylinder_along" | "sphere" | "circle" | "bar",
            "diameter" | "d" | "width",
        ) => "write `radius:`, with half of the diameter",
        ("ellipse", "width" | "height" | "diameter" | "radius" | "a" | "b") => {
            "write `radius_x:` and `radius_y:`, with half of the width and half of the height"
        }
        ("gear" | "ring_gear", "height" | "width" | "length" | "face_width") => {
            "write `thickness:`, which goes along the axis"
        }
        ("gear" | "ring_gear", "diameter" | "radius" | "pitch_diameter") => {
            "it follows from the others: a gear is as many modules wide as it has teeth, up to the middle of the teeth"
        }
        ("gear" | "ring_gear", "clearance" | "gap" | "play") => {
            "write `backlash:`, the gap on either side of a tooth"
        }
        ("gear" | "ring_gear", "helix_angle" | "helix" | "helical" | "herringbone" | "angle") => {
            LEAN
        }
        ("gear", "hole" | "bore_diameter" | "shaft") => {
            "write `bore:`, with the diameter of the hole"
        }
        (
            "shell" | "shell_around" | "hollow",
            "thickness" | "thick" | "t" | "offset" | "distance",
        ) => "write `wall:`",
        ("shell" | "shell_around", "faces" | "remove" | "opening" | "face") => "write `open:`",
        ("polygon", "sides" | "n" | "count" | "radius" | "across") => REGULAR,
        ("part", "facing" | "up" | "orientation" | "upside_down" | "rotation" | "turn") => {
            "write `print: turn(180deg, around: X)` for a part that prints upside down"
        }
        ("box" | "sphere", "at" | "origin" | "position") => {
            "write `center:`, with the point in its middle"
        }
        (
            "circle" | "ellipse" | "rectangle" | "rounded_rectangle",
            "center" | "middle" | "origin" | "position",
        ) => "write `at:`, with the point in its middle",
        ("box", "corner" | "from" | "min" | "low") => {
            "write `center:`, which is half of each size away from the corner"
        }
        ("rectangle" | "rounded_rectangle", "corner" | "from" | "min" | "low") => {
            "write `at:` with its middle, which is half of each size away from the corner"
        }
        ("cylinder" | "cone", "center" | "origin" | "position" | "base") => {
            "write `at:`, with the middle of its foot"
        }
        _ => return None,
    })
}

/// What to write for a call that other languages and CAD programs have under another name
pub fn habit(name: &str) -> Option<&'static str> {
    Some(match name {
        "unwrap" | "expect" => {
            "write `?` for a step that can fail, and `value.ok_or(\"reason\")?` or `value.or(other)` for a value that may be missing"
        }
        "unwrap_or" | "unwrap_or_else" => "write `value.or(other)`",
        "clone" | "to_owned" | "borrow" | "copy" => {
            "leave it out. Values do not change, so any number of places can use one"
        }
        "union" | "add" | "merge" | "fuse" | "combine" => "write `a.join(b)?`",
        "subtract" | "difference" | "minus" | "remove" => "write `a.cut(b)?`",
        "intersection" | "intersect" => "write `a.common(b)?`",
        "translate" | "shift" | "move" | "translated" | "position" | "moved_by" => {
            "write `a.moved((0mm, 0mm, 5mm))?`"
        }
        "rotate" | "rotated" | "turned" => {
            "write `a.moved(turn(30deg, around: Z))?` for a solid, and `drawing.turned(30deg)?` for a drawing"
        }
        "scale" | "scaled" => {
            "write `a.moved(stretch(x: 2, y: 2, z: 2, center: (0mm, 0mm, 0mm)))?` for a solid, and `drawing.scaled(2)?` for a drawing"
        }
        "mirrored" | "flip" | "flipped" => {
            "write `a.moved(mirror(through: plane))?` for a solid, and `drawing.mirrored()?` for a drawing"
        }
        "cube" | "cuboid" | "block" => {
            "write `box(width: 1mm, depth: 1mm, height: 1mm, center: (0mm, 0mm, 0mm))?`"
        }
        "ball" => "write `sphere(radius: 1mm, center: (0mm, 0mm, 0mm))?`",
        "square" | "rect" => "write `rectangle(width: 1mm, height: 1mm)?`",
        "hexagon" | "regular_polygon" | "regular" | "ngon" | "octagon" | "triangle" => REGULAR,
        "spur_gear" | "helical_gear" | "herringbone_gear" | "involute_gear" => {
            "write `gear(teeth: 20, module: 2mm, backlash: 0.2mm, thickness: 6mm)?`, and `lean: .Helical(20deg, .Right)` or `.Herringbone(20deg, .Right)` in it for teeth that lean"
        }
        "internal_gear" | "ring" | "annular_gear" => {
            "write `gear.ring_around(teeth: 60, rim: 4mm)?` for one that runs with a gear, or `ring_gear(teeth: 60, module: 2mm, backlash: 0.2mm, thickness: 6mm, rim: 4mm)?`"
        }
        "geneva" | "geneva_drive" | "maltese_cross" => {
            "write `step_drive(steps: 6, distance: 50mm, pin: 6mm, gap: 0.4mm)?`"
        }
        "worm" | "worm_drive" | "worm_gear" => {
            "write `worm_gears(wheel_teeth: 24, module: 2mm, backlash: 0.2mm, worm_diameter: 20mm, worm_length: 36mm, wheel_thickness: 10mm)?`"
        }
        "planetary" | "planetary_gear" | "epicyclic" => {
            "write `planetary_gears(sun_teeth: 18, planet_teeth: 18, planets: 3, module: 2mm, backlash: 0.2mm, thickness: 8mm, rim: 4mm)?`. For gears that print in their places, `planetary_set` takes a `gap` instead of the `backlash`, and a `lean`"
        }
        "repair" | "fix" | "heal" | "make_manifold" | "make_watertight" | "fill_holes" => {
            "a part of a file is repaired as in `scan.read_stl(unit: .Millimeter)?.parts()[0].repaired()?.solid`"
        }
        "decimate" | "decimated" | "simplify" | "reduce" | "remesh" => {
            "write `a.with_fewer_triangles(within: 0.05mm)?.solid`, or `a.simplified()?` to move nothing"
        }
        "linear_extrude" | "extruded" => "write `drawing.extrude(1mm)?`",
        "rotate_extrude" | "lathe" => "write `drawing.revolve(around: Z, on: FRONT)?`",
        "move_to" | "start" | "begin" => "write `path(from: (0mm, 0mm))?`",
        "line_to" => "write `path.line((1mm, 2mm))?`",
        "curve_to" | "bezier" | "spline" => {
            "write `path.curve(leave: (1mm, 0mm), arrive: (2mm, 1mm), to: (2mm, 2mm))?`"
        }
        "round_edges" | "fillet_edges" | "rounded" => {
            "write `a.fillet(edges().along(Z), radius: 1mm)?` for a solid, and `drawing.rounded(1mm)?` for a drawing"
        }
        "thicken" | "thickened" | "offset_surface" => {
            "write `side.with_thickness(2mm, .Back)?` for a surface, and `drawing.extrude(2mm)?` for a drawing"
        }
        "of" | "of_face" | "of_faces" | "on_face" | "on_faces" => {
            "write `edges().beside(faces().flat())` for the edges around faces"
        }
        "bevel" | "chamfer_edges" | "beveled" => {
            "write `a.chamfer(edges().along(Z), size: 1mm)?` for a solid, and `drawing.beveled(1mm)?` for a drawing"
        }
        "remove_faces" | "delete_faces" | "delete_face" | "defeature" => {
            "write `a.without_faces(faces().cylinder().with_radius(2mm))?`"
        }
        "select" | "select_faces" | "filter_by" | "get_face" | "top" | "top_face" => {
            "write `a.find_face(faces().facing(Z))?`, or `a.first_face(faces().flat(), .Farthest(Z))?` for the highest one"
        }
        "select_edges" | "get_edge" => "write `a.find_edges(edges().convex())?`",
        "normal" => "write `face.outward()`",
        "topology" => {
            "ask the solid itself, as in `a.faces()?`, `a.edges(edges().convex())?` or `a.edges_of(face)?`"
        }
        "emboss" | "embossed" | "raise_text" | "engrave" | "deboss" | "debossed" => {
            "write `a.raised(drawing, on: a.skin_at(at: place, up: Z)?, height: 1mm)?`, or `engraved` with a `depth`"
        }
        "knurl" | "knurled" | "grip" => {
            "write `a.gripped(on: a.skin_at(at: place, up: Z)?, length: 10mm)?.solid`"
        }
        "inlay" | "inset_text" => {
            "write `a.inlaid(drawing, on: a.skin_at(at: place, up: Z)?, depth: 1mm)?`, which gives a `body` and an `inlay`"
        }
        "truss" | "space_frame" => {
            "write `frame([bar(from: (0mm, 0mm, 0mm), to: (9mm, 0mm, 0mm), radius: 1mm)])?`"
        }
        "hollowed" => {
            "write `a.shell(open: faces().facing(Z), wall: 2mm)?`, or `a.hollow(wall: 2mm)?` without an opening"
        }
        "import_step" | "load_step" | "read_stp" => {
            "declare `input motor: File = \"motor.step\"` and write `motor.read_step()?.body(\"motor\")?.solid()?`"
        }
        "import" | "import_stl" | "import_svg" | "load" | "load_stl" | "load_svg" | "open"
        | "read_file" => {
            "declare `input scan: File = \"scan.stl\"` and write `scan.read_stl(unit: .Millimeter)?.solid()?`, or `file.read_svg()?.drawing()?`"
        }
        "text" => "write `font.draw(\"text\", size: 5mm)?`",
        "bounding_box" | "bbox" | "extent" => "write `a.bounds()`",
        "println" | "print" | "echo" | "log" => "write `dbg(value)`",
        "to_f64" | "as_f64" | "f64" => "leave it out. A whole number fits wherever a number does",
        "to_int" | "int" | "to_i64" => "write `x.floor()`, `x.round()` or `x.ceil()`",
        "powi" | "powf" => "write `x.pow(2)`, and `x.squared()` for a quantity",
        "vec2" | "v2" | "point2" | "xy" => "write `(1mm, 2mm)`",
        "vec3" | "v3" | "point3" | "point" | "xyz" => "write `(1mm, 2mm, 3mm)`",
        "assert" | "require" | "check" => "write `ensure(condition, \"reason\")?`",
        "fail" | "error" | "panic" | "raise" | "throw" => "write `return Err(fault(\"reason\"))`",
        _ => return None,
    })
}
