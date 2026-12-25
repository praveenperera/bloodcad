//! Calls of the SDK that have a name in common, or two parameters of one type

use std::collections::BTreeMap;
use std::fmt::Write as _;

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
        let source = Source::new("example.bcad", text);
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
