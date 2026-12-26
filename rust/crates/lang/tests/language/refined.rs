//! Types with a condition through the language entry points

use feruscad::Printer;
use feruscad_lang::diagnostic::Code;
use feruscad_lang::source::Source;
use feruscad_lang::{Job, Limits, check_only, check_sizes, run};

use super::model::{errors, run_with};

const MODEL: &str = r#"
struct Shell { wall: Wall }
type Wall = Length where value >= 0.8mm

/// The thickness
input wall: Wall = 0.8mm in 0mm..=4mm

fn keep(value: Wall) -> Wall { value }
fn thicken(wall: Wall) -> Wall { Wall(value: wall + 0.2mm) }
fn shell(wall: Wall) -> Shell { Shell(wall) }

fn build() -> Result<Design> {
    let shell = shell(keep(thicken(wall)))
    let more: List<Wall> = [shell.wall, wall]
    let total: Length = more.sum()
    let base: Length = max(total, wall)
    design(parts: [part("shell", box(width: shell.wall, depth: base, height: 4mm, center: (0mm, 0mm, 2mm))?)?])
}
"#;

fn source(text: impl Into<String>) -> Source {
    Source::new("refined.fcad", text)
}

#[test]
fn checked_values_cross_signatures_fields_and_geometry() {
    let source = source(MODEL);
    let checked = check_only(&source);
    assert!(checked.problems.is_empty(), "{:?}", checked.problems);
    assert_eq!(checked.inputs[0].ty, "Wall");
    assert_eq!(checked.inputs[0].default, "0.8mm");
    for sizes in [&[][..], &["wall=0.08cm"]] {
        let outcome = run_with(&source, sizes);
        assert!(outcome.design.is_some(), "{:?}", outcome.checked.problems);
    }
}

#[test]
fn unrefined_and_other_refined_types_need_explicit_construction() {
    for (body, found) in [
        ("keep(1mm)", "Length"),
        ("keep(Other(1mm))", "Other"),
        ("keep(wall * 2)", "Length"),
        ("keep(max(wall, wall))", "Length"),
        ("keep([wall, wall].sum())", "Length"),
        ("keep(0)", "Int"),
    ] {
        let text = MODEL.replace("keep(thicken(wall))", body);
        let source = source(format!("type Other = Length where value > 0\n{text}"));
        let checked = check_only(&source);
        let problem = checked
            .problems
            .iter()
            .find(|p| p.code == Code::TypeMismatch)
            .expect(body);
        assert_eq!(problem.expected.as_deref(), Some("Wall"));
        assert_eq!(problem.found.as_deref(), Some(found));
        assert!(
            problem
                .hint
                .as_deref()
                .is_some_and(|hint| hint.contains("Wall(")),
            "{problem:?}"
        );
    }
}

#[test]
fn returned_annotated_and_record_values_cannot_bypass_the_check() {
    for (old, new) in [
        (
            "fn keep(value: Wall) -> Wall { value }",
            "fn keep(value: Wall) -> Wall { 1mm }",
        ),
        (
            "let total: Length = more.sum()",
            "let total: Wall = more.sum()",
        ),
        ("Shell(wall)", "Shell(wall: 1mm)"),
        ("[shell.wall, wall]", "[shell.wall, 1mm]"),
    ] {
        let checked = check_only(&source(MODEL.replace(old, new)));
        assert!(
            checked.problems.iter().any(|p| p.code == Code::TypeMismatch
                && matches!(p.expected.as_deref(), Some("Wall" | "List<Wall>"))),
            "{:?}",
            checked.problems
        );
    }
}

#[test]
fn constructors_refuse_bad_values_at_the_call() {
    for size in ["0.79mm", "0mm", "0"] {
        let call = format!("Wall({size})");
        let source = source(MODEL.replace("Wall(value: wall + 0.2mm)", &call));
        assert!(!check_only(&source).is_refused());
        let outcome = run_with(&source, &[]);
        let problems = errors(&outcome);
        assert_eq!(problems.len(), 1, "{problems:?}");
        let problem = problems[0];
        assert_eq!(problem.code, Code::RefinementFailed);
        assert_eq!(source.slice(problem.span), call);
        assert_eq!(
            problem.found.as_deref(),
            Some(if size == "0" { "0mm" } else { size })
        );
        assert_eq!(problem.expected.as_deref(), Some("value >= 0.8mm"));
        assert!(problem.message.contains("Wall"));
        assert_eq!(source.slice(problem.notes[0].span), "value >= 0.8mm");
    }
}

#[test]
fn input_defaults_and_overrides_are_checked_at_the_boundary() {
    let model = source(MODEL);
    let read = |_: feruscad_lang::FileName<'_>| unreachable!("the model has no file input");
    let sizes = [("wall".into(), "0.79mm".into())];
    let checked = check_sizes(&model, &sizes, &read);
    let outcome = run_with(&model, &["wall=0.79mm"]);
    let problems = errors(&outcome);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(checked.problems, [problems[0].clone()]);
    let problem = problems[0];
    assert_eq!(problem.code, Code::RefinementFailed);
    assert_eq!(problem.argument.as_deref(), Some("wall=0.79mm"));
    assert_eq!(model.slice(problem.span), "wall");
    assert!(outcome.design.is_none());

    for default in ["0.79mm", "Wall(0.79mm)"] {
        let bad = MODEL.replace("= 0.8mm in", &format!("= {default} in"));
        let bad = source(bad);
        let checked = check_only(&bad);
        assert!(
            checked
                .problems
                .iter()
                .any(|p| p.code == Code::RefinementFailed && bad.slice(p.span) == default),
            "{:?}",
            checked.problems
        );
    }
    let explicit = source(MODEL.replace("= 0.8mm in", "= Wall(0.8mm) in"));
    assert!(!check_only(&explicit).is_refused());
}

#[test]
fn non_finite_values_and_oversized_integers_are_refused() {
    let model = source(MODEL);
    for size in ["wall=NaN", "wall=1e999mm", "wall=inf"] {
        let outcome = run_with(&model, &[size]);
        assert_eq!(errors(&outcome)[0].code, Code::UnreadableSize);
        assert!(outcome.design.is_none());
    }
    let non_finite = source(MODEL.replace("wall + 0.2mm", "wall * (0 / 0)"));
    assert_eq!(errors(&run_with(&non_finite, &[]))[0].code, Code::NotFinite);
    let predicate = source(MODEL.replace("value >= 0.8mm", "value >= 0.8mm || 1 / 0 > 0"));
    let outcome = run_with(&predicate, &["wall=0.7mm"]);
    let problem = errors(&outcome)[0];
    assert_eq!(problem.code, Code::NotFinite);
    assert_eq!(problem.argument.as_deref(), Some("wall=0.7mm"));
    assert!(problem.notes.iter().any(|note| note.text.contains("0.7mm")));

    let count = source(
        MODEL
            .replace(
                "type Wall = Length where value >= 0.8mm",
                r#"
type Count = Int where -value < 0
/// The count
input count: Count = 4 in 1..=9007199254740992
type Wall = Length where value >= 0.8mm
"#,
            )
            .replace(
                "let total: Length = more.sum()",
                "let total: Length = more.sum() * count",
            ),
    );
    let outcome = run_with(&count, &["count=9007199254740993"]);
    assert!(outcome.design.is_none());
    assert_eq!(errors(&outcome)[0].code, Code::SizeOutOfRange);

    let overflow = source(count.text().replace("-value < 0", "value + 1 > 0"));
    let outcome = run_with(&overflow, &["count=9007199254740992"]);
    assert!(outcome.design.is_none());
    assert_eq!(errors(&outcome)[0].code, Code::WholeTooLarge);
}

#[test]
fn conditions_use_typed_scalar_expressions() {
    let typed = source(
        format!(
            r#"
type Tilt = Angle where value > 0 && value < 90deg
type Factor = Number where value > 0 && value <= 2
type Count = Int where value >= 1 && value % 2 == 0
fn slope(tilt: Tilt, factor: Factor, count: Count) -> Number {{
    sin(tilt) * factor * count
}}
{MODEL}
"#
        )
        .replace(
            "let base: Length = max(total, wall)",
            "let base = max(total, wall) * slope(Tilt(30deg), Factor(1), Count(2))",
        ),
    );
    let outcome = run_with(&typed, &[]);
    assert!(outcome.design.is_some(), "{:?}", outcome.checked.problems);
    for (condition, expected) in [
        ("value > 1deg", Code::UnitMismatch),
        ("value + 0mm", Code::TypeMismatch),
        ("value > wall", Code::BadRefinement),
        ("dbg(value) > 0mm", Code::BadRefinement),
    ] {
        let checked = check_only(&source(MODEL.replace("value >= 0.8mm", condition)));
        assert!(
            checked.problems.iter().any(|p| p.code == expected),
            "{:?}",
            checked.problems
        );
    }
}

#[test]
fn each_new_boundary_uses_the_budget_and_pass_through_does_not() {
    let model = source(MODEL);
    let sizes = [("wall".into(), "1mm".into())];
    let job = |source, steps, sizes| {
        run(&Job {
            source,
            sizes,
            printer: Printer::unmeasured(),
            limits: Limits {
                steps,
                ..Limits::default()
            },
            read: &|_| unreachable!("the model has no file input"),
        })
    };
    let outcome = job(&model, 0, &sizes);
    let problem = errors(&outcome)[0];
    assert_eq!(problem.code, Code::TooManySteps);
    assert_eq!(problem.argument.as_deref(), Some("wall=1mm"));

    // A global constructor is the first step. Reading its result just reads the stored scalar.
    let model = source(
        MODEL
            .replace("fn build()", "let made = Wall(1mm)\nfn build()")
            .replace("keep(thicken(wall))", "keep(made)"),
    );
    let outcome = job(&model, 0, &[]);
    let problem = errors(&outcome)[0];
    assert_eq!(problem.code, Code::TooManySteps);
    assert_eq!(model.slice(problem.span), "Wall(1mm)");
    let minimum = (1..30)
        .find(|steps| job(&model, *steps, &[]).design.is_some())
        .unwrap();
    let same = source(
        model
            .text()
            .replace("let made = Wall(1mm)", "let made = wall"),
    );
    assert!(job(&same, minimum - 1, &[]).design.is_some());
    assert!(job(&same, minimum - 2, &[]).design.is_none());
}

#[test]
fn tuples_with_refined_lengths_infer_as_points() {
    let model = source(MODEL.replace(
        "let base: Length = max(total, wall)",
        r#"let base: Length = (wall, wall).x + total
    let center = (wall, wall, 0)
    let _point: Point3 = center"#,
    ));
    let outcome = run_with(&model, &[]);
    assert!(outcome.design.is_some(), "{:?}", outcome.checked.problems);
}

#[test]
fn a_number_beside_a_refined_length_in_a_point_needs_a_unit() {
    let model = source(MODEL.replace(
        "let base: Length = max(total, wall)",
        "let _point = (wall, 2)\n    let base: Length = max(total, wall)",
    ));
    let checked = check_only(&model);
    let [problem] = &checked.problems[..] else {
        panic!("{:?}", checked.problems);
    };
    assert_eq!(problem.code, Code::MissingUnit);
    assert_eq!(model.slice(problem.span), "2");
}

#[test]
fn whole_number_patterns_match_refined_ints() {
    let model = source(
        format!(
            r#"
type Count = Int where value > 0
fn label(n: Count) -> Text {{ match n {{ 1 => "one", _ => "many" }} }}
{MODEL}
"#
        )
        .replace(
            "let shell = shell",
            "dbg(label(Count(1)))\n    dbg(label(Count(2)))\n    let shell = shell",
        ),
    );
    let outcome = run_with(&model, &[]);
    assert!(outcome.design.is_some(), "{:?}", outcome.checked.problems);
    let log: Vec<_> = outcome.log.iter().map(|(_, text)| text.as_str()).collect();
    assert_eq!(log, ["label(Count(1)) = one", "label(Count(2)) = many"]);
}

#[test]
fn whole_number_patterns_on_refined_lengths_suggest_a_comparison() {
    let model = source(MODEL.replace(
        "let base: Length = max(total, wall)",
        "let base = match wall { 1 => total, _ => wall }",
    ));
    let checked = check_only(&model);
    let problem = checked
        .problems
        .iter()
        .find(|p| p.code == Code::TypeMismatch)
        .unwrap();
    assert_eq!(model.slice(problem.span), "1");
    assert_eq!(problem.hint.as_deref(), Some("compare sizes with `if`"));
}

#[test]
fn widening_refined_lists_uses_no_steps_or_elements() {
    const COUNT: u64 = 4096;
    for (parameter, argument, count) in [
        ("List<Length>", "walls", "values.len()"),
        (
            "List<List<Length>>",
            "[walls]",
            "values.first().or([]).len()",
        ),
    ] {
        let model = source(
            format!("{MODEL}\nfn count(values: {parameter}) -> Int {{ {count} }}\n").replace(
                "let shell = shell",
                &format!(
                    "let walls = for _ in 0..{COUNT} {{ wall }}\n    let values = {argument}\n    dbg(count(values))\n    let shell = shell"
                ),
            ),
        );
        // Each budget allows the model to build the list once.
        for limits in [
            Limits {
                steps: COUNT + 128,
                ..Limits::default()
            },
            Limits {
                elements: COUNT + 8,
                ..Limits::default()
            },
        ] {
            let outcome = run(&Job {
                source: &model,
                sizes: &[],
                printer: Printer::unmeasured(),
                limits,
                read: &|_| unreachable!("the model has no file input"),
            });
            assert!(
                outcome.design.is_some(),
                "{parameter}, {limits:?}: {:?}",
                outcome.checked.problems
            );
            assert_eq!(outcome.log[0].1, format!("count(values) = {COUNT}"));
        }
    }
}

#[test]
fn a_core_method_on_a_refined_result_suggests_question_mark() {
    let model = source(format!(
        "{MODEL}\nfn size(r: Result<Wall>) -> Length {{ r.abs() }}\n"
    ));
    let checked = check_only(&model);
    let [problem] = &checked.problems[..] else {
        panic!("{:?}", checked.problems);
    };
    assert_eq!(problem.code, Code::IgnoredFailure);
    assert_eq!(model.slice(problem.span), "r");
    assert_eq!(problem.hint.as_deref(), Some("write `r?`"));
}

#[test]
fn a_model_function_can_hide_a_core_method_on_a_refined_receiver() {
    let model = source(format!(
        "{MODEL}\nfn abs(x: Text) -> Text {{ x }}\nfn size(w: Wall) -> Length {{ w.abs() }}\n"
    ));
    let checked = check_only(&model);
    let [problem] = &checked.problems[..] else {
        panic!("{:?}", checked.problems);
    };
    assert_eq!(problem.code, Code::TypeMismatch);
    assert_eq!(model.slice(problem.span), "w");
    assert_eq!(
        problem.hint.as_deref(),
        Some("for the `abs` of the language, give the function of the model another name"),
    );
    assert_eq!(model.slice(problem.notes[0].span), "abs");
}
