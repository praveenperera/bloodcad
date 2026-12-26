//! What the second evaluator says by itself, without the product

use std::collections::BTreeSet;

use feruscad_language_reference::answer::{Answer, Case, Limits, Problem, Written};
use feruscad_language_reference::compare::compare;
use feruscad_language_reference::edges;
use feruscad_language_reference::generate::{Chance, Maker};
use feruscad_language_reference::host::{Host, NAMES};
use feruscad_language_reference::mistakes::{KINDS_OF, plant, shuffled};
use feruscad_language_reference::reduce::smaller;
use feruscad_language_reference::run::{Told, ask, on_large_stack};
use feruscad_language_reference::shapes::Verdict;
use feruscad_language_reference::sources::{all_in, around};

fn run(text: &str) -> Told {
    let case = Case {
        text: text.into(),
        ..Case::default()
    };
    on_large_stack(|| ask(&case, &Host::new()))
}

fn log_of(items: &str, steps: &str) -> Vec<String> {
    let told = run(&around(items, steps));
    assert_eq!(told.answer.first_error(), None, "{items} {steps}");
    let value = |own: String| own.rsplit(" = ").next().unwrap_or_default().to_string();
    let log = told.answer.log.into_iter();
    log.map(|own| value(own.2)).collect()
}

/// The code of the first error, and the text that it is about
fn error_of(items: &str, steps: &str) -> (String, String) {
    let text = around(items, steps);
    let told = run(&text);
    let error = told.answer.first_error().expect("an error");
    (error.code.clone(), text[error.start..error.end].into())
}

#[test]
fn the_whole_model_of_the_documentation_runs() {
    let all = all_in(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../docs/language.md").as_ref());
    let all = all.expect("the documentation");
    let told = on_large_stack(|| ask(&all[0].case, &Host::new()));
    assert_eq!(told.answer.first_error(), None);
    assert!(told.answer.made);
    // the documentation does not say how wide `printer.hole` is, so the holes are left open
    assert!(told.used[0] > 10);
}

#[test]
fn test_cases_leave_an_ordinary_build_alone() {
    let items = r#"test "other sizes" {
        given width = 10mm
        refuses "refused"
    }"#;
    assert_eq!(log_of(items, "dbg(1)"), ["1"]);
}

#[test]
fn shapes_with_a_formula_have_their_size() {
    let told = run(&around("", "dbg(1)"));
    let block = &told.answer.parts[0];
    assert_eq!(block.name, "block");
    assert_eq!(block.bounds, [-10.0, -2.5, -2.5, 10.0, 2.5, 2.5]);
    assert_eq!(block.volume, (500.0, 500.0));
}

#[test]
fn values_have_the_bits_that_the_units_ask_for() {
    let steps =
        "dbg(2mm * 3mm)\ndbg(6mm / 3mm)\ndbg(7 / 2)\ndbg(-7 % 2)\ndbg((-7).div(2))\ndbg(0.1 + 0.2)";
    let lines = ["6mm2", "2", "3.5", "1", "-4", "0.3"];
    assert_eq!(log_of("", steps), lines);
}

#[test]
fn arguments_run_in_the_order_of_the_parameters() {
    let items = "fn f(a: Int, b: Int) -> Int { a - b }";
    assert_eq!(
        log_of(items, "dbg(f(b: dbg(1), a: dbg(2)))"),
        ["2", "1", "1"]
    );
}

#[test]
fn errors_have_their_code_and_place() {
    let own = |code: &str, at: &str| (code.to_string(), at.to_string());
    assert_eq!(error_of("", "dbg(1mm + 2s)").0, "unit_mismatch");
    assert_eq!(error_of("", "dbg(1mm + 2)"), own("missing_unit", "2"));
    assert_eq!(error_of("", "dbg(nobody)"), own("unknown_name", "nobody"));
    assert_eq!(error_of("", "dbg(1 / 0)"), own("not_finite", "1 / 0"));
    assert_eq!(error_of("", "dbg([1, 2][2])").0, "bad_index");
}

#[test]
fn limits_end_a_run_at_the_step_that_is_one_too_many() {
    let case = |steps| Case {
        text: around("", "for i in 0..10 { dbg(i) }"),
        limits: Limits {
            steps: Some(steps),
            ..Limits::default()
        },
        ..Case::default()
    };
    let host = Host::new();
    let used = ask(&case(1000), &host).used[0];
    assert_eq!(ask(&case(used), &host).answer.first_error(), None);
    let told = ask(&case(used - 1), &host);
    let error = told.answer.first_error().expect("the limit");
    assert_eq!(error.code, "too_many_steps");
}

#[test]
fn generated_programs_pass_the_check_and_their_mistakes_do_not() {
    let host = Host::new();
    let mut refused = [0; KINDS_OF.len()];
    let mut planted = [0; KINDS_OF.len()];
    on_large_stack(|| {
        for seed in 0..300 {
            let text = Maker::program(seed, seed as usize % 25);
            let case = |text| Case {
                text,
                ..Case::default()
            };
            let told = ask(&case(text.clone()), &host);
            assert!(told.runs, "{:?}\n{text}", told.answer.first_error());
            let at = seed as usize % KINDS_OF.len();
            if let Some(text) = plant(&text, KINDS_OF[at], &mut Chance::new(seed)) {
                planted[at] += 1;
                refused[at] += usize::from(!ask(&case(text), &host).runs);
            }
        }
    });
    for (at, kind) in KINDS_OF.iter().enumerate() {
        // some mistakes make another program that is fine, such as another range
        assert!(
            planted[at] > 10 && refused[at] > 0,
            "{kind}: {refused:?} of {planted:?}"
        );
    }
}

#[test]
fn an_answer_with_one_thing_changed_is_told_and_survives_the_pipe() {
    let case = Case {
        text: around("", "dbg(1mm)\ndbg(2)"),
        ..Case::default()
    };
    let host = Host::new();
    let told = ask(&case, &host);
    let read = Answer::read(&mut told.answer.write().as_bytes()).expect("an answer");
    assert_eq!(read, told.answer);
    assert_eq!(compare(&case, &told, &read), None);

    let mut swapped = read.clone();
    swapped.log.swap(0, 1);
    let mut lost = read.clone();
    lost.log.pop();
    let mut unmade = read.clone();
    unmade.made = false;
    let mut moved = read.clone();
    moved.parts[0].bounds[5] += 1e-3;
    for (other, kind) in [
        (swapped, "log"),
        (lost, "log"),
        (unmade, "made"),
        (moved, "parts"),
    ] {
        let found = compare(&case, &told, &other).expect("a difference");
        assert_eq!(found.kind, kind);
    }
}

#[test]
fn a_program_shrinks_to_what_shows_the_difference() {
    let text = around(
        "fn f(x: Int) -> Int { x }",
        "dbg(f(1))\nlet z = dbg(3.div(2) + 1)\ndbg(z)",
    );
    let small = smaller(&text, |own| own.contains(".div("));
    assert!(small.len() <= 7, "{small}");
}

#[test]
fn the_order_of_the_items_does_not_matter() {
    let host = Host::new();
    let mut moved = 0;
    on_large_stack(|| {
        for seed in 0..60 {
            let text = Maker::program(seed, seed as usize % 12);
            let other = shuffled(&text, &mut Chance::new(seed));
            moved += usize::from(text != other);
            let run = |text: String| {
                let case = Case {
                    text,
                    ..Case::default()
                };
                let told = ask(&case, &host);
                let log = told.answer.log.into_iter().map(|own| own.2);
                (told.runs, log.collect::<Vec<_>>())
            };
            assert_eq!(run(text.clone()), run(other), "{text}");
        }
    });
    assert!(moved > 50);
}

#[test]
fn a_failed_check_that_nobody_answers_ends_the_run() {
    let counted = "fn of(x: Int) -> Result<Int> { ensure(x > 0, \"small\")?\n x }";
    let both = "fn all(x: Int) -> Result<()> { ensure(x > 0, \"small\") }";
    for (items, steps, place) in [
        ("", "let _ = ensure(false, \"no\")", "ensure(false, \"no\")"),
        (both, "let _ = all(0)", "ensure(x > 0, \"small\")"),
    ] {
        let error = error_of(items, steps);
        assert_eq!(error, ("unanswered_check".into(), place.into()), "{steps}");
        assert!(!run(&around(items, steps)).answer.made);
    }
    // a name, or a function that could give a value
    for (items, steps, warned) in [
        ("", "let _fits = ensure(false, \"no\")", 0),
        (counted, "let _ = of(0)", 1),
    ] {
        let told = run(&around(items, steps));
        let problems = told.answer.problems.iter();
        let codes = problems.filter(|own| own.code == "unanswered_failure");
        assert_eq!(codes.count(), warned, "{steps}");
        assert!(told.answer.made, "{steps}");
    }
}

#[test]
fn a_call_that_fails_takes_its_other_failures_along_and_build_does_not() {
    let of = "fn of(x: Int) -> Result<Int> { let all = [ensure(false, \"first\"), ensure(x > 0, \"second\")]\n all[1]?\n x }";
    let warned = |told: &Told| {
        let problems = told.answer.problems.iter();
        let codes = problems.filter(|own| own.code == "unanswered_failure");
        codes.count()
    };
    let caught = run(&around(of, "dbg(match of(0) { Ok(x) => x, Err(_) => 7 })"));
    assert_eq!(warned(&caught), 0);
    assert!(caught.answer.made);
    let text = "//! x\n\nfn build() -> Result<Design> {\n    let all = [ensure(false, \"first\"), ensure(false, \"second\")]\n    all[1]?\n    design(parts: [])\n}\n";
    let ended = run(text);
    let error = ended.answer.first_error().expect("an error");
    assert_eq!(&text[error.start..error.end], "ensure(false, \"second\")");
    assert_eq!(warned(&ended), 1);
}

#[test]
fn a_requirement_on_an_earlier_shape_needs_one_like_it_on_the_last() {
    let model = |asked: &str| {
        format!(
            "//! x\n\nfn block(size: Length) -> Result<Part> {{\n    part(\"a\", box(width: size, depth: 5mm, height: 5mm, center: (0mm, 0mm, 0mm))?)\n}}\n
fn build() -> Result<Design> {{\n    let early = [volume_at_most(block(8mm)?, 9cm3)?]\n    let last = block(9mm)?\n    let all = [early, [{asked}]]\n    design(parts: [last], requirements: all[1])\n}}\n"
        )
    };
    let error = |asked| {
        let told = run(&model(asked));
        told.answer.first_error().map(|own| own.code.clone())
    };
    assert_eq!(error("volume_at_most(last, 5cm3)?"), None);
    let lost = Some("lost_requirement".to_string());
    assert_eq!(error("volume_at_least(last, 1mm3)?"), lost);
}

#[test]
fn design_role_faults_agree_with_the_product() {
    // The product agreement suite also runs these same edge cases through both evaluators.
    let cases = edges::all();
    for (name, code, call) in [
        (
            "all-reference design",
            "bad_count",
            "design(parts: [bought])",
        ),
        (
            "seat between printed parts",
            "bad_options",
            "design(parts: [base, top], fits: [seats(base, top)?])",
        ),
    ] {
        let case = &cases.iter().find(|own| own.name == name).unwrap().case;
        let told = on_large_stack(|| ask(case, &Host::new()));
        let start = case.text.find(call).unwrap();
        let error = Problem {
            error: true,
            code: code.into(),
            start,
            end: start + call.len(),
            size: None,
            message: String::new(),
        };
        let product = Answer {
            problems: vec![error],
            ..Answer::default()
        };
        assert_eq!(compare(case, &told, &product), None, "{name}");
        assert_eq!(
            told.answer.first_error().map(|e| e.code.as_str()),
            Some(code)
        );
    }
}

#[test]
fn a_seat_for_a_reference_part_is_tracked_as_a_requirement() {
    let program = |selected: usize| {
        format!(
            r#"//! Seat
fn build() -> Result<Design> {{
    let solid = box(width: 10mm, depth: 10mm, height: 10mm, center: (0mm, 0mm, 0mm))?
    let base = part("base", solid)?
    let bearing = reference("bearing", solid.moved((0mm, 0mm, 10mm))?)?
    let seat = seats(bearing, base)?
    let options = [[seat], []]
    design(parts: [base, bearing], fits: options[{selected}])
}}
"#
        )
    };
    let kept = run(&program(0));
    assert!(kept.answer.made, "{:?}", kept.answer.problems);
    assert_eq!(kept.answer.parts.len(), 2);
    let omitted = program(1);
    let told = run(&omitted);
    let error = told.answer.first_error().expect("a lost seat");
    assert_eq!(error.code, "lost_requirement");
    assert_eq!(&omitted[error.start..error.end], "seats(bearing, base)");
}

#[test]
fn motion_clearance_replacements_keep_the_moving_and_still_roles() {
    for (call, drive) in [
        ("slide_clearance", "along: X, from: 0mm, to: 10mm"),
        ("turn_clearance", "around: Z, from: 0deg, to: 10deg"),
    ] {
        let model = |moving, still| {
            format!(
                r#"//! A moving arm and its guide
fn build() -> Result<Design> {{
    let early = part("arm", box(width: 2mm, depth: 2mm, height: 2mm, center: (0mm, 0mm, 1mm))?)?
    let arm = part("arm", box(width: 4mm, depth: 2mm, height: 2mm, center: (0mm, 0mm, 1mm))?)?
    let guide = part("guide", box(width: 2mm, depth: 2mm, height: 2mm, center: (0mm, 8mm, 1mm))?)?
    let old = [{call}(moving: early, still: guide, {drive}, gap: 1mm)?]
    let new = [{call}(moving: {moving}, still: {still}, {drive}, gap: 1mm)?]
    let all = [old, new]
    design(parts: [guide, arm], requirements: all[1])
}}
"#
            )
        };

        let told = run(&model("arm", "guide"));
        assert_eq!(told.answer.first_error(), None, "{call}");
        assert!(told.answer.made, "{call}");
        assert_eq!(told.asked, [("motion:guide+arm".into(), Verdict::Open)]);

        let swapped = model("guide", "arm");
        let told = run(&swapped);
        let error = told.answer.first_error().expect("the old motion is lost");
        assert_eq!(error.code, "lost_requirement");
        assert_eq!(
            &swapped[error.start..error.end],
            format!("{call}(moving: early, still: guide, {drive}, gap: 1mm)")
        );
    }
}

#[test]
fn slide_and_turn_clearance_for_the_same_parts_share_a_report_answer() {
    let told = run(r#"//! Two ways to move the same arm
fn build() -> Result<Design> {
    let arm = part("arm", box(width: 4mm, depth: 2mm, height: 2mm, center: (0mm, 0mm, 1mm))?)?
    let guide = part("guide", box(width: 2mm, depth: 2mm, height: 2mm, center: (0mm, 8mm, 1mm))?)?
    let slide = slide_clearance(moving: arm, still: guide, along: X, from: 0mm, to: 10mm, gap: 1mm)?
    let turn = turn_clearance(moving: arm, still: guide, around: Z, from: 0deg, to: 10deg, gap: 1mm)?
    design(parts: [arm, guide], requirements: [slide, turn])
}
"#);
    assert_eq!(told.answer.first_error(), None);
    assert!(told.answer.made);
    assert_eq!(told.asked, [("motion:arm+guide".into(), Verdict::Open)]);
}

#[test]
fn a_motion_needs_one_design_part_and_the_same_solid_for_each_matching_name() {
    let check = |parts: &str| {
        run(&format!(
            r#"//! A guide outside the design
fn build() -> Result<Design> {{
    let arm = part("arm", box(width: 4mm, depth: 2mm, height: 2mm, center: (0mm, 0mm, 1mm))?)?
    let guide = part("guide", box(width: 2mm, depth: 2mm, height: 2mm, center: (0mm, 8mm, 1mm))?)?
    let slide = slide_clearance(moving: arm, still: guide, along: X, from: 0mm, to: 10mm, gap: 1mm)?
    design(parts: [{parts}], requirements: [slide])
}}
"#
        ))
    };
    let valid = check("arm");
    assert!(valid.answer.made, "{:?}", valid.answer.problems);
    assert_eq!(valid.asked, [("motion:arm".into(), Verdict::Open)]);
    for (name, expected) in [("arm", "wrong_solid"), ("base", "unknown_part")] {
        let other = format!(
            r#"part("{name}", box(width: 8mm, depth: 2mm, height: 2mm, center: (0mm, 0mm, 1mm))?)?"#
        );
        let told = check(&other);
        assert_eq!(
            told.answer.first_error().map(|error| error.code.as_str()),
            Some(expected)
        );
    }
}

#[test]
fn a_design_judges_the_part_that_it_has() {
    let verdict = |last: u32, early: u32| {
        let part = |name: &str, size: u32| {
            format!(
                "    let {name} = part(\"a\", box(width: {size}mm, depth: 5mm, height: 5mm, center: (0mm, 0mm, 0mm))?)?\n"
            )
        };
        let told = run(&format!(
            "//! x\n\nfn build() -> Result<Design> {{\n{}{}    design(parts: [last], requirements: [volume_at_most(early, 210mm3)?])\n}}\n",
            part("last", last),
            part("early", early)
        ));
        told.asked
    };
    assert_eq!(
        verdict(9, 8),
        [("volume-at-most:a".to_string(), Verdict::Fails)]
    );
    assert_eq!(
        verdict(8, 9),
        [("volume-at-most:a".to_string(), Verdict::Holds)]
    );
}

#[test]
fn a_bare_zero_shows_with_the_unit_that_its_place_gives_it() {
    for own in [
        "0",
        "{ 0 }",
        "if 1 < 2 { 0 } else { 0 }",
        "match 1 { _ => 0 }",
    ] {
        let steps = format!("let v: Volume = dbg({own})\n dbg(v)");
        assert_eq!(log_of("", &steps), ["0mm3", "0mm3"], "{own}");
    }
    assert_eq!(log_of("", "dbg(0)"), ["0"]);
    // its place makes an `Option` of it, outside of `dbg`
    for own in ["3", "if 1 < 2 { 3 } else { 4 }"] {
        let steps = format!("let v: Option<Int> = dbg({own})\n dbg(v)");
        assert_eq!(log_of("", &steps), ["3", "Some(3)"], "{own}");
    }
    // where it was found first
    let found = "enum E1 { C0 }\nlet v2: Volume = dbg((match E1.C0 { .C0 => 0 }))";
    assert_eq!(log_of(found, "let _v = v2"), ["0mm3"]);
}

#[test]
fn steps_at_the_ends_of_what_is_allowed_stand_in_a_function() {
    let steps = edges::all().into_iter();
    let steps = steps.filter(|own| own.name.starts_with("step ") || own.name.starts_with("build "));
    let mut count = 0;
    for own in steps {
        count += 1;
        let told = on_large_stack(|| ask(&own.case, &Host::new()));
        // steps outside of a function would be refused for that alone, and test nothing
        let outside = |own: &Problem| own.message.starts_with("expected an item");
        assert!(
            !told.answer.first_error().is_some_and(outside),
            "{}",
            own.name
        );
    }
    assert!(count > 800, "{count} programs");
}

#[test]
fn a_let_in_a_loop_that_loses_a_change_is_refused() {
    assert_eq!(
        error_of("", "let x = 1\nfor i in 0..3 { let x = x + i }\ndbg(x)"),
        ("lost_change".into(), "x".into())
    );
    assert_eq!(
        log_of(
            "",
            "let x = 1\nfor i in 0..3 { let x = x + i\ndbg(x) }\ndbg(x)"
        ),
        ["1", "2", "3", "1"]
    );
}

#[test]
fn same_span_different_error_code_is_reason_not_order() {
    let case = Case {
        text: around("", "dbg(1mm + 2s)"),
        ..Case::default()
    };
    let told = on_large_stack(|| ask(&case, &Host::new()));
    assert!(!told.runs);
    let mut other = told.answer.clone();
    other.problems[0].code = "type_mismatch".into();
    let found = compare(&case, &told, &other).expect("a difference");
    assert_eq!(found.kind, "reason");
}

#[test]
fn non_mutual_multi_error_is_not_treated_as_order() {
    let case = Case {
        text: around("", "dbg(1mm + 2s)\ndbg(nobody)"),
        ..Case::default()
    };
    let told = on_large_stack(|| ask(&case, &Host::new()));
    let first = told
        .answer
        .problems
        .iter()
        .find(|own| own.error && own.code == "unit_mismatch")
        .expect("unit_mismatch error")
        .clone();
    let second = told
        .answer
        .problems
        .iter()
        .find(|own| own.error && own.code == "unknown_name")
        .expect("unknown_name error")
        .clone();
    // genuine mutual reordering (two distinct errors sharing the first span in opposite order) is `order`
    let mut own_tied = told.clone();
    let mut second_at_first = second.clone();
    second_at_first.start = first.start;
    second_at_first.end = first.end;
    own_tied.answer.problems = vec![first.clone(), second_at_first.clone()];
    let mut swapped = own_tied.answer.clone();
    swapped.problems.swap(0, 1);
    assert_eq!(own_tied.answer.first_error().unwrap().code, "unit_mismatch");
    assert_eq!(swapped.first_error().unwrap().code, "unknown_name");
    let found = compare(&case, &own_tied, &swapped).expect("an ordering difference");
    assert_eq!(found.kind, "order");
    // dropping the reference's first error (one-sided containment) must NOT be `order`
    let mut dropped_first = told.answer.clone();
    dropped_first.problems = vec![second];
    let found = compare(&case, &told, &dropped_first).expect("a real mismatch");
    assert_eq!(found.kind, "reason");
    // a spurious first error absent from the reference must NOT be `order`
    let mut spurious = told.answer.clone();
    spurious.problems.insert(
        0,
        Problem {
            error: true,
            code: "unknown_type".into(),
            start: 0,
            end: 1,
            size: None,
            message: "spurious".into(),
        },
    );
    let found = compare(&case, &told, &spurious).expect("a real mismatch");
    assert_eq!(found.kind, "reason");
}

#[test]
fn per_value_roughness_keeps_exact_ints_and_bits_strict() {
    let case = Case {
        text: around(
            "",
            "dbg(10000000000)\ndbg(atan2(0mm, -1mm))\ndbg((10000000000, sin(1deg) * 1000000000))\ndbg(round(10000000000.0))",
        ),
        ..Case::default()
    };
    let told = on_large_stack(|| ask(&case, &Host::new()));
    assert_eq!(told.answer.first_error(), None);
    // off-by-1 on an exact large Int must fail even though atan2/sin appear in the same program
    let mut bad_int = told.answer.clone();
    bad_int.log[0].2 = bad_int.log[0].2.replace("10000000000", "10000000001");
    let found = compare(&case, &told, &bad_int).expect("exact Int mismatch");
    assert_eq!(found.kind, "log");
    // off-by-1 on an exact Int inside a tuple alongside a rough sin() must ALSO fail
    let mut bad_tuple_int = told.answer.clone();
    bad_tuple_int.log[2].2 = bad_tuple_int.log[2]
        .2
        .replace("= (10000000000,", "= (10000000001,");
    let found = compare(&case, &told, &bad_tuple_int).expect("exact Int in tuple mismatch");
    assert_eq!(found.kind, "log");
    // off-by-1 on an exact rounded value alongside atan2/sin must ALSO fail
    let mut bad_round = told.answer.clone();
    bad_round.log[3].2 = bad_round.log[3].2.replace("10000000000", "10000000001");
    let found = compare(&case, &told, &bad_round).expect("exact round mismatch");
    assert_eq!(found.kind, "log");
    // a tiny within-1e-9 delta on atan2 and on the rough tuple element is tolerated
    let sin_scaled = 1.0_f64.to_radians().sin() * 1e9;
    let rough_exact = format!("{sin_scaled:.6}");
    let rough_exact = rough_exact.trim_end_matches('0').trim_end_matches('.');
    let rough_close = format!("{:.6}", sin_scaled * (1.0 + 1e-10));
    let rough_close = rough_close.trim_end_matches('0').trim_end_matches('.');
    assert_ne!(rough_exact, rough_close);
    let mut close_rough = told.answer.clone();
    close_rough.log[1].2 = "atan2(0mm, -1mm) = 180.00000001deg".into();
    close_rough.log[2].2 = close_rough.log[2].2.replace(rough_exact, rough_close);
    assert_ne!(close_rough.log[2].2, told.answer.log[2].2);
    assert_eq!(compare(&case, &told, &close_rough), None);
    // a > 1e-9 delta on a rough value (both standalone and inside a tuple) must fail with `log`
    let mut far_atan = told.answer.clone();
    far_atan.log[1].2 = "atan2(0mm, -1mm) = 180.001deg".into();
    let found = compare(&case, &told, &far_atan).expect("large rough atan2 mismatch");
    assert_eq!(found.kind, "log");
    let rough_far = format!("{:.6}", sin_scaled * (1.0 + 1e-6));
    let rough_far = rough_far.trim_end_matches('0').trim_end_matches('.');
    let mut far_tuple = told.answer.clone();
    far_tuple.log[2].2 = far_tuple.log[2].2.replace(rough_exact, rough_far);
    let found = compare(&case, &told, &far_tuple).expect("large rough tuple element mismatch");
    assert_eq!(found.kind, "log");
}

#[test]
fn standalone_near_mismatch_is_rejected_on_readable_programs() {
    // scenario 1: single-error reference vs two-error product with nested enclosing span
    let single = Case {
        text: around("", "dbg(1mm + 2s)"),
        ..Case::default()
    };
    let told = on_large_stack(|| ask(&single, &Host::new()));
    let first = told.answer.first_error().expect("single error").clone();
    let mut product_two = Answer::default();
    product_two.problems.push(Problem {
        error: true,
        code: "type_mismatch".into(),
        start: first.start.saturating_sub(4),
        end: first.end + 1,
        size: None,
        message: "enclosing mismatch".into(),
    });
    product_two.problems.push(Problem {
        error: true,
        code: "unknown_name".into(),
        start: first.end + 2,
        end: first.end + 5,
        size: None,
        message: "extra error".into(),
    });
    let found = compare(&single, &told, &product_two).expect("must not be suppressed");
    assert_eq!(found.kind, "reason");
    // scenario 2: two-error reference vs single-error product with nested enclosing span
    let pair = Case {
        text: around("", "dbg(1mm + 2s)\ndbg(nobody)"),
        ..Case::default()
    };
    let told_pair = on_large_stack(|| ask(&pair, &Host::new()));
    let pair_first = told_pair.answer.first_error().expect("first error").clone();
    let mut product_one = Answer::default();
    product_one.problems.push(Problem {
        error: true,
        code: "missing_argument".into(),
        start: pair_first.start.saturating_sub(4),
        end: pair_first.end + 1,
        size: None,
        message: "dropped second error and changed first".into(),
    });
    let found = compare(&pair, &told_pair, &product_one).expect("must not be suppressed");
    assert_eq!(found.kind, "reason");
}

#[test]
fn minimum_and_maximum_volume_have_distinct_answer_ids() {
    let text = "//! x\n\nfn solid(size: Length) -> Result<Solid> {\n    box(width: size, depth: 5mm, height: 5mm, center: (0mm, 0mm, 0mm))\n}\n\nfn build() -> Result<Design> {\n    let a = part(\"a\", solid(9mm)?)?\n    let b = part(\"b\", solid(8mm)?.moved((40mm, 0mm, 0mm))?)?\n    let limits = [volume_at_most(a, 1cm3)?, volume_at_least(a, 1mm3)?, volume_at_most(b, 1cm3)?]\n    design(parts: [a, b], requirements: limits)\n}\n";
    let case = Case {
        text: text.into(),
        judged: true,
        ..Case::default()
    };
    let told = on_large_stack(|| ask(&case, &Host::new()));
    assert_eq!(told.answer.first_error(), None);
    let ids: Vec<&str> = told.asked.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(
        ids,
        ["volume-at-most:a", "volume-at-least:a", "volume-at-most:b"]
    );
    let mut other = told.answer.clone();
    other.asked = vec![
        "holds volume-at-most:a".into(),
        "holds volume-at-least:a".into(),
        "holds volume-at-most:b".into(),
    ];
    assert_eq!(compare(&case, &told, &other), None);

    for id in ["volume-at-most:a", "volume-at-least:a", "volume-at-most:b"] {
        let mut duplicate = other.clone();
        duplicate.asked.insert(0, format!("holds {id}"));
        let found = compare(&case, &told, &duplicate).expect("unexpected duplicate volume ID");
        assert_eq!(found.kind, "asked");
        assert_eq!(found.here, format!("one answer for {id}"));
        assert_eq!(found.there, format!("2 answers for {id}"));
    }
}

#[test]
fn reach_guessed_does_not_suppress_compile_or_non_open_errors() {
    let text = "//! x\n\nfn solid(size: Length) -> Result<Solid> {\n    box(width: size, depth: 5mm, height: 5mm, center: (0mm, 0mm, 0mm))\n}\n\nfn build() -> Result<Design> {\n    let a = part(\"a\", solid(9mm)?)?\n    let b = part(\"b\", solid(8mm)?.moved((40mm, 0mm, 0mm))?)?\n    let fits = [clearance(a, b, 0.2mm)?]\n    design(parts: [a, b], fits)\n}\n";
    let case = Case {
        text: text.into(),
        ..Case::default()
    };
    let told = on_large_stack(|| ask(&case, &Host::new()));
    assert_eq!(told.answer.first_error(), None);
    assert!(!told.open.is_empty());
    let &(open_start, open_end) = told.open.iter().next().expect("open clearance span");
    // a compile-time error or lost_requirement at the open clearance span must NOT be ignored
    for code in ["type_mismatch", "lost_requirement", "bad_index"] {
        let mut bad = Answer::default();
        bad.problems.push(Problem {
            error: true,
            code: code.into(),
            start: open_start,
            end: open_end,
            size: None,
            message: "unexpected".into(),
        });
        let found = compare(&case, &told, &bad).expect("non-geometry error must be reported");
        assert_eq!(found.kind, "refused", "{code}");
    }
    // a genuine geometry FaultCode at the open clearance span IS allowed
    let mut geom = Answer::default();
    geom.problems.push(Problem {
        error: true,
        code: "no_gap".into(),
        start: open_start,
        end: open_end,
        size: None,
        message: "geometry fault".into(),
    });
    assert_eq!(compare(&case, &told, &geom), None);
}

#[test]
fn nan_bounds_or_volume_from_product_are_rejected() {
    let case = Case {
        text: around("", "dbg(1)"),
        ..Case::default()
    };
    let told = on_large_stack(|| ask(&case, &Host::new()));
    let mut nan_bound = told.answer.clone();
    nan_bound.parts[0].bounds[0] = f64::NAN;
    assert_eq!(
        compare(&case, &told, &nan_bound).expect("NaN bound").kind,
        "parts"
    );
    let mut nan_vol = told.answer.clone();
    nan_vol.parts[0].volume = (f64::NAN, f64::NAN);
    assert_eq!(
        compare(&case, &told, &nan_vol).expect("NaN volume").kind,
        "parts"
    );
}

#[test]
fn misread_catches_duplicate_low_ends_and_wrong_end_count() {
    let case = Case {
        text: around("", "dbg(width)"),
        ..Case::default()
    };
    let told = on_large_stack(|| ask(&case, &Host::new()));
    let mut dup_low = told.answer.clone();
    dup_low.written = vec![
        Written {
            name: "width".into(),
            which: "default".into(),
            text: "20mm".into(),
        },
        Written {
            name: "width".into(),
            which: "end".into(),
            text: "1mm".into(),
        },
        Written {
            name: "width".into(),
            which: "end".into(),
            text: "1mm".into(),
        },
    ];
    assert_eq!(
        compare(&case, &told, &dup_low).expect("duplicate low").kind,
        "written"
    );
    let mut one_end = told.answer.clone();
    one_end.written = vec![
        Written {
            name: "width".into(),
            which: "default".into(),
            text: "20mm".into(),
        },
        Written {
            name: "width".into(),
            which: "end".into(),
            text: "1mm".into(),
        },
    ];
    assert_eq!(
        compare(&case, &told, &one_end)
            .expect("missing high end")
            .kind,
        "written"
    );
}

#[test]
fn missing_file_is_only_ignored_when_program_has_file_input() {
    let plain_case = Case {
        text: around("", "dbg(1)"),
        ..Case::default()
    };
    let plain_told = on_large_stack(|| ask(&plain_case, &Host::new()));
    let mut missing = Answer::default();
    missing.problems.push(Problem {
        error: true,
        code: "missing_file".into(),
        start: 0,
        end: 1,
        size: None,
        message: "no file".into(),
    });
    assert_eq!(
        compare(&plain_case, &plain_told, &missing)
            .expect("unexpected missing_file")
            .kind,
        "refused"
    );
    let file_case = Case {
        text: around("/// f\ninput scan: File = \"scan.stl\"", "dbg(1)"),
        ..Case::default()
    };
    let file_told = on_large_stack(|| ask(&file_case, &Host::new()));
    assert!(file_told.has_file_input);
    assert_eq!(compare(&file_case, &file_told, &missing), None);
}

#[test]
fn faults_find_errors_on_missing_product_binary() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_feruscad-language-reference"))
        .args(["faults", "/nonexistent-feruscad-product-binary", "1", "1"])
        .output()
        .expect("run feruscad-language-reference");
    assert!(
        !output.status.success(),
        "missing product binary must fail: {:?}",
        output.status
    );
    let err = String::from_utf8_lossy(&output.stderr);
    assert!(
        err.contains("failed"),
        "expected child failure message on stderr, got: {err}"
    );
}

#[test]
fn unexpected_duplicate_report_id_and_swapped_suffix_are_rejected() {
    let text = "//! x\n\nfn build() -> Result<Design> {\n    let a = part(\"a\", box(width: 9mm, depth: 5mm, height: 5mm, center: (0mm, 0mm, 0mm))?)?\n    design(parts: [a], requirements: [volume_at_most(a, 9cm3)?])\n}\n";
    let case = Case {
        text: text.into(),
        judged: true,
        ..Case::default()
    };
    let told = on_large_stack(|| ask(&case, &Host::new()));
    let mut bad_dup = told.answer.clone();
    bad_dup.asked = vec![
        "holds bed:a".into(),
        "holds bed:a".into(),
        "holds volume-at-most:a".into(),
    ];
    assert_eq!(
        compare(&case, &told, &bad_dup)
            .expect("unexpected duplicate ID")
            .kind,
        "asked"
    );
    let mut suffixed = told.answer.clone();
    suffixed.asked = vec!["holds volume-at-least:a".into()];
    assert_eq!(
        compare(&case, &told, &suffixed)
            .expect("unexpected suffix")
            .kind,
        "asked"
    );
}

#[test]
fn names_txt_keys_are_unique_and_signature_qualified() {
    let lines: Vec<&str> = NAMES.lines().collect();
    let unique: BTreeSet<&str> = lines.iter().copied().collect();
    assert_eq!(lines.len(), unique.len(), "names.txt has duplicate entries");
    assert!(lines.len() > 400);
    assert!(
        lines.iter().all(|line| line.contains(" :: ")),
        "all names.txt keys must include full signature and parameter index"
    );
}
