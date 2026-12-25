//! `match`: what each arm takes, whether all cases have one, and whether each arm is reached

use std::rc::Rc;
use std::slice;

use super::expr::{Branch, Want, same_kind};
use super::{Checked, Checker, Steps, Told, Typed, article};
use crate::asks::given_up;
use crate::diagnostic::{Code as ErrorCode, Diagnostic};
use crate::kinds::{AnyCode, Code, Kind, KindId, Record as RecordValue, Text, Variant, each};
use crate::machine::{Flow, Machine, Raised};
use crate::nearest::nearest;
use crate::place::Place;
use crate::source::Span;
use crate::syntax::{Arm, Expr, Name, Pattern, PatternKind, PatternPart};
use crate::types::{MustUse, Type};

/// Steps of the search for a missing case, which no sensible `match` comes near
const MOST_LOOKS: u32 = 50_000;

/// How a pattern takes a value without a name for it
#[derive(Clone, Debug)]
enum Unnamed {
    /// By a `_` at a place
    Written(Span),
    /// By a case that leaves out one of its fields
    LeftOut(Rc<LeftOut>),
}

/// A field that a pattern does not write, as in `Some => ..` or `.Slot(size, ..)`
#[derive(Debug)]
struct LeftOut {
    /// The name of the case
    span: Span,
    field: Rc<str>,
    /// The same pattern with a name for the field, and with one that gives it up
    named: String,
    given_up: String,
}

impl LeftOut {
    fn new(ty: &Type, case: &Name, fields: &[(Rc<str>, Type)], field: &Rc<str>) -> Self {
        let case_text = written(ty, &case.text);
        let (named, given_up) = if fields.len() == 1 {
            (
                format!("{case_text}({field})"),
                format!("{case_text}(_{field})"),
            )
        } else {
            (
                format!("{case_text}({field}, ..)"),
                format!("{case_text}({field}: _{field}, ..)"),
            )
        };
        Self {
            span: case.span,
            field: Rc::clone(field),
            named,
            given_up,
        }
    }
}

/// A pattern with its type taken into account
#[derive(Clone, Debug)]
enum Pat {
    /// Every value. A name for it has nothing more to say
    Any(Option<Unnamed>),
    Case(usize, Vec<Pat>),
    Truth(bool),
    Whole(i64),
    Text(Rc<str>),
    Either(Vec<Pat>),
}

/// The steps of the first way whose tests all hold
fn first_that_holds<'w>(
    ways: &'w [(Vec<Code<bool>>, Steps)],
    machine: &mut Machine,
) -> Flow<Option<&'w Steps>> {
    'one: for (tests, steps) in ways {
        for test in tests {
            if !test.run(machine)? {
                continue 'one;
            }
        }
        return Ok(Some(steps));
    }
    Ok(None)
}

/// A case of a type with cases: its name and what it holds
type Case = (Rc<str>, Vec<(Rc<str>, Type)>);

/// The cases of an enum, an `Option` or a `Result`
fn cases(ty: &Type) -> Option<Vec<Case>> {
    let one = |name: &str, ty: &Type| (name.into(), vec![("value".into(), ty.clone())]);
    match ty {
        Type::Enum(choice) => Some(
            choice
                .cases
                .iter()
                .map(|case| (Rc::clone(&case.name), case.fields.clone()))
                .collect(),
        ),
        Type::Option(inner) => Some(vec![("None".into(), Vec::new()), one("Some", inner)]),
        Type::Result(inner) => Some(vec![
            one("Ok", inner),
            one("Err", &Type::Geometry(KindId::Fault)),
        ]),
        _ => None,
    }
}

impl Checker<'_> {
    pub(super) fn match_value(
        &mut self,
        value: &Expr,
        arms: &[Arm],
        want: Want<'_>,
        span: Span,
    ) -> Checked {
        let value_span = value.span;
        let whole = want.ty();
        let value = self.value(value);
        self.in_block(|own| {
            let mut around = Steps::default();
            // the value lies in the frame, and patterns look at it there
            let subject = match value {
                Ok(value) => {
                    let ty = value.ty.clone();
                    Ok((ty, own.keep_hidden(value, &mut around).code()))
                }
                Err(Told) => Err(Told),
            };
            let mut patterns: Vec<Option<Pat>> = Vec::new();
            let mut taken: Vec<(Option<Code<bool>>, Steps, Checked)> = Vec::new();
            // the first arm with a type of its own tells the others what is wanted
            let mut wanted = whole.clone();
            let mut vague = Vec::new();
            for arm in arms {
                let (pattern, test, steps, checked) =
                    own.arm(arm, &subject, wanted.as_ref(), want, false);
                // a bare zero says nothing about the others
                if let (Some(Ok(value)), None) = (&checked, &wanted) {
                    wanted = Some(value.ty.clone()).filter(|ty| !ty.is_open());
                }
                patterns.push(pattern);
                match checked {
                    Some(checked) => taken.push((test, steps, checked)),
                    None => {
                        vague.push(taken.len());
                        taken.push((test, steps, Err(Told)));
                    }
                }
            }
            let known = taken.iter().find_map(|(.., checked)| checked.as_ref().ok());
            wanted = wanted.or(known.map(|value| value.ty.clone()));
            for at in vague {
                let (_, test, steps, checked) =
                    own.arm(&arms[at], &subject, wanted.as_ref(), want, true);
                taken[at] = (test, steps, checked.unwrap_or(Err(Told)));
            }
            let subject = subject?.0;
            if let Some(patterns) = patterns.into_iter().collect::<Option<Vec<Pat>>>() {
                own.complete(&subject, &patterns, arms, value_span, span);
            }
            own.taken(arms, taken, whole.as_ref(), around)
        })
    }

    /// Brings the arms to one type, and makes the code that takes one of them
    fn taken(
        &mut self,
        arms: &[Arm],
        taken: Vec<(Option<Code<bool>>, Steps, Checked)>,
        want: Option<&Type>,
        around: Steps,
    ) -> Checked {
        let mut values = Vec::new();
        let mut rest = Vec::new();
        for (test, steps, checked) in taken {
            values.push(checked);
            rest.push((test, steps));
        }
        let values: Vec<Typed> = values.into_iter().collect::<Result<_, _>>()?;
        let branches: Vec<Branch<'_>> = arms.iter().map(|arm| Branch::Value(&arm.value)).collect();
        let fitted = self.fit_branches(values, &branches, want, "every arm")?;
        let Some(ty) = fitted.first().map(|value| value.ty.clone()) else {
            return Err(Told);
        };
        // from the last arm, which needs no test as the patterns are complete, to the first
        let mut code: Option<AnyCode> = None;
        for (at, (value, (test, steps))) in fitted.into_iter().zip(rest).enumerate().rev() {
            let own = steps.before(value.code);
            code = if at + 1 == arms.len() {
                own
            } else {
                otherwise(test, own, code)
            };
            if code.is_none() {
                return Ok(Typed::told(ty));
            }
        }
        Ok(Typed {
            ty,
            code: around.before(code),
        })
    }

    /// One arm in a block of its own. A vague one waits for a second look, and gives no value in the first
    #[allow(
        clippy::type_complexity,
        reason = "the parts go different ways, so a record would only be taken apart"
    )]
    fn arm(
        &mut self,
        arm: &Arm,
        subject: &Result<(Type, AnyCode), Told>,
        want: Option<&Type>,
        end: Want<'_>,
        again: bool,
    ) -> (Option<Pat>, Option<Code<bool>>, Steps, Option<Checked>) {
        let waits = !again && want.is_none() && Branch::Value(&arm.value).is_vague();
        let problems = self.problems.len();
        self.in_block(|own| {
            let mut look = Look {
                tests: Vec::new(),
                steps: Steps::default(),
            };
            let pattern = match subject {
                Ok((ty, code)) => {
                    own.pattern(&arm.pattern, ty, Some(code.clone()), &mut look, true)
                }
                Err(Told) => {
                    own.declare_told(&arm.pattern);
                    None
                }
            };
            if again {
                // the pattern told its problems in the first look
                own.problems.truncate(problems);
            }
            if pattern.is_none() {
                look.steps.broken = true;
            }
            if waits {
                let start = own.body.blocks.last().copied().unwrap_or_default();
                for local in &mut own.body.locals[start..] {
                    local.used = true;
                }
            }
            let value = (!waits).then(|| match want {
                _ if end.ends() => own.end(&arm.value, end),
                Some(ty) => own.hinted(&arm.value, ty),
                None => own.expr(&arm.value, None),
            });
            let tests = look.tests;
            let test = Code::new(move |machine| {
                for test in &tests {
                    if !test.run(machine)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            });
            (pattern, Some(test), look.steps, value)
        })
    }

    /// Makes the names of a pattern known whose value has a problem
    fn declare_told(&mut self, pattern: &Pattern) {
        match &pattern.kind {
            PatternKind::Name(name) => {
                self.declare_broken(name);
            }
            PatternKind::Case { parts, .. } => parts
                .iter()
                .for_each(|part| self.declare_told(&part.pattern)),
            PatternKind::Either(all) => all.iter().for_each(|one| self.declare_told(one)),
            _ => {}
        }
    }

    /// Checks a pattern against a type. `place` is the code that reads the value it looks at
    fn pattern(
        &mut self,
        pattern: &Pattern,
        ty: &Type,
        place: Option<AnyCode>,
        look: &mut Look,
        names: bool,
    ) -> Option<Pat> {
        let mismatch = |own: &mut Self, found: &str| {
            let hint = match cases(ty) {
                Some(cases) => format!(
                    "write a case: {}",
                    cases
                        .iter()
                        .map(|(name, _)| written(ty, name))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                None if ty.dimension().is_some() && *ty != Type::Whole => {
                    "compare sizes with `if`".to_string()
                }
                None => format!("write a pattern for {}, or `_`", article(ty)),
            };
            own.tell(
                Diagnostic::new(
                    ErrorCode::TypeMismatch,
                    pattern.span,
                    format!(
                        "the value is {}, and this pattern takes {found}",
                        article(ty)
                    ),
                )
                .mismatch(ty.to_string(), found)
                .hint(hint),
            );
        };
        match &pattern.kind {
            PatternKind::Broken => None,
            PatternKind::Any => Some(Pat::Any(Some(Unnamed::Written(pattern.span)))),
            PatternKind::Name(name) => {
                if !names {
                    self.tell(
                        Diagnostic::new(
                            ErrorCode::UnexpectedToken,
                            name.span,
                            "patterns with `|` between them cannot name values",
                        )
                        .hint("write an arm for each"),
                    );
                    return None;
                }
                let value = Typed {
                    ty: ty.clone(),
                    code: place,
                };
                self.keep(name, value, &mut look.steps);
                Some(Pat::Any(None))
            }
            PatternKind::Bool(value) => {
                if *ty != Type::Truth {
                    mismatch(self, "true or false");
                    return None;
                }
                let value = *value;
                look.tests.extend(
                    place
                        .and_then(bool::known)
                        .map(|place| place.map(move |own| own == value)),
                );
                Some(Pat::Truth(value))
            }
            PatternKind::Whole(value) => {
                if *ty != Type::Whole {
                    mismatch(self, "a whole number");
                    return None;
                }
                let value = *value;
                look.tests.extend(
                    place
                        .and_then(i64::known)
                        .map(|place| place.map(move |own| own == value)),
                );
                Some(Pat::Whole(value))
            }
            PatternKind::Text(letters) => {
                if *ty != Type::Text {
                    mismatch(self, "a text");
                    return None;
                }
                let letters: Rc<str> = letters.as_str().into();
                let own = Text::of_source(&letters);
                let pattern_span = pattern.span;
                let place = place.and_then(Text::known);
                look.tests.extend(place.map(|place| {
                    Code::new(move |machine: &mut Machine| {
                        place.run(machine)?.is_same(&own, machine, pattern_span)
                    })
                }));
                Some(Pat::Text(letters))
            }
            PatternKind::Either(all) => {
                let mut pats = Vec::new();
                let mut inside: Vec<(Vec<Code<bool>>, Steps)> = Vec::new();
                for one in all {
                    let mut inner = Look {
                        tests: Vec::new(),
                        steps: Steps::default(),
                    };
                    pats.push(self.pattern(one, ty, place.clone(), &mut inner, false)?);
                    inside.push((inner.tests, inner.steps));
                }
                let inside = Rc::new(inside);
                let ways = Rc::clone(&inside);
                look.tests.push(Code::new(move |machine| {
                    Ok(first_that_holds(&ways, machine)?.is_some())
                }));
                // none of them names a value, so their steps only give up what a `_` stands for
                if inside.iter().any(|(_, steps)| !steps.run.is_empty()) {
                    look.steps.run.push(Rc::new(
                        move |machine: &mut Machine| match first_that_holds(&inside, machine)? {
                            Some(steps) => steps.around(machine, |_| Ok(())),
                            None => Ok(()),
                        },
                    ));
                }
                Some(Pat::Either(pats))
            }
            PatternKind::Case {
                ty: named,
                case,
                parts,
                open,
            } => {
                let Some(all) = cases(ty) else {
                    if self.registry.cases_of(ty).next().is_some() {
                        let problem = Diagnostic::new(
                            ErrorCode::TypeMismatch,
                            pattern.span,
                            format!(
                                "the cases of {} can be made, but not looked at",
                                article(ty)
                            ),
                        );
                        self.tell(problem.hint(
                            "take an `enum` of the model, and make the value from its cases",
                        ));
                        return None;
                    }
                    mismatch(self, "a case");
                    return None;
                };
                if let Some(named) = named
                    && *named.text != *ty.to_string()
                {
                    self.tell(
                        Diagnostic::new(
                            ErrorCode::TypeMismatch,
                            named.span,
                            format!("the value is {}", article(ty)),
                        )
                        .mismatch(ty.to_string(), &*named.text)
                        .hint(format!("write `{}`", written(ty, &case.text))),
                    );
                    return None;
                }
                let Some(tag) = all.iter().position(|(name, _)| *name == case.text) else {
                    let names = all.iter().map(|(name, _)| &**name);
                    let hint = match nearest(&case.text, names.clone()) {
                        Some(near) => format!("write `{}`", written(ty, near)),
                        None => format!("the cases are {}", names.collect::<Vec<_>>().join(", ")),
                    };
                    self.tell(
                        Diagnostic::new(
                            ErrorCode::UnknownCase,
                            case.span,
                            format!("{ty} has no case `{}`", case.text),
                        )
                        .hint(hint),
                    );
                    return None;
                };
                let place = place.and_then(Variant::known);
                look.tests.extend(
                    place
                        .clone()
                        .map(|place| place.map(move |own| own.tag == tag)),
                );
                if matches!(ty, Type::Result(_)) && tag == Variant::ERR {
                    // the arm answers for the failure, also with `Err(_)`
                    look.steps.drop_value(place.clone().map(|place| {
                        Kind::any(Code::<()>::new(move |machine| {
                            place.run(machine)?.only::<Raised>()?.mark_answered();
                            Ok(())
                        }))
                    }));
                }
                let fields = &all[tag].1;
                let inside: Option<Code<RecordValue>> =
                    place.map(|place| place.map(|own| own.fields));
                let parts = self.case_parts(case, fields, parts, *open)?;
                let named = parts.iter().enumerate();
                let named = named.filter_map(|(at, part)| part.map(|_| at));
                self.looks_into(ty, tag, named);
                let types: Vec<Type> = fields.iter().map(|(_, ty)| ty.clone()).collect();
                let mut pats = Vec::new();
                for (at, part) in parts.into_iter().enumerate() {
                    let field = Place::of_field(&types, at).zip(inside.clone());
                    let place = field.map(|(place, inside)| place.of_record(inside));
                    pats.push(match part {
                        Some(part) => {
                            // a `_` for the whole value stands for all other cases, and one in here for this very value
                            if matches!(part.kind, PatternKind::Any)
                                && types[at].must_use().is_some()
                                && let Some(place) = place.clone()
                            {
                                let place = given_up(&types[at], place, part.span);
                                look.steps.drop_value(Some(place));
                            }
                            self.pattern(part, &types[at], place, look, names)?
                        }
                        // the name of the field says already that nobody has to use it
                        None if fields[at].0.starts_with('_') => Pat::Any(None),
                        None => {
                            let own = LeftOut::new(ty, case, fields, &fields[at].0);
                            Pat::Any(Some(Unnamed::LeftOut(Rc::new(own))))
                        }
                    });
                }
                Some(Pat::Case(tag, pats))
            }
        }
    }

    /// Which part of a pattern belongs to which field of its case
    fn case_parts<'p>(
        &mut self,
        case: &Name,
        fields: &[(Rc<str>, Type)],
        parts: &'p [PatternPart],
        open: bool,
    ) -> Option<Vec<Option<&'p Pattern>>> {
        let mut taken: Vec<Option<&Pattern>> = vec![None; fields.len()];
        let names = || {
            fields
                .iter()
                .map(|(name, _)| name.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        };
        for (at, part) in parts.iter().enumerate() {
            // a name stands for the field that is named like it, and a single field may get any name
            let name = part.field.as_ref().or(match &part.pattern.kind {
                PatternKind::Name(name) if fields.len() > 1 => Some(name),
                _ => None,
            });
            let field = match name {
                Some(name) => fields.iter().position(|(own, _)| *own == name.text),
                None if fields.len() == 1 && at == 0 => Some(0),
                None => None,
            };
            let Some(field) = field else {
                let hint = if fields.is_empty() {
                    format!("write `.{}` alone", case.text)
                } else {
                    format!(
                        "write `.{}({})`, or `field: pattern` for another name",
                        case.text,
                        names()
                    )
                };
                let span = name.map_or(part.pattern.span, |name| name.span);
                self.tell(
                    Diagnostic::new(
                        ErrorCode::UnknownField,
                        span,
                        format!(
                            "`{}` holds {}",
                            case.text,
                            if fields.is_empty() {
                                "nothing".to_string()
                            } else {
                                names()
                            }
                        ),
                    )
                    .hint(hint),
                );
                return None;
            };
            if taken[field].replace(&part.pattern).is_some() {
                self.tell(
                    Diagnostic::new(
                        ErrorCode::DuplicateName,
                        part.pattern.span,
                        format!("`{}` is taken twice", fields[field].0),
                    )
                    .hint("leave one of them out"),
                );
                return None;
            }
        }
        // a case without brackets asks for nothing of what it holds
        if !open && !parts.is_empty() && taken.iter().any(Option::is_none) {
            let missing: Vec<&str> = fields
                .iter()
                .zip(&taken)
                .filter(|(_, taken)| taken.is_none())
                .map(|((name, _), _)| &**name)
                .collect();
            let problem = Diagnostic::new(
                ErrorCode::MissingArgument,
                case.span,
                format!("the pattern leaves out {}", missing.join(", ")),
            );
            self.tell(problem.hint("add it, or `..` for all that you do not need"));
            return None;
        }
        Some(taken)
    }

    /// Refuses a `_` and a part that is left out where they take a failure which no arm before has named, and for a part that is left out
    /// also a fit or a requirement. Fails if there is too much to look through
    fn hides_what_counts(
        &mut self,
        ty: &Type,
        above: &[Vec<&Pat>],
        pattern: &Pat,
        looks: &mut u32,
    ) -> Result<(), TooLong> {
        let mut all = Vec::new();
        wildcards(pattern, ty, &|own| own, &[], &mut all);
        for own in all {
            let mut rows = above.to_vec();
            rows.extend(own.before.iter().map(|before| vec![before]));
            for (what, held) in &own.held {
                match missing(slice::from_ref(ty), &rows, &[held], looks) {
                    Search::Nothing => continue,
                    Search::TooLong => return Err(TooLong),
                    Search::Found(_) => {}
                }
                // the arm answers for what it takes, so the declaration of the field does not have to
                self.reads_all(ty, held);
                self.tell(own.problem(*what, held, ty));
                break;
            }
        }
        Ok(())
    }

    /// Notes that an arm has looked at the fields on the way to a failure
    fn reads_all(&mut self, ty: &Type, pattern: &Pat) {
        if let (Pat::Case(tag, parts), Some(all)) = (pattern, cases(ty)) {
            self.looks_into(ty, *tag, 0..parts.len());
            for (part, (_, ty)) in parts.iter().zip(&all[*tag].1) {
                self.reads_all(ty, part);
            }
        }
    }

    fn too_many_cases(&mut self, span: Span) {
        let message = "this `match` has too many cases to look through";
        self.tell(
            Diagnostic::new(ErrorCode::TooDeep, span, message)
                .hint("look at one part after the other, or add an arm `_ => ..` for the rest"),
        );
    }

    /// Finds cases without an arm, and arms that are never reached. Every way out without a problem has looked at all cases, as the
    /// last arm runs without a test
    fn complete(&mut self, ty: &Type, patterns: &[Pat], arms: &[Arm], value: Span, span: Span) {
        let mut looks = 0;
        let mut rows: Vec<Vec<&Pat>> = Vec::new();
        for (at, pattern) in patterns.iter().enumerate() {
            let row = vec![pattern];
            match missing(slice::from_ref(ty), &rows, &row, &mut looks) {
                Search::Found(_) => {
                    if self
                        .hides_what_counts(ty, &rows, pattern, &mut looks)
                        .is_err()
                    {
                        return self.too_many_cases(span);
                    }
                    rows.push(row);
                }
                Search::Nothing => {
                    let problem = Diagnostic::new(
                        ErrorCode::UnreachableArm,
                        arms[at].pattern.span,
                        "the arms above take all that this one could",
                    );
                    self.tell(problem.hint("leave it out, or move it up"));
                }
                Search::TooLong => return self.too_many_cases(span),
            }
        }
        let any = Pat::Any(None);
        let mut witnesses: Vec<Pat> = Vec::new();
        while witnesses.len() < 6 {
            let mut all = rows.clone();
            all.extend(witnesses.iter().map(|own| vec![own]));
            match missing(slice::from_ref(ty), &all, &[&any], &mut looks) {
                Search::Found(mut found) => match found.pop() {
                    Some(witness) if !matches!(witness, Pat::Any(_)) => witnesses.push(witness),
                    // everything is missing, or an endless type such as a number
                    _ => {
                        witnesses.push(Pat::Any(None));
                        break;
                    }
                },
                // one missing case is enough to tell
                Search::TooLong if witnesses.is_empty() => return self.too_many_cases(span),
                Search::TooLong => break,
                Search::Nothing if witnesses.is_empty() => return,
                Search::Nothing => break,
            }
        }
        let shown: Vec<String> = witnesses.iter().map(|own| print(own, ty)).collect();
        let what = if shown.len() == 1 {
            "a case has"
        } else {
            "some cases have"
        };
        let arms_to_add = shown
            .iter()
            .map(|one| format!("`{one} => ..`"))
            .collect::<Vec<_>>()
            .join(", ");
        let arms_to_add = if shown.len() > MOST_ARMS_SHOWN {
            "an arm for each that matters here, and `_ => ..` for the others".to_string()
        } else {
            arms_to_add
        };
        let problem = Diagnostic::new(
            ErrorCode::MissingArm,
            value,
            format!("{what} no arm: {}", shown.join(", ")),
        )
        .mismatch(
            "an arm for every case",
            format!("none for {}", shown.join(", ")),
        );
        let end = Span {
            start: span.end.saturating_sub(1),
            end: span.end,
        };
        self.tell(
            problem
                .note(end, "add it before this bracket")
                .hint(format!("add {arms_to_add}")),
        );
    }
}

/// A search that would take too long
struct TooLong;

/// A part of a pattern without a name, over values that can hold something that has to be used
struct Wildcard {
    unnamed: Unnamed,
    /// What the same pattern takes before it, as in `Err(_) | _`
    before: Vec<Pat>,
    /// The whole pattern with each value that counts in the place of this part
    held: Vec<(MustUse, Pat)>,
}

impl Wildcard {
    fn problem(&self, what: MustUse, held: &Pat, ty: &Type) -> Diagnostic {
        let (span, message) = match (&self.unnamed, what) {
            (Unnamed::Written(span), _) => (
                *span,
                "a failure can end here, and nobody would hear of it".to_string(),
            ),
            (Unnamed::LeftOut(own), MustUse::Failure) => (
                own.span,
                format!(
                    "a failure can end in `{}`, which this leaves out, and nobody would hear of it",
                    own.field
                ),
            ),
            (Unnamed::LeftOut(own), MustUse::Ask) => (
                own.span,
                format!(
                    "`{}`, which this leaves out, asks something of a part, and no design is checked for it here",
                    own.field
                ),
            ),
        };
        let found = match &self.unnamed {
            Unnamed::Written(_) => "_".to_string(),
            Unnamed::LeftOut(own) => format!("nothing of `{}`", own.field),
        };
        let (expected, cure) = match (what, spelled(held, ty)) {
            (MustUse::Failure, (named, true)) => (
                "a pattern that names the failure",
                format!("name it before: `{named} => ..` says what to do then"),
            ),
            (MustUse::Failure, (_, false)) => (
                "a pattern that names the failure",
                "take the value with a name, and look at each step in it".to_string(),
            ),
            (MustUse::Ask, _) => (
                "a name for what it asks",
                match &self.unnamed {
                    Unnamed::LeftOut(own) => {
                        format!("write `{}` and hand it on to `design`", own.named)
                    }
                    Unnamed::Written(_) => "hand it on to `design`".to_string(),
                },
            ),
        };
        let way_out = match (&self.unnamed, what) {
            (Unnamed::Written(_), _) => {
                "A name such as `_other` in its place says that a failure does not matter"
                    .to_string()
            }
            (Unnamed::LeftOut(own), MustUse::Failure) => {
                format!("`{}` says that a failure does not matter", own.given_up)
            }
            (Unnamed::LeftOut(own), MustUse::Ask) => {
                format!("`{}` says that it does not have to hold", own.given_up)
            }
        };
        Diagnostic::new(ErrorCode::MustBeUsed, span, message)
            .mismatch(expected, found)
            .hint(format!("{cure}. {way_out}"))
    }
}

/// Finds each part without a name that could take something that has to be used. `around` puts a pattern back into the whole one
fn wildcards(
    pattern: &Pat,
    ty: &Type,
    around: &dyn Fn(Pat) -> Pat,
    before: &[Pat],
    out: &mut Vec<Wildcard>,
) {
    match pattern {
        Pat::Any(Some(unnamed)) => {
            // whoever writes `_` gives up what a part is asked
            let whats: &[MustUse] = match unnamed {
                Unnamed::Written(_) => &[MustUse::Failure],
                Unnamed::LeftOut(_) => &[MustUse::Failure, MustUse::Ask],
            };
            let held = whats.iter().flat_map(|&what| {
                holding(ty, what)
                    .into_iter()
                    .map(move |own| (what, around(own)))
            });
            let held: Vec<(MustUse, Pat)> = held.collect();
            if !held.is_empty() {
                out.push(Wildcard {
                    unnamed: unnamed.clone(),
                    before: before.to_vec(),
                    held,
                });
            }
        }
        Pat::Case(tag, parts) => {
            let Some(all) = cases(ty) else { return };
            for (at, (part, (_, ty))) in parts.iter().zip(&all[*tag].1).enumerate() {
                let put_back = |own: Pat| {
                    let mut parts = parts.clone();
                    parts[at] = own;
                    around(Pat::Case(*tag, parts))
                };
                wildcards(part, ty, &put_back, before, out);
            }
        }
        Pat::Either(all) => {
            let mut before = before.to_vec();
            for one in all {
                wildcards(one, ty, around, &before, out);
                before.push(around(one.clone()));
            }
        }
        _ => {}
    }
}

/// One pattern for each place where a value of this type can hold something that has to be used
fn holding(ty: &Type, what: MustUse) -> Vec<Pat> {
    if !ty.holds(what) {
        return Vec::new();
    }
    let Some(all) = cases(ty) else {
        // a pattern does not look into a list or a record
        return vec![Pat::Any(None)];
    };
    let mut found = Vec::new();
    if what == MustUse::Failure && matches!(ty, Type::Result(_)) {
        found.push(Pat::Case(Variant::ERR, vec![Pat::Any(None)]));
    }
    for (tag, (_, fields)) in all.iter().enumerate() {
        for (at, (_, ty)) in fields.iter().enumerate() {
            for own in holding(ty, what) {
                let mut parts = vec![Pat::Any(None); fields.len()];
                parts[at] = own;
                found.push(Pat::Case(tag, parts));
            }
        }
    }
    found
}

/// A pattern as a model would write it, and whether it names the failure itself
fn spelled(pattern: &Pat, ty: &Type) -> (String, bool) {
    let (Pat::Case(tag, parts), Some(all)) = (pattern, cases(ty)) else {
        return ("_".to_string(), false);
    };
    let (name, fields) = &all[*tag];
    let is_error = matches!(ty, Type::Result(_)) && *tag == Variant::ERR;
    let mut names_it = is_error;
    let mut written_parts = Vec::new();
    for (part, (name, ty)) in parts.iter().zip(fields) {
        let (text, inside) = spelled(part, ty);
        names_it |= inside;
        if fields.len() == 1 {
            written_parts.push(text);
        } else if !matches!(part, Pat::Any(_)) {
            written_parts.push(format!("{name}: {text}"));
        }
    }
    if fields.len() > 1 {
        written_parts.push("..".to_string());
    }
    let text = format!("{}({})", written(ty, name), written_parts.join(", "));
    (text, names_it)
}

/// With more missing arms than this, an arm for the rest is what a model wants
const MOST_ARMS_SHOWN: usize = 3;

/// What the arms before one do to the frame, and what they ask
struct Look {
    tests: Vec<Code<bool>>,
    steps: Steps,
}

fn otherwise(
    test: Option<Code<bool>>,
    own: Option<AnyCode>,
    rest: Option<AnyCode>,
) -> Option<AnyCode> {
    let (test, rest) = (test?, rest?);
    each!(own?, own => {
        let rest = same_kind(&own, rest)?;
        Some(Kind::any(Code::new(move |machine| if test.run(machine)? { own.run(machine) } else { rest.run(machine) })))
    })
}

fn written(ty: &Type, case: &str) -> String {
    if matches!(ty, Type::Enum(_)) {
        format!(".{case}")
    } else {
        case.to_string()
    }
}

fn print(pattern: &Pat, ty: &Type) -> String {
    match pattern {
        Pat::Case(tag, parts) => {
            let Some(all) = cases(ty) else {
                return "_".to_string();
            };
            let (name, fields) = &all[*tag];
            let name = written(ty, name);
            if parts.is_empty() {
                return name;
            }
            if parts.iter().all(|part| matches!(part, Pat::Any(_))) {
                let names: Vec<&str> = fields.iter().map(|(name, _)| &**name).collect();
                return format!("{name}({})", names.join(", "));
            }
            let parts: Vec<String> = parts
                .iter()
                .zip(fields)
                .map(|(part, (name, ty))| {
                    if fields.len() == 1 {
                        print(part, ty)
                    } else {
                        format!("{name}: {}", print(part, ty))
                    }
                })
                .collect();
            format!("{name}({})", parts.join(", "))
        }
        Pat::Truth(value) => value.to_string(),
        Pat::Whole(value) => value.to_string(),
        Pat::Text(value) => format!("{value:?}"),
        Pat::Any(_) | Pat::Either(_) => "_".to_string(),
    }
}

/// The end of a search for a value that one row takes and the rows above do not
enum Search {
    Found(Vec<Pat>),
    Nothing,
    TooLong,
}

/// Searches for values, one for each type, that `row` takes and no row of `above` does
fn missing(types: &[Type], above: &[Vec<&Pat>], row: &[&Pat], looks: &mut u32) -> Search {
    *looks += 1 + above.len() as u32 / 16;
    if *looks > MOST_LOOKS {
        return Search::TooLong;
    }
    let ([ty, rest_types @ ..], [first, rest @ ..]) = (types, row) else {
        return if above.is_empty() {
            Search::Found(Vec::new())
        } else {
            Search::Nothing
        };
    };
    // rows whose first pattern is one of several stand for one row each
    let above: Vec<Vec<&Pat>> = above.iter().flat_map(|row| spread(row)).collect();
    if let Pat::Either(all) = first {
        for one in all {
            let mut row: Vec<&Pat> = vec![one];
            row.extend(rest);
            match missing(types, &above, &row, looks) {
                Search::Nothing => {}
                other => return other,
            }
        }
        return Search::Nothing;
    }
    // each head that the first place can have, with the types of what it holds
    let heads: Vec<(Pat, Vec<Type>)> = match first {
        Pat::Any(_) => match (cases(ty), ty) {
            (Some(all), _) => all
                .into_iter()
                .enumerate()
                .map(|(tag, (_, fields))| {
                    (
                        Pat::Case(tag, Vec::new()),
                        fields.into_iter().map(|(_, ty)| ty).collect(),
                    )
                })
                .collect(),
            (None, Type::Truth) => vec![
                (Pat::Truth(true), Vec::new()),
                (Pat::Truth(false), Vec::new()),
            ],
            // endless types: only `_` takes all of them
            _ => Vec::new(),
        },
        Pat::Case(tag, _) => {
            let fields = cases(ty)
                .and_then(|mut all| (*tag < all.len()).then(|| all.swap_remove(*tag).1))
                .unwrap_or_default();
            vec![(
                Pat::Case(*tag, Vec::new()),
                fields.into_iter().map(|(_, ty)| ty).collect(),
            )]
        }
        other => vec![((*other).clone(), Vec::new())],
    };
    // no row looks at this place, so its value does not matter
    let nobody_looks =
        matches!(first, Pat::Any(_)) && above.iter().all(|row| matches!(row[0], Pat::Any(_)));
    if heads.is_empty() || nobody_looks {
        let above: Vec<Vec<&Pat>> = above
            .iter()
            .filter(|row| matches!(row[0], Pat::Any(_)))
            .map(|row| row[1..].to_vec())
            .collect();
        return match missing(rest_types, &above, rest, looks) {
            Search::Found(mut found) => {
                found.insert(0, Pat::Any(None));
                Search::Found(found)
            }
            other => other,
        };
    }
    for (head, fields) in heads {
        let above: Vec<Vec<&Pat>> = above
            .iter()
            .filter_map(|row| inside(&head, fields.len(), row))
            .collect();
        let Some(row) = inside(&head, fields.len(), row) else {
            continue;
        };
        let count = fields.len();
        let types: Vec<Type> = fields
            .into_iter()
            .chain(rest_types.iter().cloned())
            .collect();
        match missing(&types, &above, &row, looks) {
            Search::Found(mut found) => {
                let rest = found.split_off(count);
                let head = if let Pat::Case(tag, _) = head {
                    Pat::Case(tag, found)
                } else {
                    head
                };
                return Search::Found([head].into_iter().chain(rest).collect());
            }
            Search::Nothing => {}
            Search::TooLong => return Search::TooLong,
        }
    }
    Search::Nothing
}

fn spread<'p>(row: &[&'p Pat]) -> Vec<Vec<&'p Pat>> {
    match row[0] {
        Pat::Either(all) => all
            .iter()
            .flat_map(|one| {
                let mut own = vec![one];
                own.extend(&row[1..]);
                spread(&own)
            })
            .collect(),
        _ => vec![row.to_vec()],
    }
}

/// The row behind a head, if its first pattern takes that head
fn inside<'p>(head: &Pat, count: usize, row: &[&'p Pat]) -> Option<Vec<&'p Pat>> {
    let mut own: Vec<&Pat> = match (row[0], head) {
        (Pat::Any(_), _) => vec![&Pat::Any(None); count],
        (Pat::Case(tag, parts), Pat::Case(other, _)) if tag == other => parts.iter().collect(),
        (Pat::Truth(a), Pat::Truth(b)) if a == b => Vec::new(),
        (Pat::Whole(a), Pat::Whole(b)) if a == b => Vec::new(),
        (Pat::Text(a), Pat::Text(b)) if a == b => Vec::new(),
        _ => return None,
    };
    own.extend(&row[1..]);
    Some(own)
}
