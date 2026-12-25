//! Calls of the SDK that have a name in common, or two parameters of one type

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::time::{Duration, Instant};

use feruscad::{Angle, Drawing, Length, Loop};

use super::{check, refused};
use crate::diagnostic::Code as ErrorCode;
use crate::host::{Function, Registry};
use crate::sdk;
use crate::source::Source;
use crate::types::Type;

/// Each way to write a call of a function
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Form {
    /// `f(a: x, b: y)`
    AllNames,
    /// `f(b: y, a: x)`
    FirstNameLast,
    /// `f(x, b: y)`
    FirstPlain,
    /// `x.f(b: y)`
    Dot,
    /// `f(b: y, x)`
    PlainLast,
    /// `f(x, y)`
    NoNames,
}

const FORMS: [Form; 6] = [
    Form::AllNames,
    Form::FirstNameLast,
    Form::FirstPlain,
    Form::Dot,
    Form::PlainLast,
    Form::NoNames,
];

/// A function of the model with a value for each parameter, which it gives to the call. So the call has to be the one that takes
/// just these types and gives this one
fn line(at: usize, owner: &str, function: &Function, form: Form) -> String {
    let named = |at: usize| format!("{}: v{at}", function.parameters[at].name);
    let all = 0..function.parameters.len();
    let values: Vec<String> = match form {
        Form::AllNames => all.map(named).collect(),
        Form::FirstNameLast => all.skip(1).chain([0]).map(named).collect(),
        Form::FirstPlain => ["v0".to_string()]
            .into_iter()
            .chain(all.skip(1).map(named))
            .collect(),
        Form::Dot => all.skip(1).map(named).collect(),
        Form::PlainLast => all.skip(1).map(named).chain(["v0".to_string()]).collect(),
        Form::NoNames => all.map(|at| format!("v{at}")).collect(),
    };
    let mut text = format!("fn made{at}(");
    for (at, own) in function.parameters.iter().enumerate() {
        _ = write!(text, "v{at}: {}, ", own.ty);
    }
    let owner = if form == Form::Dot { "v0." } else { owner };
    let gives = match &function.result {
        Type::Nothing => String::new(),
        ty => format!(" -> {ty}"),
    };
    let values = values.join(", ");
    _ = writeln!(text, "){gives} {{ {owner}{}({values}) }}", function.name);
    text
}

/// What the checker says about all calls in one form
fn answers<'r>(
    all: &[(String, &'r Function)],
    form: Form,
    registry: &Registry,
) -> Vec<(String, &'r Function, Option<ErrorCode>)> {
    let lines = all.iter().enumerate();
    let mut text: String = lines
        .map(|(at, (owner, function))| line(at, owner, function, form))
        .collect();
    text.push_str("fn build() -> Result<Design> { Err(fault(\"none\")) }\n");
    let written: Vec<String> = text.lines().map(String::from).collect();
    let found = refused(text, registry);
    let all = all.iter().zip(written).enumerate();
    all.map(|(at, ((_, function), line))| (line, *function, found.get(&at).copied()))
        .collect()
}

#[test]
fn every_call_is_found_by_its_values_however_they_are_written() {
    let registry = sdk::registry();
    let functions = registry.functions().iter();
    let functions: Vec<(String, &Function)> = functions
        .filter(|own| !own.parameters.is_empty())
        .map(|own| (String::new(), own))
        .collect();
    let cases = registry.cases();
    let cases: Vec<(String, &Function)> = cases
        .filter(|(_, own)| !own.parameters.is_empty())
        .map(|(ty, own)| (format!("{ty}."), own))
        .collect();
    assert!(functions.len() > 400, "{} functions", functions.len());
    assert!(cases.len() > 40, "{} cases", cases.len());
    let mut wrong = Vec::new();
    // how many calls of each form are taken, and how many are refused
    let mut counts: BTreeMap<Form, (usize, usize)> = BTreeMap::new();
    for form in FORMS {
        let mut found = answers(&functions, form, &registry);
        // nothing stands before the dot of a case
        if form != Form::Dot {
            found.extend(answers(&cases, form, &registry));
        }
        for (line, function, answer) in found {
            let own = &function.parameters;
            let has_twins = own
                .iter()
                .enumerate()
                .any(|(at, one)| own[..at].iter().any(|other| other.ty == one.ty));
            let needs_names = match form {
                Form::AllNames | Form::FirstNameLast | Form::Dot => false,
                Form::FirstPlain | Form::PlainLast => own[0].name_needed,
                Form::NoNames => {
                    has_twins && !function.in_order || own.iter().any(|own| own.name_needed)
                }
            };
            let count = counts.entry(form).or_default();
            match answer {
                None => count.0 += 1,
                Some(_) => count.1 += 1,
            }
            let is_right = match answer {
                None => !needs_names,
                // a value may fit a parameter of a wider type too, so it may need its name where no other has the same type
                Some(ErrorCode::UnnamedArgument) => needs_names || form == Form::NoNames,
                Some(_) => false,
            };
            if !is_right {
                wrong.push(format!("{form:?} {answer:?}: {}", line.trim()));
            }
        }
    }
    println!("{counts:?}");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let (taken, refused) = counts[&Form::NoNames];
    assert!(taken > 200 && refused > 100, "{taken} {refused}");
}

#[test]
fn values_that_fit_two_calls_of_one_name_are_refused_with_both() {
    let mut registry = sdk::registry();
    registry
        .function("notch", "one", ["depth"], |depth: f64| depth)
        .function(
            "notch",
            "two",
            ["count", "width"],
            |count: i64, _: Option<f64>| count as f64,
        );
    let told = |call: &str| {
        let text = format!(
            "let _shown = {call}\nfn build() -> Result<Design> {{ Err(fault(\"none\")) }}\n"
        );
        let source = Source::new("example.fcad", text);
        let problems = check(&source, &registry).problems;
        let errors = problems.into_iter().filter(|own| own.is_error());
        errors
            .map(|own| (own.code, own.hint.unwrap_or_default()))
            .collect::<Vec<_>>()
    };
    assert_eq!(told("notch(0.5)"), []);
    assert_eq!(told("notch(count: 0)"), []);
    assert_eq!(told("notch(depth: 0)"), []);
    let [(code, hint)] = &told("notch(0)")[..] else {
        panic!("{:?}", told("notch(0)"));
    };
    assert_eq!(*code, ErrorCode::CannotInfer);
    assert_eq!(
        hint,
        "write the names, as in `notch(depth: Number) -> Number` or `notch(count: Int, width: Option<Number>) -> Number`"
    );
}

/// The code, the text and the place of all problems of a model with this line, warnings as well
fn told(line: &str) -> Vec<(ErrorCode, String, String)> {
    let text = format!("{line}\nfn build() -> Result<Design> {{ Err(fault(\"none\")) }}\n");
    let source = Source::new("example.fcad", text);
    let problems = check(&source, &sdk::registry()).problems.into_iter();
    problems
        .map(|own| {
            (
                own.code,
                own.message.clone(),
                source.slice(own.span).to_string(),
            )
        })
        .collect()
}

#[test]
fn a_value_that_waits_for_its_type_leaves_the_choice_to_the_others() {
    let wall = "-> Result<Solid> { with_thickness(side:";
    for line in [
        format!("fn made(own: FreeSurface, thin: Bool) {wall} if thin {{ .Back }} else {{ .Front }}, wall: 2mm, own) }}"),
        format!("fn made(own: FreeSurface, thin: Bool) {wall} match thin {{ true => .Back, false => .Front }}, wall: 2mm, own) }}"),
        format!("fn made(own: FreeSurface) {wall} {{ .Back }}, wall: 2mm, own) }}"),
        "fn made(own: Printer) -> Length { gap({ .Sliding }, printer: own) }".into(),
        "fn made(own: Printer, thin: Bool) -> Length { gap(fit: if thin { { .Sliding } } else { .Snug }, own) }".into(),
        "fn made(own: Loop) -> Result<Loop> { moved(by: (1mm, 0mm), own) }".into(),
        "fn made(own: Loop) -> Result<Loop> { turned(angle: { 30deg }, own) }".into(),
        "fn make_solid(own: Solid) -> Solid { own }\nfn made(own: Solid) -> Result<Solid> { moved(by: (0, 0, 0), make_solid(own)) }".into(),
        "fn make_solid(own: Solid) -> Solid { own }\nfn made(own: Solid) -> Result<Solid> { moved(by: dbg((0, 0, 0)), make_solid(own)) }".into(),
        "fn made(ring: Loop, hole: Loop, base: Drawing) -> Result<Drawing> { join(for _ in 0..2 with d = ring { d.cut(hole)? }, base) }".into(),
        "fn made(own: Solid) -> Result<Solid> { moved(for _ in 0..2 with s = own { s }, by: (5mm, 0mm, 0mm)) }".into(),
    ] {
        assert_eq!(told(&line), [], "{line}");
    }
}

#[test]
fn one_loose_value_cannot_fill_two_required_parameters() {
    let mut registry = sdk::registry();
    registry
        .function(
            "span",
            "two lengths and an angle",
            ["first", "second", "turn"],
            |first: Length, second: Length, _: Angle| first + second,
        )
        .function(
            "span",
            "one length and an angle",
            ["first", "turn"],
            |first: Length, _: Angle| first,
        )
        .function(
            "span_opt",
            "two lengths and an optional angle",
            ["first", "second", "turn"],
            |first: Length, second: Length, _: Option<Angle>| first + second,
        )
        .function(
            "span_opt",
            "one length and an angle",
            ["first", "turn"],
            |first: Length, _: Angle| first,
        );
    let check_line = |line: &str| {
        let text = format!("{line}\nfn build() -> Result<Design> {{ Err(fault(\"none\")) }}\n");
        let source = Source::new("example.fcad", text);
        check(&source, &registry)
            .problems
            .into_iter()
            .filter(|own| own.is_error())
            .map(|own| (own.code, own.message))
            .collect::<Vec<_>>()
    };
    assert_eq!(check_line("let _a: Length = span(turn: 10deg, 1mm)"), []);
    assert_eq!(check_line("let _b: Length = span_opt(1mm, 10deg)"), []);
}

#[test]
fn later_arguments_are_checked_before_dropping_widening_calls() {
    let mut registry = sdk::registry();
    registry
        .function(
            "bend",
            "loop with length",
            ["shape", "size"],
            |_: Loop, size: Length| size,
        )
        .function(
            "bend",
            "drawing with angle",
            ["shape", "turn"],
            |_: Drawing, turn: Angle| turn,
        );
    let text = "fn make_angle() -> Angle { 30deg }\nfn made(ring: Loop) -> Angle { bend(ring, make_angle()) }\nfn build() -> Result<Design> { Err(fault(\"none\")) }\n";
    let source = Source::new("example.fcad", text);
    let errors: Vec<_> = check(&source, &registry)
        .problems
        .into_iter()
        .filter(|own| own.is_error())
        .map(|own| (own.code, own.message))
        .collect();
    assert_eq!(errors, []);
}

#[test]
fn the_value_that_a_call_works_on_says_which_one_is_nearest() {
    let part = "fn copied(own: Solid) -> Result<Solid> { Ok(own) }";
    for (line, message, at) in [
        (
            format!(
                "{part}\nfn made(own: Solid) -> Result<Solid> {{ moved(by: 4mm, copied(own)?) }}"
            ),
            "`by` of `moved` is a Move, and this is a Length",
            "4mm",
        ),
        (
            "fn made() -> EdgeFinder { at(place: 4mm, finder: edges()) }".into(),
            "`place` of `at` is a Point3, and this is a Length",
            "4mm",
        ),
    ] {
        let expected = (ErrorCode::TypeMismatch, message.into(), at.into());
        assert_eq!(told(&line), [expected], "{line}");
    }
}

#[test]
fn a_value_of_a_call_is_checked_once() {
    let found = told(
        "fn made() -> FaceFinder { beside(face: { let far: Length = 1deg\nif far > 1mm { faces() } else { faces() } }, finder: 1mm + 2mm) }",
    );
    let mut once = found.clone();
    once.dedup();
    assert_eq!(found, once);
    let units = found.iter().filter(|(.., at)| at == "1deg");
    assert_eq!(units.count(), 1, "{found:#?}");
}

#[test]
fn branches_in_branches_are_looked_at_once() {
    let start = Instant::now();
    let (before, after) = ("if thin { ".repeat(35), " } else { .Snug }".repeat(35));
    let found = told(&format!(
        "fn made(thin: Bool) -> Result<Solid> {{ box(1mm, {before}.Snug{after}, 2mm) }}"
    ));
    let codes: Vec<ErrorCode> = found.iter().map(|(code, ..)| *code).collect();
    assert_eq!(
        codes,
        [ErrorCode::UnnamedArgument, ErrorCode::TypeMismatch],
        "{found:#?}"
    );
    assert_eq!(
        told(&format!(
            "fn made(own: Printer, thin: Bool) -> Length {{ gap({before}.Snug{after}, printer: own) }}"
        )),
        []
    );
    // twice at each level would take longer than anybody waits
    assert!(start.elapsed() < Duration::from_secs(10));
}
