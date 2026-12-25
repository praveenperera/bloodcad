//! What has to be refused, with its code, its exact place, and what helps, as text and as data

use std::time::Duration;

use bloodcad::Printer;
use bloodcad_lang::diagnostic::Diagnostic;
use bloodcad_lang::source::Source;
use bloodcad_lang::{Job, Limits, run};

use crate::model::{around, errors, run_with};

/// One mistake with all that the error has to say
struct Refusal {
    lines: &'static str,
    code: &'static str,
    /// The text that the mark stands under
    at: &'static str,
    found: &'static str,
    expected: &'static str,
    hint: &'static str,
}

const REFUSALS: &[Refusal] = &[
    // an angle as a length
    Refusal {
        lines: "let turn = 30deg\nlet _ring = circle(radius: turn)?",
        code: "unit_mismatch",
        at: "turn",
        found: "Angle",
        expected: "Length",
        hint: "an arc has the length `radius * angle.radians()`",
    },
    Refusal {
        lines: "let _sum = width + 2kg",
        code: "unit_mismatch",
        at: "width + 2kg",
        found: "Mass",
        expected: "Length",
        hint: "only quantities of one dimension go together",
    },
    Refusal {
        lines: "let _ring = circle(radius: width * width)?",
        code: "unit_mismatch",
        at: "width * width",
        found: "Area",
        expected: "Length",
        hint: "divide it by a length, or write `.sqrt()` for the side of a square",
    },
    Refusal {
        lines: "let _ring = circle(radius: 5)?",
        code: "missing_unit",
        at: "5",
        found: "Int",
        expected: "Length",
        hint: "write `5mm`, or another unit",
    },
    Refusal {
        lines: "let half = width / 2mm\nlet _ring = circle(radius: half)?",
        code: "missing_unit",
        at: "half",
        found: "Number",
        expected: "Length",
        hint: "multiply it by a unit, as in `half * 1mm`",
    },
    Refusal {
        lines: "enum Rim { Sharp, Round(radius: Length) }\nfn size(rim: Rim) -> Length { match rim { .Sharp => 0mm } }",
        code: "missing_arm",
        at: "rim",
        found: "none for .Round(radius)",
        expected: "an arm for every case",
        hint: "add `.Round(radius) => ..`",
    },
    Refusal {
        lines: "enum Rim { Sharp, Round(radius: Length) }\nfn size(rim: Rim) -> Length { match rim { .Sharp => 0mm, _ => 1mm, .Round(radius) => radius } }",
        code: "unreachable_arm",
        at: ".Round(radius)",
        found: "",
        expected: "",
        hint: "leave it out, or move it up",
    },
    Refusal {
        lines: "let line = path(from: (0mm, 0mm))?.line(to: (9mm, 0mm))?.line(to: (9mm, 9mm))?\nlet _wedge = line.extrude(5mm)?",
        code: "open_path",
        at: "line",
        found: "Path",
        expected: "Drawing",
        hint: "the path is open. Close it first, with `.close()?`",
    },
    Refusal {
        lines: "circle(radius: width)",
        code: "ignored_failure",
        at: "circle(radius: width)",
        found: "Result<Loop>",
        expected: "a step without a value",
        hint: "write `?` behind it, so that the function ends with the fault",
    },
    Refusal {
        lines: "let _wedge = circle(radius: width).extrude(5mm)?",
        code: "ignored_failure",
        at: "circle(radius: width)",
        found: "Result<Loop>",
        expected: "Loop",
        hint: "write `circle(radius: width)?`",
    },
    Refusal {
        lines: "let line = wire([(0mm, 0mm, 0mm), (0mm, 0mm, 9mm)])?\nlet _height = line.at(0.5).z",
        code: "ignored_failure",
        at: "line.at(0.5)",
        found: "Result<Point3>",
        expected: "Point3",
        hint: "write `line.at(0.5)?`",
    },
    Refusal {
        lines: "let _half = widht / 2",
        code: "unknown_name",
        at: "widht",
        found: "",
        expected: "",
        hint: "write `width`",
    },
    Refusal {
        lines: "fn made(design: Design) -> Result<Design> {
    let safe = verify(design)?
    safe.join(design)
}",
        code: "verified_design",
        at: "join",
        found: "Verified",
        expected: "Design",
        hint: "change the parts, and make a new `design(..)` from them",
    },
];

const RUNNING: &[Refusal] = &[
    Refusal {
        lines: "let size = [1mm, 2mm]\nlet _none = size[2]",
        code: "bad_index",
        at: "size[2]",
        found: "2",
        expected: "a place from 0 to 1",
        hint: "places count from 0. Go over all elements with `for x in list { .. }`",
    },
    Refusal {
        lines: "let _size = clamp(5mm, 3mm, 1mm)",
        code: "nothing_between",
        at: "clamp(5mm, 3mm, 1mm)",
        found: "1mm",
        expected: "a `high` of 3mm or more",
        hint: "`low` comes first. Where the sizes can cross, say which one counts, as in `min(max(x, low), high)`",
    },
    Refusal {
        lines: "let _count = 5.clamp(low: 3, high: 1)",
        code: "nothing_between",
        at: "5.clamp(low: 3, high: 1)",
        found: "1",
        expected: "a `high` of 3 or more",
        hint: "`low` comes first. Where the sizes can cross, say which one counts, as in `min(max(x, low), high)`",
    },
    Refusal {
        lines: "let _more = for i in 0..3000000 with _more = 0 { i }",
        code: "too_many_steps",
        at: "for i in 0..3000000 with _more = 0 { i }",
        found: "",
        expected: "",
        hint: "make the ranges of the loops around this place smaller",
    },
    Refusal {
        lines: "let _more = for i in 0..40 with all = [1] { all.concat(all) }",
        code: "list_too_long",
        at: "all.concat(all)",
        found: "",
        expected: "",
        hint: "make the ranges of the loops around this place smaller",
    },
    Refusal {
        lines: "let _more = for i in 0..40 with all = \"ab\" { \"{all}{all}\" }",
        code: "text_too_long",
        at: "\"{all}{all}\"",
        found: "",
        expected: "",
        hint: "a loop makes its text longer in each round. Give it fewer rounds",
    },
];

fn told(text: &Option<String>) -> &str {
    text.as_deref().unwrap_or("")
}

fn assert_refused(refusal: &Refusal) {
    let source = Source::new("example.bcad", around(refusal.lines));
    let outcome = run_with(&source, &[]);
    let found = errors(&outcome);
    let text: Vec<String> = found
        .iter()
        .map(|problem| problem.render(&source))
        .collect();
    let [problem] = found.as_slice() else {
        panic!(
            "one error, not {}\n{}\n{}",
            found.len(),
            refusal.lines,
            text.join("\n")
        )
    };
    assert_says(problem, &source, refusal);
    assert_eq!(outcome.design.map(|_| ()), None);
}

fn assert_says(problem: &Diagnostic, source: &Source, refusal: &Refusal) {
    let text = problem.render(source);
    assert_eq!(problem.code_text(), refusal.code, "{text}");
    assert_eq!(source.slice(problem.span), refusal.at, "{text}");
    assert_eq!(
        (
            told(&problem.found),
            told(&problem.expected),
            told(&problem.hint)
        ),
        (refusal.found, refusal.expected, refusal.hint),
        "{text}"
    );
    // the same as text and as data
    assert!(
        text.starts_with(&format!(
            "error[{}]: {}\n  --> example.bcad:",
            refusal.code, problem.message
        )),
        "{text}"
    );
    assert!(
        text.ends_with(&format!("  hint: {}\n", refusal.hint)) || !problem.notes.is_empty(),
        "{text}"
    );
    let data = problem.to_json(source).to_string();
    let quoted = |text: &str| format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""));
    for (name, value) in [
        ("code", refusal.code),
        ("source", refusal.at),
        ("hint", refusal.hint),
    ] {
        assert!(
            data.contains(&format!("\"{name}\":{}", quoted(value))),
            "{name} in {data}"
        );
    }
    let place = source.place(problem.span.start);
    assert!(
        data.contains(&format!(
            "\"line\":{},\"column\":{}",
            place.line, place.column
        )),
        "{data}"
    );
}

#[test]
fn mistakes_are_refused_before_the_run() {
    REFUSALS.iter().for_each(assert_refused);
}

#[test]
fn work_without_an_end_is_refused_while_it_runs() {
    RUNNING.iter().for_each(assert_refused);
}

const TWO_PARTS: &str = "fn build() -> Result<Design> {
    let a = part(\"a\", box(width: 9mm, depth: 9mm, height: 9mm, center: (0mm, 0mm, 0mm))?)?
    let b = part(\"b\", box(width: 9mm, depth: 9mm, height: 9mm, center: (width, 0mm, 0mm))?)?
    design(parts: [a, b], fits: [GAP])
}";

#[test]
fn a_clearance_of_zero_is_refused_also_when_it_is_computed() {
    for (gap, found) in [
        ("0mm", "0mm"),
        ("0", "0mm"),
        ("width - width", "0mm"),
        ("(width - 21mm)", "-1mm"),
    ] {
        let call = format!("clearance(a, b, gap: {gap})");
        let source = Source::new(
            "example.bcad",
            around(&TWO_PARTS.replace("GAP", &format!("{call}?"))),
        );
        let outcome = run_with(&source, &[]);
        let problems = errors(&outcome);
        assert_eq!(problems.len(), 1);
        let text = problems[0].render(&source);
        assert_eq!(problems[0].code_text(), "not_positive", "{text}");
        assert_eq!(source.slice(problems[0].span), call, "{text}");
        assert_eq!(told(&problems[0].found), found, "{text}");
        assert!(
            told(&problems[0].hint).contains("write a gap above 0.02mm"),
            "{text}"
        );
    }
    let good = around(&TWO_PARTS.replace("GAP", "clearance(a, b, gap: 0.2mm)?"));
    let outcome = run_with(&Source::new("example.bcad", good), &[]);
    assert_eq!(outcome.design.map(|design| design.fits().len()), Some(1));
}

/// The error of a size of the caller
fn refused_size(size: &str) -> (String, String, String, String) {
    let source = Source::new(
        "example.bcad",
        around(
            "/// How many\ninput count: Int = 3 in 1..=9\n/// On it\ninput label: Text = \"a\" in 1..=5\n/// How tight\ninput fit: Fit = .Sliding\n/// Around\ninput turns: Number = 2.5 in 1..=9\n/// Or not\ninput lid: Bool = false\nfn all() -> Text { dbg(\"{count} {label} {lid} {turns} {printer.gap(fit)}\") }\nlet _all = all()",
        ),
    );
    let outcome = run_with(&source, &[size]);
    let problems = errors(&outcome);
    let text: Vec<String> = problems
        .iter()
        .map(|problem| problem.render(&source))
        .collect();
    assert_eq!(problems.len(), 1, "{size}: {}", text.join("\n"));
    let problem = problems[0];
    assert_eq!(problem.argument.as_deref(), Some(size));
    assert!(
        text[0].contains(&format!("--> argument {size}\n")),
        "{}",
        text[0]
    );
    let part = |text: &Option<String>| told(text).to_string();
    (
        problem.code_text().to_string(),
        part(&problem.found),
        part(&problem.expected),
        part(&problem.hint),
    )
}

#[test]
fn sizes_are_read_by_their_type_and_range() {
    let cases = [
        (
            "width=95mm",
            "size_out_of_range",
            "95mm",
            "1mm to 90mm",
            "take a value from 1mm to 90mm, or change the range in the model",
        ),
        (
            "width=9.1cm",
            "size_out_of_range",
            "9.1cm",
            "1mm to 90mm",
            "take a value from 1mm to 90mm, or change the range in the model",
        ),
        (
            "width=30",
            "missing_unit",
            "Number",
            "Length",
            "write width=30mm",
        ),
        (
            "width=30deg",
            "unit_mismatch",
            "Angle",
            "Length",
            "write width=20mm",
        ),
        (
            "turns=",
            "unreadable_size",
            "",
            "Number, as in 2.5",
            "expected a number. Write turns=2.5",
        ),
        (
            "width=wide",
            "unreadable_size",
            "wide",
            "Length, as in 20mm",
            "expected a number. Write width=20mm",
        ),
        ("widht=30mm", "unknown_size", "", "", "write width=30mm"),
        (
            "count=2.5",
            "unreadable_size",
            "2.5",
            "a whole number",
            "write count=3",
        ),
        (
            "count=10",
            "size_out_of_range",
            "10",
            "1 to 9",
            "take a value from 1 to 9, or change the range in the model",
        ),
        (
            "label=",
            "size_out_of_range",
            "0 characters",
            "1 to 5 characters",
            "take a value from 1 to 5 characters, or change the range in the model",
        ),
        (
            "fit=Slidng",
            "unreadable_size",
            "Slidng",
            "one of Press, Snug, Sliding, Loose",
            "write fit=Sliding",
        ),
        (
            "lid=maybe",
            "unreadable_size",
            "maybe",
            "true or false",
            "write lid=true or lid=false",
        ),
    ];
    for (size, code, found, expected, hint) in cases {
        let refused = refused_size(size);
        assert_eq!(
            refused,
            (code.into(), found.into(), expected.into(), hint.into()),
            "{size}"
        );
    }
}

fn limited(lines: &str, limits: Limits) -> (Source, Vec<Diagnostic>) {
    let source = Source::new("example.bcad", around(lines));
    let read = |_: bloodcad_lang::FileName<'_>| Ok(Vec::new());
    let outcome = run(&Job {
        source: &source,
        sizes: &[],
        printer: Printer::unmeasured(),
        limits,
        read: &read,
    });
    (source, outcome.checked.problems)
}

#[test]
fn a_model_cannot_catch_that_geometry_uses_its_budget_up() {
    let limits = Limits {
        triangles: 100,
        ..Limits::default()
    };
    let lines = "let _ball = match sphere(radius: 20mm, center: (0mm, 0mm, 0mm)) { Ok(ball) => ball, Err(_) => box(width, depth: 1mm, height: 1mm, center: (0mm, 0mm, 0mm))? }";
    let (source, problems) = limited(lines, limits);
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].code_text(), "budget");
    assert_eq!(
        source.slice(problems[0].span),
        "sphere(radius: 20mm, center: (0mm, 0mm, 0mm))"
    );
}

#[test]
fn a_run_ends_when_its_time_is_over() {
    let limits = Limits {
        steps: u64::MAX,
        time: Duration::from_millis(30),
        ..Limits::default()
    };
    let start = std::time::Instant::now();
    let (_, problems) = limited(
        "let _far = for i in 0..9007199254740991 with _far = 0 { i }",
        limits,
    );
    assert_eq!(problems[0].code_text(), "too_many_steps");
    let hint = problems[0].hint.as_deref().unwrap_or_default();
    assert!(
        hint.starts_with("give the run more time")
            && hint.ends_with("make the ranges of the loops around this place smaller"),
        "{hint}"
    );
    assert!(start.elapsed() < Duration::from_secs(5));
}

#[test]
fn all_mistakes_come_at_once_and_say_nothing_twice() {
    let lines = "let a = width + 2kg
let b = circle(radius: a)?
let c = widht
let mut d = 3
d += 1
let e = c * 2
let f = circle(radius: 3)?";
    let source = Source::new("example.bcad", around(lines));
    let outcome = run_with(&source, &[]);
    let found: Vec<(&str, usize)> = errors(&outcome)
        .iter()
        .map(|problem| (problem.code_text(), source.place(problem.span.start).line))
        .collect();
    assert_eq!(
        found,
        [
            ("unit_mismatch", 9),
            ("unknown_name", 11),
            ("foreign_syntax", 12),
            ("foreign_syntax", 13),
            ("missing_unit", 15)
        ]
    );
}

#[test]
fn a_press_fit_is_no_clearance() {
    let lines = |fit: &str| {
        format!(
            "let a = part(\"a\", box(width, depth: 5mm, height: 5mm, center: (0mm, 0mm, 0mm))?)?
let b = part(\"b\", box(width, depth: 5mm, height: 5mm, center: (0mm, 6mm, 0mm))?)?
let _made = design(parts: [a, b], fits: [{fit}?])?"
        )
    };
    let told = |fit: &str| {
        let source = Source::new("example.bcad", around(&lines(fit)));
        let outcome = run_with(&source, &[]);
        errors(&outcome).into_iter().cloned().collect::<Vec<_>>()
    };
    let refused = told("clearance(a, b, .Press)");
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0].code_text(), "no_gap");
    assert!(
        refused[0]
            .hint
            .as_deref()
            .unwrap_or_default()
            .contains("`press`")
    );
    assert!(told("press(a, b)").is_empty());
    assert!(told("clearance(a, b, .Sliding)").is_empty());
}

/// The code, the marked text and the hint of each error
fn told_by(lines: &str) -> Vec<(String, String, String)> {
    let source = Source::new("example.bcad", around(lines));
    errors(&run_with(&source, &[]))
        .iter()
        .map(|own| {
            (
                own.code_text().to_string(),
                source.slice(own.span).to_string(),
                told(&own.hint).to_string(),
            )
        })
        .collect()
}

#[test]
fn a_name_that_no_parameter_has_is_refused_in_every_call() {
    let cases = [
        (
            "let _a = atan2(1mm, whatever: 1mm)",
            "unknown_argument",
            "whatever",
            "the names that are left are y, x",
        ),
        (
            "let _a = clamp(1mm, lo: 1mm, high: 2mm)",
            "unknown_argument",
            "lo",
            "write `low:`",
        ),
        (
            "ensure(true, totally_bogus: \"ok\")?",
            "unknown_argument",
            "totally_bogus",
            "the names that are left are condition, reason",
        ),
        (
            "let _a = max(a: 1mm, a: 2mm)",
            "duplicate_argument",
            "a",
            "leave one of them out",
        ),
        (
            "let _a = min(1mm)",
            "missing_argument",
            "min(1mm)",
            "the call is `min(a: Q, b: Q) -> Q`",
        ),
        (
            "fn five() -> Length { 5mm }\nfn w() -> Length { ensure(false, \"boom\").five() }",
            "unknown_argument",
            "ensure(false, \"boom\")",
            "write `five()` alone",
        ),
        (
            "fn add(a: Length, b: Length) -> Length { a + b }\nfn w() -> Length { add(a: { let unused = 1mm; 5mm }) }",
            "missing_argument",
            "add(a: { let unused = 1mm; 5mm })",
            "",
        ),
    ];
    for (lines, code, at, hint) in cases {
        let found = told_by(lines);
        assert_eq!(found.len(), 1, "{lines}: {found:?}");
        let (own, place, help) = &found[0];
        assert_eq!((own.as_str(), place.as_str()), (code, at), "{lines}");
        assert!(help.contains(hint), "{lines}: {help}");
    }
}

#[test]
fn a_default_is_computed_and_a_range_is_one_that_a_caller_can_use() {
    let input = |rest: &str| format!("/// It\ninput it: {rest}\nfn show() -> Bool {{ true }}");
    for (rest, default) in [
        ("Int = 2 + 2 in 1..=10", "4"),
        ("Bool = !false", "true"),
        ("Fit = Fit.Snug", "Snug"),
        ("Length = 2 * 3mm in 1mm..=1cm", "6mm"),
    ] {
        let source = Source::new("example.bcad", around(&input(rest)));
        let outcome = run_with(&source, &[]);
        assert_eq!(errors(&outcome).len(), 0, "{rest}");
        let own = &outcome.checked.inputs[1];
        assert_eq!((own.name.as_str(), own.default.as_str()), ("it", default));
    }
    for (rest, at, hint) in [
        (
            "Fit = if true { .Sliding } else { .Snug }",
            "if true { .Sliding } else { .Snug }",
            "write a case, such as `.Press`",
        ),
        ("Brim = .Width(5mm)", "Brim", "take its parts as inputs"),
        (
            "Length / Time = 10mm / 1s in 1mm / 1s..=50mm / 1s",
            "Length / Time",
            "take its parts as inputs",
        ),
        ("Text = \"hi\" in -1..=5", "-1..=5", "such as `in 1..=20`"),
        (
            "Text = \"hi\" in 1..=9007199254740992",
            "1..=9007199254740992",
            "such as `in 1..=20`",
        ),
        (
            "Int = 11 in 1..=10",
            "11",
            "move the default into the range",
        ),
        (
            "Length = dbg(5mm) in 1mm..=9mm",
            "dbg(5mm)",
            "print the input in `build`",
        ),
        (
            "Length = 5mm in { dbg(\"low\"); 1mm }..=9mm",
            "dbg(\"low\")",
            "print the input in `build`",
        ),
    ] {
        let found = told_by(&input(rest));
        assert_eq!(found.len(), 1, "{rest}: {found:?}");
        assert_eq!(
            (found[0].0.as_str(), found[0].1.as_str()),
            ("bad_input", at)
        );
        assert!(found[0].2.contains(hint), "{rest}: {}", found[0].2);
    }
}

#[test]
fn what_dbg_prints_counts_as_text() {
    let limits = Limits {
        letters: 1000,
        ..Limits::default()
    };
    let lines = "let long = \"0123456789012345678901234567890123456789\"
for _ in 0..100 { dbg(long) }";
    let (_, problems) = limited(lines, limits);
    let codes: Vec<&str> = problems.iter().map(|own| own.code_text()).collect();
    assert_eq!(codes, ["text_too_long"]);
}

#[test]
fn solids_have_calls_and_no_signs() {
    let lines =
        "let one = box(width, depth: 1mm, height: 1mm, center: (0, 0, 0))?\nlet _both = one * one";
    assert_eq!(told_by(lines)[0].2, "write `one.common(one)?`");
}

#[test]
fn an_input_reads_nothing_through_a_call_either() {
    let input = |rest: &str| format!("/// It\ninput it: Length = {rest} in 0.1mm..=10mm");
    for (rest, function, place, what) in [
        (
            "helper()",
            "fn helper() -> Length { printer.first_layer() }",
            "helper",
            "`printer`",
        ),
        (
            "helper()",
            "fn helper() -> Length { width }",
            "helper",
            "`width`",
        ),
        (
            "helper()",
            "fn inner() -> Length { width }\nfn helper() -> Length { inner() }",
            "helper",
            "`width`",
        ),
        (
            "{ let _d = design(parts: []); 5mm }",
            "",
            "design(parts: [])",
            "`printer`",
        ),
    ] {
        // the function is checked before the input, and after it
        for lines in [
            format!("{}\n{function}", input(rest)),
            format!(
                "fn use_it() -> Length {{ it }}\n{function}\n{}",
                input(rest)
            ),
        ] {
            let source = Source::new("example.bcad", around(&lines));
            let outcome = run_with(&source, &[]);
            let found = errors(&outcome);
            assert_eq!(found.len(), 1, "{lines}");
            assert_eq!(found[0].code_text(), "bad_input");
            assert_eq!(source.slice(found[0].span), place);
            assert!(found[0].message.contains(what), "{}", found[0].message);
        }
    }
    let lines = format!("{}\nfn helper() -> Length {{ 2 * 3mm }}", input("helper()"));
    assert!(told_by(&lines).is_empty());
}

#[test]
fn the_ends_of_a_range_are_sizes_that_a_caller_can_write() {
    for (ty, default, low, high) in [
        ("Density", "19g/cm3 / 25", "19g/cm3 / 25", "2g/cm3"),
        ("Density", "1g/cm3", "19g/cm3 / 25", "57g/cm3 / 25"),
        ("Mass", "1g", "5g / 23", "7g / 3"),
        ("Mass", "3kg", "5kg / 23", "10kg / 3"),
    ] {
        let lines = format!("/// It\ninput it: {ty} = {default} in {low}..={high}");
        let source = Source::new("example.bcad", around(&lines));
        let outcome = run_with(&source, &[]);
        assert_eq!(errors(&outcome).len(), 0, "{lines}");
        for edge in &outcome.checked.inputs[1].edges {
            let outcome = run_with(&source, &[&format!("it={edge}")]);
            assert_eq!(errors(&outcome).len(), 0, "{edge} of {lines}");
        }
    }
}

#[test]
fn the_end_of_a_range_is_the_same_size_in_every_unit() {
    let of = |high: &str, given: &str| {
        let lines = format!("/// It\ninput it: Length = 5mm in 1mm..={high}");
        let source = Source::new("example.bcad", around(&lines));
        let outcome = run_with(&source, &[&format!("it={given}")]);
        let codes = errors(&outcome).into_iter();
        codes
            .map(|error| error.code_text().to_string())
            .collect::<Vec<_>>()
    };
    for (one, other) in [
        ("1.005m", "1005mm"),
        ("3in", "76.2mm"),
        ("12in", "1ft"),
        ("3ft", "0.9144m"),
    ] {
        assert_eq!(of(one, other), [""; 0], "{other} up to {one}");
        assert_eq!(of(other, one), [""; 0], "{one} up to {other}");
    }
    // one digit further is outside
    assert_eq!(of("3in", "76.20000000000002mm"), ["size_out_of_range"]);
}

/// These sizes are whole grams, and a mass is stored in tonnes and printed in kilograms
#[test]
fn a_mass_at_the_end_of_its_range_is_inside() {
    let outside = |range: &str, given: &str| {
        let lines = format!("/// It\ninput it: Mass = {range}");
        let source = Source::new("example.bcad", around(&lines));
        let outcome = run_with(&source, &[&format!("it={given}")]);
        let expected = errors(&outcome).into_iter();
        expected
            .map(|error| error.expected.clone().unwrap_or_default())
            .collect::<Vec<_>>()
    };
    let above = "21519g in 21518g..=21521g";
    let below = "-21519g in -21521g..=-21518g";
    for given in ["21518g", "21.518kg", "21521g", "21.521kg"] {
        assert_eq!(outside(above, given), [""; 0], "{given}");
        assert_eq!(outside(below, &format!("-{given}")), [""; 0], "-{given}");
    }
    // the ends are shown as they were written
    for given in ["21517.99999999999g", "21521.00000000001g"] {
        assert_eq!(outside(above, given), ["21.518kg to 21.521kg"], "{given}");
        let given = format!("-{given}");
        assert_eq!(
            outside(below, &given),
            ["-21.521kg to -21.518kg"],
            "{given}"
        );
    }
}

#[test]
fn a_size_of_minus_zero_is_the_size_zero() {
    let source = Source::new(
        "example.bcad",
        around("/// It\ninput it: Length = 5mm in -5mm..=5mm"),
    );
    let digest = |given: &str| {
        let outcome = run_with(&source, &[&format!("it={given}")]);
        assert_eq!(errors(&outcome).len(), 0, "{given}");
        outcome.design.expect("a design").digest().to_string()
    };
    let zero = digest("0mm");
    for given in ["-0mm", "-0.0in", "-0", "0", "-1e-400mm"] {
        assert_eq!(digest(given), zero, "{given}");
    }
    assert_ne!(digest("1mm"), zero);
}

#[test]
fn a_text_from_a_text_counts_as_text() {
    let limits = Limits {
        letters: 1000,
        ..Limits::default()
    };
    let long = "let long = \"0123456789012345678901234567890123456789\"";
    for line in [
        "let _all = for _ in 0..100 { \"{long}\" }",
        "let no = fault(long)\nlet _all = for _ in 0..100 { no.reason() }",
    ] {
        let (_, problems) = limited(&format!("{long}\n{line}"), limits);
        let codes: Vec<&str> = problems.iter().map(|own| own.code_text()).collect();
        assert_eq!(codes, ["text_too_long"], "{line}");
    }
}

#[test]
fn a_whole_number_is_exact_or_refused() {
    assert!(told_by("ensure(9007199254740992 > 1, \"\")?").is_empty());
    let found = told_by("let _a = 9007199254740993");
    assert_eq!(found[0].0, "bad_number");
    assert_eq!(found[0].1, "9007199254740993");
}

#[test]
fn a_wrapped_value_has_no_other_name() {
    for (line, name) in [
        ("let _a = Some(wrong: 1mm)", "wrong"),
        ("let _a = Ok(wrong: 1mm)", "wrong"),
        ("return Err(wrong: fault(\"x\"))", "wrong"),
        ("dbg(wrong: 1mm)", "wrong"),
    ] {
        let found = told_by(line);
        assert_eq!(found.len(), 1, "{line}: {found:?}");
        assert_eq!(
            (found[0].0.as_str(), found[0].1.as_str()),
            ("unknown_argument", name),
            "{line}"
        );
    }
    assert!(told_by("let _a = Some(value: 1mm)").is_empty());
}

#[test]
fn a_branch_without_a_value_is_told() {
    for (line, place) in [
        ("let _x = if width > 1mm { 0 } else { }", "{ }"),
        ("let _x = [0, {}]", "{}"),
        (
            "let _x = match width > 1mm { true => 0, false => {} }",
            "{}",
        ),
    ] {
        let found = told_by(line);
        assert_eq!(found.len(), 1, "{line}: {found:?}");
        assert_eq!(
            (found[0].0.as_str(), found[0].1.as_str()),
            ("missing_value", place),
            "{line}"
        );
    }
}

#[test]
fn an_unused_name_is_told_beside_an_arm_that_waits() {
    let lines = "fn f(given: Option<Int>) -> Option<Length> {
    let dead = 5mm
    let y = match given { Some(_) => None, None => Some(1mm) }
    y
}";
    let source = Source::new("example.bcad", around(lines));
    let outcome = run_with(&source, &[]);
    let told: Vec<&str> = outcome
        .checked
        .problems
        .iter()
        .map(|own| source.slice(own.span))
        .collect();
    assert_eq!(told, ["dead"]);
}

#[test]
fn a_failure_with_a_name_that_nothing_reads_is_refused() {
    let cases = [
        ("let q = circle(radius: 0mm)", "q", "behind the step,"),
        ("let q = dbg(circle(radius: 0mm))", "q", "name it `_q`"),
        (
            "let many = [circle(radius: 0mm)]",
            "many",
            "behind each step in it that can fail",
        ),
        ("let pair = (1mm, circle(radius: 0mm))", "pair", "`_pair`"),
        ("let q = Some(circle(radius: 0mm))", "q", "`_q`"),
        (
            "struct Held { ring: Result<Loop> }\nstruct Outer { held: Held }\nlet outer = Outer(held: Held(ring: circle(radius: 0mm)))",
            "outer",
            "`_outer`",
        ),
        (
            "fn w() -> Length { let inner = circle(radius: 0mm)\n5mm }",
            "inner",
            "`_inner`",
        ),
    ];
    for (lines, at, hint) in cases {
        let found = told_by(lines);
        assert_eq!(found.len(), 1, "{lines}: {found:?}");
        let (code, place, help) = &found[0];
        assert_eq!((code.as_str(), place.as_str()), ("must_be_used", at));
        assert!(help.contains(hint), "{lines}: {help}");
    }

    // a parameter takes the failure away from the step, so a call would hide it
    for (lines, hint) in [
        (
            "fn w(q: Result<Loop>) -> Int { 3 }\nlet _n = w(circle(radius: 0mm))",
            "take `q: Loop` and write `?` behind the step in the call, or name it `_q`",
        ),
        (
            "fn w(q: List<Result<Loop>>) -> Int { 3 }",
            "take the value without the failure",
        ),
    ] {
        let found = told_by(lines);
        assert_eq!(found.len(), 1, "{lines}: {found:?}");
        let (code, place, help) = &found[0];
        assert_eq!((code.as_str(), place.as_str()), ("must_be_used", "q"));
        assert!(help.contains(hint), "{lines}: {help}");
    }

    // a value that is looked into, but not where it holds the failure
    let hollow = "box(width: 0mm, depth: 1mm, height: 1mm, center: (0mm, 0mm, 0mm))";
    for (lines, at, hint) in [
        (
            format!(
                "struct H {{ a: Length, b: Result<Solid> }}\nlet h = H(a: 1mm, b: {hollow})\nlet _w = h.a"
            ),
            "b",
            "write `b: Solid` here and `?` behind the step that makes it, or name it `_b`",
        ),
        (
            format!(
                "struct H {{ a: Length, b: Result<Solid> }}\nlet _all = for h in [H(a: 1mm, b: {hollow})] {{ h.a }}"
            ),
            "b",
            "`_b`",
        ),
        (
            format!(
                "struct H {{ a: Length, many: List<Result<Solid>> }}\nfn w(h: H) -> Length {{ h.a }}\nlet _w = w(H(a: 1mm, many: [{hollow}]))"
            ),
            "many",
            "take the value without the failure",
        ),
        (
            format!(
                "enum E {{ Plain, Held(made: Result<Solid>) }}\nlet e: E = .Held(made: {hollow})\nlet _w = match e {{ .Plain => 1, _ => 2 }}"
            ),
            "_",
            "`.Held(Err(_)) => ..` says what to do then. A name such as `_other`",
        ),
        (
            format!(
                "enum E {{ Plain, Held(made: Result<Solid>) }}\nlet e: E = .Held(made: {hollow})\nlet _w = match e {{ .Plain => 1, .Held => 2 }}"
            ),
            "Held",
            "`.Held(_made)` says that a failure does not matter",
        ),
    ] {
        let found = told_by(&lines);
        assert_eq!(found.len(), 1, "{lines}: {found:?}");
        let (code, place, help) = &found[0];
        assert_eq!((code.as_str(), place.as_str()), ("must_be_used", at));
        assert!(help.contains(hint), "{lines}: {help}");
    }
    for meant in [
        format!(
            "struct H {{ a: Length, b: Result<Solid> }}\nfn w(h: H) -> Result<Volume> {{ Ok(h.b?.volume()) }}\nlet h = H(a: 1mm, b: {hollow})\nlet _w = h.a\nlet _v = w(h)"
        ),
        format!(
            "struct H {{ a: Length, _b: Result<Solid> }}\nlet h = H(a: 1mm, _b: {hollow})\nlet _w = h.a"
        ),
        format!(
            "enum E {{ Plain, Held(made: Result<Solid>) }}\nlet e: E = .Held(made: {hollow})\nlet _w = match e {{ .Plain => 1, .Held(_made) => 2 }}"
        ),
    ] {
        assert_eq!(told_by(&meant), [], "{meant}");
    }

    let printed = told_by("fn w() -> Length { dbg([circle(radius: 0mm)])\n5mm }");
    assert_eq!(printed[0].0, "ignored_failure", "{printed:?}");
    // what reads the name has a problem of its own, which is the one to tell
    let elsewhere = told_by("let q = circle(radius: 0mm)\nlet _r = q.nothing_like_it()");
    assert!(
        elsewhere.iter().all(|own| own.0 != "must_be_used"),
        "{elsewhere:?}"
    );
    for meant in [
        "let _q = circle(radius: 0mm)",
        "let _ = circle(radius: 0mm)",
        "fn w(_q: Result<Loop>) -> Int { 3 }\nlet _n = w(circle(radius: 0mm))",
        "fn w(q: Result<Loop>) -> Bool { match q { Ok(_) => true, Err(_) => false } }\nlet _n = w(circle(radius: 0mm))",
        "fn w(q: Length) -> Int { 3 }\nlet _n = w(1mm)",
        "let q = circle(radius: 0mm)\nlet _r = match q { Ok(_) => 1, Err(_) => 2 }",
    ] {
        assert_eq!(told_by(meant), [], "{meant}");
    }
}

#[test]
fn a_question_mark_that_does_not_belong_is_marked_itself() {
    for (own, message) in [
        ("1?", "this cannot fail"),
        (
            "[1mm].first()?",
            "`?` hands on a fault, and a missing value is none",
        ),
    ] {
        for around in ["dbg({})", "dbg(({}))", "dbg((({})))", "dbg([({})])"] {
            let lines = around.replace("{}", own);
            is_marked(&lines, message);
        }
    }
    for own in ["whole()?", "(whole()?)", "((whole()? ))"] {
        let lines = format!(
            "fn whole() -> Result<Int> {{ Ok(1) }}\nfn one() -> Int {{ {own} }}\nlet _a = one()"
        );
        is_marked(&lines, "`one` cannot hand on a fault");
    }
}

/// Looks for one error, on the only `?` of these lines
fn is_marked(lines: &str, message: &str) {
    let source = Source::new("example.bcad", around(lines));
    let outcome = run_with(&source, &[]);
    let found = errors(&outcome);
    assert_eq!(found.len(), 1, "{lines}: {found:?}");
    assert_eq!(found[0].code_text(), "bad_question_mark", "{lines}");
    assert_eq!(source.slice(found[0].span), "?", "{lines}");
    assert_eq!(found[0].message, message, "{lines}");
}

#[test]
fn two_values_without_names_never_change_places() {
    for (items, call, at, names) in [
        (
            "fn tube(at: Point2, inner: Option<Length>, outer: Length) -> Text { \"{at.x} {inner.or(0mm)} {outer}\" }",
            "tube((0mm, 0mm), 3mm, 5mm)",
            "3mm, 5mm",
            "write `inner: 3mm, outer: 5mm`",
        ),
        (
            "fn row(at: Point2, share: Number, count: Int) -> Text { \"{at.x} {share} {count}\" }",
            "row((0mm, 0mm), 2, 3)",
            "2, 3",
            "write `share: 2, count: 3`",
        ),
        (
            "fn rows(at: Point2, shares: List<Number>, counts: List<Int>) -> Text { \"{at.x} {shares.len()} {counts.len()}\" }",
            "rows((0mm, 0mm), [2], [3])",
            "[2], [3]",
            "write `shares: [2], counts: [3]`",
        ),
        (
            "fn sizes(at: Point2, wide: List<Number>, all: List<Int>) -> Text { \"{at.x} {wide.len()} {all.len()}\" }",
            "sizes((0mm, 0mm), for i in 0..2 { i }, for i in 0..3 { i })",
            "for i in 0..2 { i }, for i in 0..3 { i }",
            "wide: for",
        ),
        (
            "fn plate(at: Point2, hole: Drawing, rim: Loop) -> Result<Text> { \"{at.x} {hole.area()} {rim.area()}\" }",
            "plate((0mm, 0mm), circle(radius: 1mm)?, circle(radius: 2mm)?)?",
            "circle(radius: 1mm)?, circle(radius: 2mm)?",
            "write `hole: circle(radius: 1mm)?, rim: circle(radius: 2mm)?`",
        ),
        // the first value lies in its place, and another one could be meant for it
        (
            "fn ring(inner: Option<Length>, outer: Length) -> Text { \"{inner.or(0mm)} {outer}\" }",
            "ring(3mm, 5mm)",
            "3mm, 5mm",
            "write `inner: 3mm, outer: 5mm`",
        ),
        // a branch without a type of its own gets it from the other one
        (
            "fn row(word: Text, gap: Option<Number>, count: Option<Int>) -> Text { \"{word} {gap.or(1)} {count.or(1)}\" }",
            "row(\"a\", match 1 { 1 => None, _ => 2 }, 3)",
            "match 1 { 1 => None, _ => 2 }, 3",
            "count: 3",
        ),
        // the name in the arm is not the length around it
        (
            "fn row(word: Text, gap: Option<Length>, count: Option<Int>) -> Text { \"{word} {gap.or(1mm)} {count.or(1)}\" }
fn inner(one: Length) -> Text {
    dbg(one)
    row(\"a\", match Some(3) { Some(one) => Some(one), None => None }, 3)
}",
            "inner(1mm)",
            "match Some(3) { Some(one) => Some(one), None => None }",
            "write `gap: ..`",
        ),
        // a bare zero can be a length and a number
        (
            "fn slot(at: Point2, width: Length, count: Int) -> Text { \"{at.x} {width} {count}\" }",
            "slot((0mm, 0mm), 0, 5mm)",
            "0",
            "write `count: 0`",
        ),
        (
            "fn row(word: Text, gap: Length, count: Int) -> Text { \"{word} {gap} {count}\" }",
            "row(\"a\", 0, 3)",
            "0",
            "write `gap: 0`",
        ),
        (
            "fn row(word: Text, gap: Option<Length>, count: Int) -> Text { \"{word} {gap.or(1mm)} {count}\" }",
            "row(\"a\", 0)",
            "0",
            "write `gap: 0`",
        ),
        // other calls have these names too, for values of other types
        (
            "fn row(one: Seat, two: Seat) -> Result<Mate> { distance(one, two, gap: 1mm) }",
            "1mm",
            "one, two",
            "write `stays: one, moves: two`",
        ),
        (
            "fn row(one: Seat, two: Seat) -> Result<Mate> { angle(one, two, angle: 9deg) }",
            "1mm",
            "one, two",
            "write `stays: one, moves: two`",
        ),
        (
            "fn row(one: FaceFinder, two: FaceFinder) -> FaceFinder { beside(one, two) }",
            "1mm",
            "one, two",
            "write `finder: one, face: two`",
        ),
        (
            "struct Tube { at: Point2, inner: Option<Length>, outer: Length }",
            "Tube((0mm, 0mm), 3mm, 5mm)",
            "3mm, 5mm",
            "write `inner: 3mm, outer: 5mm`",
        ),
        (
            "enum Shape { None, Tube(at: Point2, share: Number, count: Int) }",
            "Shape.Tube((0mm, 0mm), 2, 3)",
            "2, 3",
            "write `share: 2, count: 3`",
        ),
    ] {
        let found = told_by(&format!("{items}\nlet _shown = {call}"));
        assert_eq!(found.len(), 1, "{call}: {found:?}");
        let (code, place, help) = &found[0];
        assert_eq!((code.as_str(), place.as_str()), ("unnamed_argument", at));
        assert!(help.contains(names), "{call}: {help}");
    }

    // a variable goes by its name, and the value beside it could be meant for that parameter
    let sizes = "fn sizes(width: Length, height: Length, count: Int) -> Text { \"{width} {height} {count}\" }
fn shares(share: Number, count: Int) -> Text { \"{share} {count}\" }
struct Plate { width: Length, height: Option<Length> }";
    for (call, at, names) in [
        (
            "div(7, count)",
            "7, count",
            "write `count: 7, by: count`, or `by: 7, count: count` if that is meant",
        ),
        (
            "div(by, 7)",
            "by, 7",
            "write `count: by, by: 7`, or `by: by, count: 7` if that is meant",
        ),
        (
            "clamp(9mm, high, low)",
            "9mm, high, low",
            "or `x: 9mm, high: high, low: low` if that is meant",
        ),
        (
            "9mm.clamp(high, 1mm)",
            "high, 1mm",
            "write `low: high, high: 1mm`, or `high: high, low: 1mm`",
        ),
        (
            "pow(exponent, 3)",
            "exponent, 3",
            "write `x: exponent, exponent: 3`",
        ),
        (
            "sizes(3mm, width, 2)",
            "3mm, width",
            "write `width: 3mm, height: width`, or `height: 3mm, width: width` if that is meant",
        ),
        (
            "3mm.sizes(count, 0)",
            "count, 0",
            "or `count: count, height: 0` if that is meant",
        ),
        (
            "shares(2, share)",
            "2, share",
            "write `share: 2, count: share`",
        ),
        (
            "Plate(3mm, width)",
            "3mm, width",
            "write `width: 3mm, height: width`",
        ),
        (
            "Plate(height, 3mm)",
            "height, 3mm",
            "write `width: height, height: 3mm`",
        ),
    ] {
        let found = told_by(&format!(
            "{sizes}
fn example_of(count: Int, by: Int, exponent: Number, low: Length, high: Length, width: Length, height: Length, share: Number) -> Result<()> {{
    dbg((count, by, exponent, low, high, width, height, share))
    let _made = {call}
}}"
        ));
        assert_eq!(found.len(), 1, "{call}: {found:?}");
        let (code, place, help) = &found[0];
        assert_eq!(
            (code.as_str(), place.as_str()),
            ("unnamed_argument", at),
            "{help}"
        );
        assert!(help.contains(names), "{call}: {help}");
    }

    // in a case of the SDK too, whose type comes from the call around it
    for (head, names) in [
        ("4mm, 3mm", "write `radius: 4mm, depth: 3mm`"),
        ("3mm, 4mm", "write `radius: 3mm, depth: 4mm`"),
    ] {
        let found = told_by(&format!(
            "let plate = box(width: 40mm, depth: 40mm, height: 8mm, center: (0mm, 0mm, 4mm))?
let _drilled = plate.drill(at: (10mm, 0mm, 8mm), way: -Z, radius: 2mm, head: .Counterbore({head}))?"
        ));
        assert_eq!(found.len(), 1, "{head}: {found:?}");
        let (code, place, help) = &found[0];
        assert_eq!((code.as_str(), place.as_str()), ("unnamed_argument", head));
        assert!(help.contains(names), "{head}: {help}");
    }
}

/// `_` names nothing, neither a value that the model threw away nor one that the checker keeps for its own steps
#[test]
fn a_value_that_is_thrown_away_cannot_be_read() {
    for lines in [
        "dbg(match Some(3) { Some(_) => _, None => 0 })",
        "dbg(match Some(Some(3)) { Some(Some(_)) => _, _ => 0 })",
        "dbg(match Some(Some(3)) { Some(Some(1)) => 1, _ => _ })",
        "dbg(match Some(3) { Some(n) => n + _, None => 0 })",
        "dbg(for v in [7] { dbg(v)\n_ })",
        "dbg(for _i in 0..3 { _ })",
        "dbg(for _i in 0..3 with _ = 7 { _ })",
        "let (_, b) = (1, 2)\ndbg(b)\ndbg(_)",
        "let _ = 3\ndbg(_)",
        "dbg(\"{_}\")",
        "dbg(_)\nlet _ = 3",
        "dbg(Some(_))",
        "dbg([1, _])",
        "fn size(_: Length) -> Length { _ }\nlet _a = size(2mm)",
        "enum Rim { Round(radius: Length) }\nfn size(rim: Rim) -> Length { match rim { .Round(_) => _ } }\nlet _a = size(.Round(2mm))",
    ] {
        let source = Source::new("example.bcad", around(lines));
        let outcome = run_with(&source, &[]);
        let found = errors(&outcome);
        assert_eq!(found.len(), 1, "{lines}: {found:?}");
        assert_eq!(found[0].code_text(), "unknown_name", "{lines}");
        assert_eq!(source.slice(found[0].span), "_", "{lines}");
        assert_eq!(found[0].message, "`_` has no value", "{lines}");
        assert_eq!(
            found[0].hint.as_deref(),
            Some("`_` throws a value away, give it a name to use it"),
            "{lines}"
        );
    }
    // also at the outermost level, and beside a mistake that breaks a piece of the text
    let broken = "//! Example\n\nlet _ = 3\nlet twice = _ * 2\nlet wide = = 2\n";
    let source = Source::new("example.bcad", broken);
    let found = run_with(&source, &[]);
    assert!(
        errors(&found)
            .iter()
            .any(|own| own.message == "`_` has no value"),
        "{:?}",
        errors(&found)
    );
}

#[test]
fn what_other_lines_read_needs_a_name() {
    for lines in [
        "fn _(a: Int) -> Int { a }",
        "/// Outside\ninput _: Length = 5mm in 1mm..=10mm",
        "struct Rim { _: Length }",
        "enum Rim { Round(_: Length) }",
    ] {
        let source = Source::new("example.bcad", around(lines));
        let outcome = run_with(&source, &[]);
        let found = errors(&outcome);
        assert_eq!(found.len(), 1, "{lines}: {found:?}");
        assert_eq!(found[0].code_text(), "unexpected_token", "{lines}");
        assert_eq!(source.slice(found[0].span), "_", "{lines}");
        assert_eq!(found[0].message, "`_` is no name", "{lines}");
    }
}

#[test]
fn a_name_that_begins_with_a_line_may_be_read_or_not() {
    let lines = "let _made = 3\nlet _left = 4\nlet (_, _b) = (1, 2)\ndbg(_made)\ndbg(for _n in 0..2 { _n + _b })\ndbg(match Some(5) { Some(_n) => _n, None => 0 })";
    let source = Source::new("example.bcad", around(lines));
    let outcome = run_with(&source, &[]);
    assert_eq!(outcome.checked.problems, [], "{lines}");
    let printed: Vec<&str> = outcome.log.iter().map(|(_, text)| &**text).collect();
    assert_eq!(
        printed,
        [
            "_made = 3",
            "for _n in 0..2 { _n + _b } = [2, 3]",
            "match Some(5) { Some(_n) => _n, None => 0 } = 5",
        ]
    );
}

/// What an arm leaves out is no less gone than what it takes with `_`
#[test]
fn a_failure_that_an_arm_leaves_out_is_refused() {
    const STEP: &str = "fn step(i: Int) -> Result<Int> { ensure(i > 0, \"no\")?\ni }\nenum One { A(v: Result<Int>), B }\nenum Two { A(n: Int, v: Result<Int>), B }\nenum Many { A(all: List<Result<Int>>), B }\nfn one(own: One) -> Result<Int> { match own { .A(v) => v?, .B => 0 } }\nfn two(own: Two) -> Result<Int> { match own { .A(n, v) => v? + n, .B => 0 } }\n";
    for (lines, at, hint) in [
        (
            "let _a = match Some(step(0)) { Some => 2, None => 1 }",
            "Some",
            "name it before: `Some(Err(_)) => ..` says what to do then. `Some(_value)` says that a failure does not matter",
        ),
        (
            "let _a = match Some(step(0)) { None | Some => 1 }",
            "Some",
            "`Some(Err(_)) => ..`",
        ),
        (
            "fn w(own: One) -> Int { match own { .A => 1, .B => 2 } }",
            "A",
            "`.A(Err(_)) => ..` says what to do then. `.A(_v)`",
        ),
        (
            "fn w(own: One) -> Int { match own { .A(..) => 1, .B => 2 } }",
            "A",
            "`.A(_v)`",
        ),
        (
            "fn w(own: Two) -> Int { match own { .A(n, ..) => n, .B => 2 } }",
            "A",
            "`.A(v: Err(_), ..) => ..` says what to do then. `.A(v: _v, ..)`",
        ),
        (
            "fn w(own: Option<One>) -> Int { match own { Some(.A) => 1, _other => 2 } }",
            "A",
            "`Some(.A(Err(_))) => ..`",
        ),
        (
            "fn w(own: Many) -> Int { match own { .A => 1, .B => 2 } }",
            "A",
            "look at each step in it. `.A(_all)`",
        ),
    ] {
        let found = told_by(&format!("{STEP}{lines}"));
        assert_eq!(found.len(), 1, "{lines}: {found:?}");
        let (code, place, help) = &found[0];
        assert_eq!(
            (code.as_str(), place.as_str()),
            ("must_be_used", at),
            "{lines}"
        );
        assert!(help.contains(hint), "{lines}: {help}");
    }
    for meant in [
        "let _a = match Some(step(0)) { Some(Err(_)) => 0, Some => 2, None => 1 }",
        "let _a = match Some(step(0)) { Some(_value) => 2, None => 1 }",
        "let _a = match step(0) { Err(_) => 1, Ok => 2 }",
        "let _a = match step(0) { Err => 1, Ok => 2 }",
        "let _a = match Some(2) { Some => 1, None => 0 }",
        "fn w(own: Two) -> Int { match own { .A(n, v: _v, ..) => n, .B => 2 } }",
        "enum Meant { A(n: Int, _v: Result<Int>), B }\nfn w(own: Meant) -> Int { match own { .A(n, ..) => n, .B => 2 } }",
    ] {
        assert_eq!(told_by(&format!("{STEP}{meant}")), [], "{meant}");
    }
}

#[test]
fn a_change_that_would_stay_in_a_loop_is_refused() {
    let plate = "let plate = box(width: 40mm, depth: 40mm, height: 8mm, center: (0mm, 0mm, 4mm))?
let post = cylinder(radius: 2mm, height: 20mm, at: (0mm, 0mm, -1mm))?";
    let refused = |lines: &str, hint: &str| {
        let found = told_by(&format!("{plate}\n{lines}\ndbg(plate.volume())"));
        let expected = ("lost_change".into(), "plate".into(), hint.into());
        assert_eq!(found, [expected], "{lines}");
    };
    let with_head = "hand it from round to round: `for x in [0mm, 9mm] with plate = plate { .. }`, with the new one in the last line";
    refused(
        "for x in [0mm, 9mm] { let plate = plate.cut(post.moved((x, 0mm, 0mm))?)? }",
        with_head,
    );
    // also behind a condition, and with other names in between
    refused(
        "for x in [0mm, 9mm] {
    let hole = post.moved((x, 0mm, 0mm))?
    if x > 1mm { let plate = plate.cut(hole)? }
}",
        with_head,
    );
    // the second of two changes
    refused(
        "for x in [0mm, 9mm] {
    let plate = plate.cut(post.moved((x, 0mm, 0mm))?)?
    let plate = plate.cut(post)?
}",
        with_head,
    );
    refused(
        "for i in 0..3 if i != 1 { let (plate, _) = (plate.cut(post)?, i) }",
        "hand it from round to round: `for i in 0..3 if i != 1 with plate = plate { .. }`, with the new one in the last line",
    );
    refused(
        "let _long = for x in [1mm, 2mm] with sum = 0mm {
    let plate = plate.cut(post)?
    sum + x
}",
        "a loop hands one value on, so give it both as one: `with both = (.., plate)`, and take them apart in its body",
    );
    let warned = |lines: &str| {
        let source = Source::new(
            "example.bcad",
            around(&format!(
                "{plate}\n{lines}\ndbg((plate.volume(), post.volume()))"
            )),
        );
        let problems = run_with(&source, &[]).checked.problems;
        problems
            .iter()
            .map(|own| (own.code_text().to_string(), own.is_error()))
            .collect::<Vec<_>>()
    };
    // one that the round reads, that no value outside has, or that is thrown away by its name
    for lines in [
        "for x in [0mm, 9mm] { let plate = plate.cut(post)?\ndbg((x, plate.volume())) }",
        "let _whole = for x in [0mm, 9mm] with plate = plate { let plate = plate.cut(post)?\ndbg(x)\nplate }",
        "for x in [0mm, 9mm] { let _plate = (plate.cut(post)?, x) }",
    ] {
        assert_eq!(warned(lines), [], "{lines}");
    }
    // the name of the round itself, and one that is no change of anything outside
    for lines in [
        "for plate in [1mm, 2mm] { let plate = plate * 2 }",
        "for x in [1mm, 2mm] { let half = x / 2 }",
        // what stands before the rounds runs once
        "for x in { let plate = 2mm\n[0mm, 1mm] } { dbg(x) }",
        "let _sum = for x in [0mm, 1mm] with sum = { let plate = 2mm\n0mm } { sum + x }",
    ] {
        assert_eq!(
            warned(lines),
            [("unused_binding".to_string(), false)],
            "{lines}"
        );
    }
}

#[test]
fn a_loop_says_what_its_value_starts_with() {
    let found = told_by("let plate = 3mm\nlet _sum = for x in [1mm] with plate { plate + x }");
    let hint = "write `with plate = plate` to start with the `plate` from outside of the loop";
    assert_eq!(
        found,
        [("unexpected_token".into(), "{".into(), hint.into())]
    );
}

#[test]
fn a_part_is_no_design_yet() {
    for (gives, hint) in [
        (
            "part(\"plate\", solid)?",
            "put it in a design: `design(parts: [ .. ])`",
        ),
        (
            "part(\"plate\", solid)",
            "put it in a design: `design(parts: [ .. ])`",
        ),
        (
            "[part(\"plate\", solid)?]",
            "put them in a design: `design(parts: list)`",
        ),
        (
            "solid",
            "make a part of it, in a design: `design(parts: [part(\"name\", solid)?])`",
        ),
    ] {
        let source = Source::new(
            "example.bcad",
            format!(
                "fn build() -> Result<Design> {{
    let solid = box(width: 4mm, depth: 4mm, height: 8mm, center: (0mm, 0mm, 4mm))?
    {gives}
}}
"
            ),
        );
        let outcome = run_with(&source, &[]);
        let [problem] = errors(&outcome)[..] else {
            panic!("{gives}: {:#?}", outcome.checked.problems);
        };
        assert_eq!(
            (problem.code_text(), problem.hint.as_deref()),
            ("type_mismatch", Some(hint)),
            "{gives}"
        );
    }
}

#[test]
fn a_step_takes_the_description_and_not_its_answer() {
    let block = "let block = box(width: 4mm, depth: 4mm, height: 8mm, center: (0mm, 0mm, 4mm))?";
    for (call, hint) in [
        (
            "block.fillet(block.edges(edges().along(Z)), radius: 1mm)?",
            "the step asks the solid itself: write `edges().along(Z)` alone",
        ),
        (
            "fillet(block, block.edges(edges().along(Z))?, radius: 1mm)?",
            "the step asks the solid itself: write `edges().along(Z)` alone",
        ),
        (
            "block.shell(open: block.faces(faces().facing(Z))?, wall: 1mm)?",
            "the step asks the solid itself: write `faces().facing(Z)` alone",
        ),
    ] {
        let found = told_by(&format!("{block}\nlet _made = {call}"));
        assert_eq!(found.len(), 1, "{call}: {found:?}");
        assert_eq!(
            (&*found[0].0, &*found[0].2),
            ("type_mismatch", hint),
            "{call}"
        );
    }
}
