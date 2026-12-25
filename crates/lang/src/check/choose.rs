//! Which one of several calls with one name is meant

use super::call::{Around, Receiver};
use super::core::{self, CoreFunction};
use super::expr::Branch;
use super::{Checked, Checker, Told, Typed};
use crate::diagnostic::{Code as ErrorCode, Diagnostic};
use crate::host::Function;
use crate::source::Span;
use crate::syntax::{Argument, Expr, ExprKind, Name};
use crate::types::Type;

/// The written values of a call. Those that said which call is meant are checked already, and are not checked again
pub(super) struct Values<'s> {
    pub written: &'s [Argument],
    pub seen: Vec<Option<Typed>>,
}

impl<'s> Values<'s> {
    /// Values that nobody has looked at yet
    pub fn new(written: &'s [Argument]) -> Self {
        Self {
            written,
            seen: vec![None; written.len()],
        }
    }

    /// One that is checked, as if it stood before a dot
    fn receiver(&mut self, at: usize) -> Option<Receiver<'s>> {
        let written = &self.written[at];
        Some(Receiver {
            value: self.seen[at].take()?,
            expr: &written.value,
            name: written.name.as_ref(),
        })
    }

    /// All but one of them
    fn without(&self, at: usize) -> Vec<Argument> {
        [&self.written[..at], &self.written[at + 1..]].concat()
    }
}

/// Where a value of a call goes, before its type is compared with those of the parameters
#[derive(Clone, Copy, PartialEq, Eq)]
enum Goes {
    /// To this parameter, by its name or as the first value
    To(usize),
    /// To one that nothing else takes, which its type says
    Anywhere,
    /// The function has no such name, or has a value for it already
    Nowhere,
}

/// How well a value fits
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Match {
    No,
    /// It would without a failure
    AfterFailure,
    Yes,
}

/// How near a function is to a call that no function takes. A later field only counts where all before it are alike
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Nearness {
    first_written: Match,
    works_on: Match,
    makes_shape: bool,
    fitting: usize,
    /// Fewer missing values are nearer
    missing: std::cmp::Reverse<usize>,
}

impl Checker<'_> {
    /// A call without a value before the dot, whose name belongs to more than one function
    ///
    /// The function is meant that takes all of the values. Without one, the nearest says what is wrong
    pub(super) fn call_one_of(
        &mut self,
        name: &Name,
        candidates: &[Function],
        arguments: &[Argument],
        span: Span,
    ) -> Checked {
        let of_core = core::find(&name.text);
        let mut values = Values::new(arguments);
        let works_on = value_to_work_on(candidates, of_core, arguments);
        // a function for any type is no candidate, so the value that it works on decides between it and the others
        if let (Some(_), Some(at)) = (of_core, works_on) {
            let ty = self.look(&mut values, at)?;
            if !self.some_works_on(candidates, &ty) {
                return self.call_on_value(name, &mut values, at, span);
            }
        }
        // a first value without a name says most, unless it gets its type from the call
        if let Some(Argument { name: None, value }) = arguments.first()
            && readiness(value) == Readiness::Own
            && self.has_form(value, &Type::Text, Around::Outer).is_none()
        {
            self.look(&mut values, 0)?;
        }
        let mut left: Vec<&Function> = candidates.iter().collect();
        let mut own = 0..arguments.len();
        let mut soft = 0..arguments.len();
        loop {
            left.retain(|function| self.takes_all(function, &values));
            match left.as_slice() {
                [] => break,
                [only] => return self.call_host(only, None, values, span),
                _ => {}
            }
            let next = own
                .find(|at| {
                    values.seen[*at].is_none() && readiness(&arguments[*at].value) == Readiness::Own
                })
                .or_else(|| {
                    soft.find(|at| {
                        values.seen[*at].is_none()
                            && readiness(&arguments[*at].value) == Readiness::Soft
                            && self.differs(&left, arguments, *at)
                    })
                });
            if let Some(at) = next {
                self.look(&mut values, at)?;
                continue;
            }
            // exact matches win over widening only after all helpful values have spoken
            self.keep_exact(&mut left, &values);
            match left.as_slice() {
                [] => break,
                [only] => return self.call_host(only, None, values, span),
                [one, other, ..] => {
                    self.check_unseen(&values);
                    let problem = Diagnostic::new(
                        ErrorCode::CannotInfer,
                        span,
                        format!("these values fit more than one `{}`", name.text),
                    );
                    return Err(self.tell(problem.hint(format!(
                        "write the names, as in `{}` or `{}`",
                        one.signature(),
                        other.signature()
                    ))));
                }
            }
        }
        // a call fits everything until its type is known, so the value that the function works on has to tell its own first
        if let Some(at) = works_on
            && readiness(&arguments[at].value) != Readiness::NeedsWant
        {
            let mut works = candidates.iter();
            let mut works = || works.any(|own| self.nearness(own, &values).works_on == Match::Yes);
            if works() && works() {
                self.look(&mut values, at)?;
            }
        }
        if let Some((nearest, near)) = self.nearest(candidates, &values)
            && (near.works_on == Match::Yes || near.makes_shape)
        {
            return self.call_host(nearest, None, values, span);
        }
        let Some(at) = works_on else {
            self.check_unseen(&values);
            return Err(self.nothing_to_work_on(name, candidates, arguments, span));
        };
        let ty = self.look(&mut values, at)?;
        // what it says can make another one the nearest
        if self.some_works_on(candidates, &ty)
            && let Some((nearest, _)) = self.nearest(candidates, &values)
        {
            return self.call_host(nearest, None, values, span);
        }
        self.check_unseen(&values);
        let receiver = values.receiver(at).ok_or(Told)?;
        Err(self.wrong_receiver(&receiver, name, candidates))
    }

    /// The function that is nearest to a call, and how near it is. The first of those that are alike
    fn nearest<'f>(
        &mut self,
        candidates: &'f [Function],
        values: &Values<'_>,
    ) -> Option<(&'f Function, Nearness)> {
        // `max_by` takes the last one
        let all = candidates.iter().rev();
        all.map(|function| (function, self.nearness(function, values)))
            .max_by(|(_, one), (_, other)| one.cmp(other))
    }

    /// Checks a value for its type, if nobody did yet
    fn look(&mut self, values: &mut Values<'_>, at: usize) -> Result<Type, Told> {
        if let Some(seen) = &values.seen[at] {
            return Ok(seen.ty.clone());
        }
        match self.expr(&values.written[at].value, None) {
            Ok(value) => {
                let ty = value.ty.clone();
                values.seen[at] = Some(value);
                Ok(ty)
            }
            Err(told) => {
                values.seen[at] = Some(Typed::told(Type::Nothing));
                self.check_unseen(values);
                Err(told)
            }
        }
    }

    /// Checks the values that nobody has looked at, for problems of their own
    fn check_unseen(&mut self, values: &Values<'_>) {
        for (argument, seen) in values.written.iter().zip(&values.seen) {
            if seen.is_none() {
                self.check_loose(std::slice::from_ref(argument));
            }
        }
    }

    /// The call as if this value stood before a dot, where nobody has looked at the others
    fn call_on_value(
        &mut self,
        name: &Name,
        values: &mut Values<'_>,
        at: usize,
        span: Span,
    ) -> Checked {
        self.look(values, at)?;
        let receiver = values.receiver(at).ok_or(Told)?;
        self.call_on(receiver, name, &values.without(at), span)
    }

    /// Whether one of these works on a value of a type
    fn some_works_on(&self, candidates: &[Function], ty: &Type) -> bool {
        let mut firsts = candidates.iter().filter_map(|own| own.parameters.first());
        firsts.any(|first| self.stands_for(ty, &first.ty))
    }

    /// Where the values go in a function, and which parameters are open after that
    fn goes(&mut self, function: &Function, arguments: &[Argument]) -> (Vec<Goes>, Vec<bool>) {
        let parameters = &function.parameters;
        let mut open = vec![true; parameters.len()];
        let mut goes = vec![Goes::Anywhere; arguments.len()];
        let mut take = |at: usize| std::mem::replace(&mut open[at], false);
        for (own, argument) in goes.iter_mut().zip(arguments) {
            let Some(name) = &argument.name else { continue };
            let place = parameters.iter().position(|own| own.name == name.text);
            *own = match place {
                Some(at) if take(at) => Goes::To(at),
                _ => Goes::Nowhere,
            };
        }
        for (own, argument) in goes.iter_mut().zip(arguments) {
            // a variable that is named like a parameter goes there, wherever it stands
            if let (None, ExprKind::Name(name)) = (&argument.name, &argument.value.kind)
                && let Some(at) = parameters.iter().position(|own| own.name == name.text)
                && self.fits_name(name, &parameters[at].ty)
                && take(at)
            {
                *own = Goes::To(at);
            }
        }
        if let Some(first) = goes.first_mut()
            && *first == Goes::Anywhere
            && !parameters.is_empty()
            && take(0)
        {
            *first = Goes::To(0);
        }
        (goes, open)
    }

    /// Whether the remaining calls do not all ask for the same single type at this value
    fn differs(&mut self, left: &[&Function], arguments: &[Argument], at: usize) -> bool {
        let mut expected: Option<&Type> = None;
        for function in left {
            let (goes, _) = self.goes(function, arguments);
            let Goes::To(place) = goes[at] else {
                return true;
            };
            let ty = &function.parameters[place].ty;
            match expected {
                None => expected = Some(ty),
                Some(first) if first != ty => return true,
                Some(_) => {}
            }
        }
        false
    }

    /// Whether a function could take all values of a call and needs no more
    fn takes_all(&mut self, function: &Function, values: &Values<'_>) -> bool {
        let (goes, open) = self.goes(function, values.written);
        let parameters = &function.parameters;
        let mut reached = vec![false; parameters.len()];
        let mut loose = 0;
        let mut loose_for_required = 0;
        for (at, own) in goes.iter().enumerate() {
            let fits = |place: usize| self.matches(values, at, &parameters[place].ty) == Match::Yes;
            match *own {
                Goes::Nowhere => return false,
                Goes::To(place) if !fits(place) => return false,
                Goes::To(place) => reached[place] = true,
                Goes::Anywhere => {
                    loose += 1;
                    let places: Vec<usize> = (0..open.len())
                        .filter(|at| open[*at] && fits(*at))
                        .collect();
                    if places.is_empty() {
                        return false;
                    }
                    if places
                        .iter()
                        .any(|place| !matches!(parameters[*place].ty, Type::Option(_)))
                    {
                        loose_for_required += 1;
                    }
                    places.into_iter().for_each(|place| reached[place] = true);
                }
            }
        }
        let open_reached = open
            .iter()
            .zip(&reached)
            .filter(|(open, reached)| **open && **reached)
            .count();
        let open_required = parameters
            .iter()
            .zip(&open)
            .filter(|(own, open)| **open && !matches!(own.ty, Type::Option(_)))
            .count();
        let mut both = parameters.iter().zip(reached);
        loose <= open_reached
            && loose_for_required >= open_required
            && both.all(|(own, reached)| reached || matches!(own.ty, Type::Option(_)))
    }

    /// Where some work on a value as it is and others on what it can stand for, only the first are meant, as `moved` of a `Loop`
    ///
    /// All of these take the same values besides, so no later one could change that
    fn keep_exact(&mut self, left: &mut Vec<&Function>, values: &Values<'_>) {
        let mut exact = left.clone();
        exact.retain(|function| {
            let (goes, open) = self.goes(function, values.written);
            let Some(first) = function.parameters.first() else {
                return false;
            };
            onto_first(&goes, &open).any(|at| {
                let seen = values.seen[at].as_ref();
                seen.is_some_and(|seen| seen.ty == first.ty)
            })
        });
        if !exact.is_empty() {
            *left = exact;
        }
    }

    fn matches(&self, values: &Values<'_>, at: usize, ty: &Type) -> Match {
        let fits = match &values.seen[at] {
            Some(seen) => match &seen.ty {
                Type::Result(inner) if self.stands_for(inner, ty) => return Match::AfterFailure,
                own => self.stands_for(own, ty),
            },
            None => self.could_be(&values.written[at].value, ty, Around::Outer),
        };
        if fits { Match::Yes } else { Match::No }
    }

    fn nearness(&mut self, function: &Function, values: &Values<'_>) -> Nearness {
        let (goes, open) = self.goes(function, values.written);
        let parameters = &function.parameters;
        let fits: Vec<Match> = goes
            .iter()
            .enumerate()
            .map(|(at, own)| match *own {
                Goes::To(place) => self.matches(values, at, &parameters[place].ty),
                Goes::Anywhere => (0..open.len())
                    .filter(|place| open[*place])
                    .map(|place| self.matches(values, at, &parameters[place].ty))
                    .max()
                    .unwrap_or(Match::No),
                Goes::Nowhere => Match::No,
            })
            .collect();
        let works_on = parameters.first().and_then(|first| {
            let all = onto_first(&goes, &open);
            all.map(|at| self.matches(values, at, &first.ty)).max()
        });
        let needed = parameters.iter().zip(&open);
        let needed = needed.filter(|(own, open)| **open && !matches!(own.ty, Type::Option(_)));
        Nearness {
            first_written: fits.first().copied().unwrap_or(Match::No),
            works_on: works_on.unwrap_or(Match::No),
            makes_shape: parameters.first().is_some_and(|first| first.name_needed),
            fitting: fits.iter().filter(|own| **own == Match::Yes).count(),
            missing: std::cmp::Reverse(needed.count()),
        }
    }

    /// Tells that a call leaves out what it works on
    fn nothing_to_work_on(
        &mut self,
        name: &Name,
        candidates: &[Function],
        arguments: &[Argument],
        span: Span,
    ) -> Told {
        // the one that works on a value and knows most of the written names
        let known = |function: &&Function| {
            let has = |name: &Name| function.parameters.iter().any(|own| own.name == name.text);
            let names = arguments.iter().filter_map(|own| own.name.as_ref());
            names.filter(|name| has(name)).count()
        };
        let shown = candidates
            .iter()
            .filter(|function| !function.parameters.is_empty())
            .rev()
            .max_by_key(known)
            .map(Function::signature)
            .unwrap_or_default();
        let problem = Diagnostic::new(
            ErrorCode::MissingArgument,
            span,
            format!("`{}` needs a value that it works on", name.text),
        );
        self.tell(problem.hint(format!("write it first: `{shown}`")))
    }
}

/// The value that a call works on: the one with the name of a first parameter, or else the first one without a name
fn value_to_work_on(
    candidates: &[Function],
    of_core: Option<&'static CoreFunction>,
    arguments: &[Argument],
) -> Option<usize> {
    let is_first = |written: &Name| {
        let mut of_sdk = candidates.iter().filter_map(|own| own.parameters.first());
        of_sdk.any(|first| first.name == written.text)
            || of_core.and_then(|own| own.names().next()) == Some(&*written.text)
    };
    let mut all = arguments.iter();
    all.position(|own| own.name.as_ref().is_some_and(is_first))
        .or_else(|| arguments.iter().position(|own| own.name.is_none()))
}

/// The values that can go to the first parameter: one with its name or at its place, or one behind a named value, which goes there by its type
fn onto_first(goes: &[Goes], open: &[bool]) -> impl Iterator<Item = usize> {
    let is_open = open.first() == Some(&true);
    let goes = goes.iter().enumerate();
    goes.filter(move |(_, own)| **own == Goes::To(0) || is_open && **own == Goes::Anywhere)
        .map(|(at, _)| at)
}

/// How ready a value is to be checked without knowing its parameter's type
#[derive(Clone, Copy, PartialEq, Eq)]
enum Readiness {
    /// Its type and behavior do not depend on the parameter
    Own,
    /// Can be checked without the parameter only if all `Own` values leave several calls that disagree on it
    Soft,
    /// Depends on the parameter's type and must wait for the chosen call
    NeedsWant,
}

/// How ready a value is to be checked before its call is chosen
fn readiness(value: &Expr) -> Readiness {
    match &value.kind {
        ExprKind::Whole(0) | ExprKind::Case { ty: None, .. } | ExprKind::Return(_) => {
            Readiness::NeedsWant
        }
        ExprKind::Name(name) if &*name.text == "None" => Readiness::NeedsWant,
        ExprKind::Call { name, arguments } => match &*name.text {
            "Err" => Readiness::NeedsWant,
            "Some" | "Ok" | "dbg" => {
                if arguments
                    .iter()
                    .all(|own| readiness(&own.value) != Readiness::NeedsWant)
                {
                    Readiness::Soft
                } else {
                    Readiness::NeedsWant
                }
            }
            _ => Readiness::Own,
        },
        ExprKind::Method { target, name, .. } if &*name.text == "dbg" => match readiness(target) {
            Readiness::NeedsWant => Readiness::NeedsWant,
            _ => Readiness::Soft,
        },
        ExprKind::Unary(_, inner) => readiness(inner),
        ExprKind::List(all) => one_decides(all.iter().map(Some)),
        ExprKind::Tuple(all) => {
            let mut best = Readiness::Own;
            for part in all {
                match readiness(part) {
                    Readiness::NeedsWant => return Readiness::NeedsWant,
                    Readiness::Soft => best = Readiness::Soft,
                    Readiness::Own => {}
                }
            }
            best
        }
        ExprKind::Block(block) => one_decides([block.result.as_deref()]),
        ExprKind::If {
            then,
            otherwise: Some(otherwise),
            ..
        } => one_decides([then, otherwise].map(|own| own.result.as_deref())),
        ExprKind::Match { arms, .. } => one_decides(arms.iter().map(|arm| Some(&arm.value))),
        ExprKind::For(step) => match &step.state {
            Some((_, start)) => match readiness(start) {
                Readiness::NeedsWant => Readiness::NeedsWant,
                _ => Readiness::Soft,
            },
            None => one_decides([step.body.result.as_deref()]),
        },
        ExprKind::Try { value, .. } => readiness(value),
        _ => Readiness::Own,
    }
}

/// Readiness of values that share one type. A block without a value has its own type (`Nothing`)
fn one_decides<'e>(all: impl IntoIterator<Item = Option<&'e Expr>>) -> Readiness {
    let mut has_known = false;
    let mut is_soft = false;
    for value in all {
        match value.map_or(Readiness::Own, readiness) {
            Readiness::Own => has_known = true,
            Readiness::Soft => {
                has_known = true;
                is_soft = true;
            }
            Readiness::NeedsWant => {
                let Some(value) = value else { continue };
                match &value.kind {
                    ExprKind::Whole(0) | ExprKind::Return(_) => {}
                    _ if Branch::Value(value).is_vague() => is_soft = true,
                    _ => return Readiness::NeedsWant,
                }
            }
        }
    }
    if !has_known {
        Readiness::NeedsWant
    } else if is_soft {
        Readiness::Soft
    } else {
        Readiness::Own
    }
}
