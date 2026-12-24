//! A step that failed in a run, and that nothing answered, is told at its end. The files are written all the same, unless it was a check
//! such as `ensure`, which has nothing else to tell than that the model is wrong

use bloodcad_lang::source::Source;
use bloodcad_lang::{Limits, Outcome};

use crate::model::{around, run_with};

const STEPS: &str = "fn bad() -> Result<Solid> { box(width: 0mm, depth: 1mm, height: 1mm, center: (0mm, 0mm, 0mm)) }
fn good() -> Result<Solid> { box(width: 1mm, depth: 1mm, height: 1mm, center: (0mm, 0mm, 0mm)) }
fn on(own: Result<Solid>) -> Result<Solid> { own? }
struct Kept { size: Length, _made: List<Result<Solid>> }
fn size_of(_made: Result<Solid>) -> Length { 1mm }
";

fn made(items: &str, lines: &str) -> (Source, Outcome) {
    let source = Source::new(
        "example.bcad",
        around(&format!(
            "{STEPS}{items}\nfn answers() -> Result<()> {{\n{lines}\n}}\n"
        ))
        .replace(
            "fn example() -> Result<()> {",
            "fn example() -> Result<()> {\nanswers()?",
        ),
    );
    let outcome = run_with(&source, &[]);
    (source, outcome)
}

/// Place and text of each warning of a run that makes its design
fn warnings(items: &str, lines: &str) -> Vec<(String, String)> {
    let (source, outcome) = made(items, lines);
    let problems = &outcome.checked.problems;
    let texts: Vec<String> = problems.iter().map(|own| own.render(&source)).collect();
    assert!(outcome.design.is_some(), "{lines}\n{}", texts.join("\n"));
    problems
        .iter()
        .zip(texts)
        .map(|(own, text)| {
            assert_eq!(own.code_text(), "unanswered_failure", "{text}");
            assert!(!own.is_error(), "{text}");
            (source.slice(own.span).to_string(), text)
        })
        .collect()
}

const HOLLOW: &str = "box(width: 0mm, depth: 1mm, height: 1mm, center: (0mm, 0mm, 0mm))";

#[test]
fn a_failure_that_no_line_answers_is_told_after_the_run() {
    for (items, lines, words) in [
        // the `?` inside of a function answers only up to its caller
        (
            "",
            "let r = bad()\nlet v = if 1 > 2 { r?.volume() } else { 1mm3 }\ndbg(v)",
            "nothing answered it",
        ),
        (
            "",
            "let r = [on(bad()), on(bad())]\nlet v = if 1 > 2 { r[0]?.volume() } else { 1mm3 }\ndbg(v)",
            "The same place failed once more",
        ),
        (
            "fn two(own: Result<Solid>) -> Result<Solid> { on(own)? }\nfn three(own: Result<Solid>) -> Result<Solid> { two(own)? }",
            "let r = three(bad())\nlet v = if 1 > 2 { r?.volume() } else { 1mm3 }\ndbg(v)",
            "in `three`, called here",
        ),
        // the line does not run
        (
            "",
            "let r = bad()\nfor _i in 0..0 { dbg(r?.volume()) }",
            "nothing answered it",
        ),
        (
            "",
            "let r = bad()\nlet is_large = 1 > 2 && r?.volume() > 1mm3\ndbg(is_large)",
            "nothing answered it",
        ),
        (
            "",
            "let r = bad()\nlet v = match 1 { 2 => r?.volume(), _ => 1mm3 }\ndbg(v)",
            "nothing answered it",
        ),
        // another element
        (
            "",
            "let all = [bad(), good()]\ndbg(all[1]?.volume())",
            "nothing answered it",
        ),
        (
            "",
            "let all = [[good()], [good(), bad()]]\ndbg(all[1][0]?.volume())",
            "nothing answered it",
        ),
        // looked at, and made a value again
        (
            "fn again() -> Result<Solid> { match bad() { Ok(own) => own, Err(fault) => return Err(fault) } }",
            "let r = again()\nlet v = if 1 > 2 { r?.volume() } else { 1mm3 }\ndbg(v)",
            "in `again`, called here",
        ),
        (
            "",
            "let r = dbg(bad())\nif 1 > 2 { dbg(r?.volume()) }",
            "it was printed, but never answered",
        ),
    ] {
        let found = warnings(items, lines);
        assert_eq!(found.len(), 1, "{lines}\n{found:?}");
        let (place, text) = &found[0];
        assert_eq!(place, HOLLOW, "{text}");
        assert!(text.contains(words), "{text}");
        let first = text.lines().next().unwrap_or_default();
        assert!(first.contains("has no size"), "it says why: {text}");
    }
}

#[test]
fn an_answered_failure_is_not_told() {
    for (items, lines) in [
        (
            "",
            "let r = bad()\ndbg(match r { Ok(own) => own.volume(), Err(_) => 1mm3 })",
        ),
        (
            "",
            "let r = bad()\ndbg(match r { Ok(own) => own.volume(), Err(fault) => { dbg(fault.reason)\n1mm3 } })",
        ),
        (
            "",
            "let r = Some(bad())\ndbg(match r { None | Some(Err(_)) => 0, Some(_) => 1 })",
        ),
        (
            "",
            "let r = on(on(bad()))\ndbg(match r { Ok(own) => own.volume(), _other => 1mm3 })",
        ),
        ("", "let _r = bad()"),
        ("", "let _ = [[bad()], [good(), bad()]]"),
        ("", "let (size, _) = (1mm, bad())\ndbg(size)"),
        ("", "for _ in [bad(), bad()] { dbg(1) }"),
        (
            "",
            "let kept = Kept(size: 1mm, _made: [good(), bad()])\ndbg(kept.size)",
        ),
        ("", "dbg(size_of(bad()))"),
        (
            "",
            "for i in 0..3 { dbg(match box(width: i * 1mm, depth: 1mm, height: 1mm, center: (0mm, 0mm, 0mm)) { Ok(own) => own.volume(), Err(_) => 0mm3 }) }",
        ),
    ] {
        let found = warnings(items, lines);
        assert!(found.is_empty(), "{lines}\n{found:?}");
    }

    // by `?` up to `build`, which tells it as the error of the run
    let (source, outcome) = made("", "let r = on(bad())\ndbg(r?.volume())");
    let problems = &outcome.checked.problems;
    let texts: Vec<String> = problems.iter().map(|own| own.render(&source)).collect();
    assert_eq!(problems.len(), 1, "{texts:?}");
    assert!(
        problems[0].is_error() && outcome.design.is_none(),
        "{texts:?}"
    );
}

/// Place and text of each error of a run that comes to its end and makes no design, as checks failed
fn failed_checks(items: &str, lines: &str) -> Vec<(String, String)> {
    let (source, outcome) = made(items, lines);
    let problems = &outcome.checked.problems;
    let texts: Vec<String> = problems.iter().map(|own| own.render(&source)).collect();
    assert!(outcome.design.is_none(), "{lines}\n{}", texts.join("\n"));
    problems
        .iter()
        .zip(texts)
        .filter(|(own, _)| own.is_error())
        .map(|(own, text)| {
            assert_eq!(own.code_text(), "unanswered_check", "{text}");
            (source.slice(own.span).to_string(), text)
        })
        .collect()
}

#[test]
fn a_failed_check_that_no_line_answers_leaves_no_design() {
    const THIN: &str = "ensure(1mm > 2mm, \"the wall is too thin\")";
    for (items, lines, words) in [
        // one element of a list
        (
            "",
            "let checks = [ensure(1mm > 2mm, \"the wall is too thin\"), ensure(3mm > 2mm, \"the lid is too thin\")]\nchecks[1]?",
            "error[unanswered_check]: this check failed, and nothing answered it: the wall is too thin",
        ),
        // a function that ended before the look
        (
            "fn wall() -> Result<Length> {
    let thick = ensure(1mm > 2mm, \"the wall is too thin\")
    if 2 > 1 { return 1mm }
    thick?
    2mm
}",
            "dbg(wall()?)",
            "nothing answered it: the wall is too thin",
        ),
        // a branch that is not taken
        (
            "",
            "let thick = ensure(1mm > 2mm, \"the wall is too thin\")\nif 1 > 2 { thick? }",
            "nothing answered it",
        ),
        // a loop up to a smaller count
        (
            "",
            "let checks = for i in 0..=2 { if i < 2 { ensure(true, \"no\") } else { ensure(1mm > 2mm, \"the wall is too thin\") } }
for i in 0..2 { checks[i]? }",
            "nothing answered it",
        ),
        // a function that gives no value is a check as well, and so is a step in it
        (
            "fn thick() -> Result<()> { ensure(1mm > 2mm, \"the wall is too thin\")? }",
            "let own = thick()\nif 1 > 2 { own? }",
            "in `thick`, called here",
        ),
        // `_` alone says that this line does not need it
        (
            "",
            "let _ = ensure(1mm > 2mm, \"the wall is too thin\")",
            "A name such as `_fits` says that it does not matter, which `_` alone does not",
        ),
        (
            "",
            "for _ in [ensure(1mm > 2mm, \"the wall is too thin\")] { dbg(1) }",
            "nothing answered it",
        ),
        (
            "",
            "let (size, _) = (1mm, ensure(1mm > 2mm, \"the wall is too thin\"))\ndbg(size)",
            "nothing answered it",
        ),
        (
            "fn size(_: Result<()>) -> Length { 1mm }",
            "dbg(size(ensure(1mm > 2mm, \"the wall is too thin\")))",
            "nothing answered it",
        ),
        (
            "",
            "let own = dbg(ensure(1mm > 2mm, \"the wall is too thin\"))\nif 1 > 2 { own? }",
            "it was printed, but never answered",
        ),
    ] {
        let found = failed_checks(items, lines);
        assert_eq!(found.len(), 1, "{lines}\n{found:?}");
        let (place, text) = &found[0];
        assert_eq!(place, THIN, "{text}");
        assert!(text.contains(words), "{text}");
    }

    // a step of the geometry in a function without a value
    let found = failed_checks(
        "fn fits() -> Result<()> { dbg(bad()?.volume()) }",
        "let own = fits()\nif 1 > 2 { own? }",
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, HOLLOW, "{}", found[0].1);

    // the design lacks a requirement as well, and both are told
    let source = Source::new(
        "example.bcad",
        "//! An example

fn build() -> Result<Design> {
    let own = part(\"own\", box(width: 1mm, depth: 1mm, height: 1mm, center: (0mm, 0mm, 0mm))?)?
    let _ = ensure(1mm > 2mm, \"the wall is too thin\")
    let _ = volume_at_most(own, 9mm3)?
    design(parts: [own])
}
",
    );
    let outcome = run_with(&source, &[]);
    let problems = &outcome.checked.problems;
    let codes: Vec<&str> = problems.iter().map(|own| own.code_text()).collect();
    assert_eq!(codes, ["lost_requirement", "unanswered_check"]);
    assert!(outcome.design.is_none());
}

#[test]
fn a_check_that_is_answered_or_never_ran_is_not_told() {
    for (items, lines) in [
        ("", "let _fits = ensure(1 > 2, \"no\")"),
        (
            "",
            "let _checks = [ensure(1 > 2, \"no\"), ensure(2 > 1, \"no\")]",
        ),
        ("", "for _own in [ensure(1 > 2, \"no\")] { dbg(1) }"),
        (
            "",
            "dbg(match ensure(1 > 2, \"no\") { Ok(_) => 1, Err(_) => 2 })",
        ),
        (
            "fn holds(own: Result<()>) -> Bool { match own { Ok => true, Err => false } }",
            "dbg(1 > 2 && holds(ensure(1 > 2, \"no\")))\ndbg(holds(ensure(1 > 2, \"no\")))",
        ),
        (
            "",
            "let own = if 1 > 2 { ensure(1 > 2, \"no\") } else { ensure(2 > 1, \"no\") }\nif 1 > 2 { own? }",
        ),
        ("", "for i in 0..0 { ensure(i > 2, \"no\")? }"),
    ] {
        let found = warnings(items, lines);
        assert!(found.is_empty(), "{lines}\n{found:?}");
    }
    // a function that would make a value may be one of several ways
    let found = warnings(
        "fn size(own: Length) -> Result<Length> {\nensure(own > 2mm, \"too thin\")?\nown\n}",
        "let all = [size(1mm), size(3mm)]\ndbg(all[1]?)",
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "ensure(own > 2mm, \"too thin\")");
}

#[test]
fn many_failures_are_told_by_their_places() {
    let many = "let all = for i in 0..100000 { ensure(i < 0, \"{i} is not below zero\") }
if 1 > 2 { all[0]? }";
    let found = failed_checks("", many);
    assert_eq!(found.len(), 1, "{found:?}");
    let (place, text) = &found[0];
    assert_eq!(place, "ensure(i < 0, \"{i} is not below zero\")");
    assert!(
        text.contains("0 is not below zero. The same place failed 99999 more times"),
        "{text}"
    );

    // 23 places
    let steps: Vec<String> = (0..23).map(|at| format!("bad_{at}()")).collect();
    let lines = format!(
        "let all = [{}]\nif 1 > 2 {{ dbg(all[0]?) }}",
        steps.join(", ")
    );
    let items = |ty: &str, value: &str| {
        let one = |at| {
            format!("fn bad_{at}() -> Result<{ty}> {{ ensure(1 > 2, \"number {at}\")?\n{value} }}")
        };
        (0..23).map(one).collect::<Vec<_>>().join("\n")
    };
    let as_steps = warnings(&items("Int", "1"), &lines);
    let as_checks = failed_checks(
        &items("()", "dbg(1)"),
        &lines.replace("dbg(all[0]?)", "all[0]?"),
    );
    for (found, rest) in [
        (as_steps, "steps at 3 more places failed"),
        (as_checks, "checks at 3 more places failed"),
    ] {
        assert_eq!(found.len(), 21, "{found:?}");
        assert!(found[19].1.contains("number 19"), "{}", found[19].1);
        assert!(found[20].1.contains(rest), "{}", found[20].1);
    }

    // however many steps failed before it, a check stays an error
    let found = failed_checks(
        &items("Int", "1"),
        &format!("{lines}\nlet _ = ensure(1 > 2, \"the last one\")"),
    );
    assert_eq!(found.len(), 1, "{found:?}");
}

#[test]
fn a_failure_without_an_answer_is_told_below_what_ended_the_run() {
    for (last, code) in [
        ("ensure(1 > 2, \"one is less\")?", "refused"),
        // nothing says that the lines behind would not have answered it
        (
            "let fits = ensure(1 > 2, \"no\")\nif 1 > 2 { fits? }\ndbg([1, 2][r_place()])",
            "bad_index",
        ),
        ("dbg([1, 2][r_place()])", "bad_index"),
        (
            "let sum = for i in 0..10000000 with sum = 0 { sum + i }\ndbg(sum)",
            "too_many_steps",
        ),
    ] {
        let (source, outcome) = made(
            "fn r_place() -> Int { 7 }",
            &format!("let r = bad()\nif 1 > 2 {{ dbg(r?.volume()) }}\n{last}"),
        );
        let problems = &outcome.checked.problems;
        let texts: Vec<String> = problems.iter().map(|own| own.render(&source)).collect();
        assert_eq!(problems.len(), 2, "{texts:?}");
        assert_eq!(problems[0].code_text(), code, "{texts:?}");
        assert!(problems[0].is_error(), "{texts:?}");
        assert_eq!(problems[1].code_text(), "unanswered_failure", "{texts:?}");
        assert_eq!(source.slice(problems[1].span), HOLLOW);
    }
    assert!(Limits::default().steps < 10_000_000);
}
