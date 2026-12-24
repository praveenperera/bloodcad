//! Values that a few lines make, and that would take work without an end to walk

use std::time::{Duration, Instant};

use bloodcad::Printer;
use bloodcad_lang::source::Source;
use bloodcad_lang::{Job, Limits, run};

use crate::model::{around, errors, run_with};

/// What `dbg` prints behind the equals signs, and the codes of the errors
fn values_and_codes(lines: &str) -> (Vec<String>, Vec<String>) {
    let source = Source::new("example.bcad", around(lines));
    let outcome = run_with(&source, &[]);
    let codes = errors(&outcome)
        .into_iter()
        .map(|own| own.code_text().to_string());
    let codes = codes.collect();
    let lines = outcome
        .log
        .iter()
        .filter_map(|(_, line)| line.rsplit_once(" = "));
    (lines.map(|(_, value)| value.to_string()).collect(), codes)
}

/// Lines where each one holds the one before it, in the form that `next` gives it
fn chain(first: &str, rounds: usize, next: impl Fn(&str, usize) -> String) -> String {
    let mut lines = format!("let a0 = {first}\n");
    for at in 1..=rounds {
        let before = format!("a{}", at - 1);
        lines += &format!("let a{at} = {}\n", next(&before, at));
    }
    lines
}

#[test]
fn a_type_that_grows_with_each_line_is_refused_at_once() {
    let declared: String = (1..=60)
        .map(|at| format!("struct S{at} {{ a: S{} }}\n", at - 1))
        .collect();
    let models = [
        // twice as many values in each line
        around(&chain("(1mm, true)", 60, |own, _| {
            format!("({own}, {own})")
        })),
        // so deep that walking or freeing it would end the stack
        around(&chain("1mm", 5000, |own, _| format!("[{own}]"))),
        around(&chain("1mm", 5000, |own, _| format!("Some({own})"))),
        format!("{}\nstruct S0 {{ a: Length }}\n{declared}", around("")),
    ];
    for model in models {
        let source = Source::new("example.bcad", model);
        let start = Instant::now();
        let outcome = run_with(&source, &[]);
        assert!(start.elapsed() < Duration::from_secs(5));
        let codes: Vec<&str> = errors(&outcome).iter().map(|own| own.code_text()).collect();
        assert!(codes.contains(&"too_deep"), "{codes:?}");
    }
    // what a person writes is far below the limits
    let (values, codes) = values_and_codes(&format!(
        "{}dbg(a20)",
        chain("1mm", 20, |own, _| format!("[{own}]"))
    ));
    assert_eq!(codes, [""; 0]);
    assert_eq!(values, [format!("{}1mm{}", "[".repeat(20), "]".repeat(20))]);
}

#[test]
fn a_value_that_holds_another_many_times_prints_one_short_line() {
    let lists = chain("[1, 2, 3, 4, 5, 6, 7, 8]", 20, |own, _| {
        format!("[{own}, {own}, {own}, {own}]")
    });
    let records: String = (1..=14)
        .map(|at| format!("struct S{at} {{ all: List<S{}> }}\n", at - 1))
        .collect();
    let of_records = chain("S0(a: 1mm)", 14, |own, at| {
        format!("S{at}(all: [{own}, {own}, {own}, {own}])")
    });
    let models = [
        (around(&format!("{lists}dbg(a20)")), "[[[["),
        (
            format!(
                "{}\nstruct S0 {{ a: Length }}\n{records}",
                around(&format!("{of_records}dbg(a14)"))
            ),
            "S14(all: [S13(all: [S12(",
        ),
    ];
    for (model, begins) in models {
        let source = Source::new("example.bcad", model);
        let start = Instant::now();
        let outcome = run_with(&source, &[]);
        assert!(start.elapsed() < Duration::from_secs(5));
        let [(_, line)] = &outcome.log[..] else {
            panic!("one line: {:?}", errors(&outcome));
        };
        let (_, value) = line.split_once(" = ").expect("it has a value");
        assert!(
            value.starts_with(begins) && value.ends_with(" .."),
            "{line}"
        );
        // 4000 letters and the two dots
        assert_eq!(value.len(), 4003);
    }
}

#[test]
fn a_step_of_the_sdk_gives_no_infinite_number() {
    let far = "let a = (1e200mm, 0mm, 0mm)\nlet b = (-1e200mm, 0mm, 0mm)\n";
    let solid = "let s = box(width: 9mm, depth: 9mm, height: 9mm, center: (0mm, 0mm, 0mm))?\n";
    for lines in [
        format!("{far}dbg(a.distance_to(b))"),
        "dbg((1e308mm, 0mm).distance_to((-1e308mm, 0mm)))".to_string(),
    ] {
        let (values, codes) = values_and_codes(&lines);
        assert_eq!(
            (values, codes),
            (vec![], vec!["not_finite".to_string()]),
            "{lines}"
        );
    }
    // no material is as dense as this, so the refusal comes before the mass is worked out
    let (values, codes) = values_and_codes(&format!("{solid}dbg(s.mass(1e306t / 1mm3)?)"));
    assert_eq!((values, codes), (vec![], vec!["out_of_range".to_string()]));
    // the largest mass still prints as something that reads back
    let (values, codes) = values_and_codes("dbg(1e306t)");
    assert_eq!((values, codes), (vec!["1e306 t".to_string()], vec![]));
}

#[test]
fn going_through_a_long_value_again_and_again_uses_the_steps_up() {
    let text = "let a0 = \"aaaaaaaaaa\"\nlet a1 = \"{a0}{a0}{a0}{a0}{a0}{a0}{a0}{a0}{a0}{a0}\"\n\
        let a2 = \"{a1}{a1}{a1}{a1}{a1}{a1}{a1}{a1}{a1}{a1}\"\nlet a3 = \"{a2}{a2}{a2}{a2}{a2}{a2}{a2}{a2}{a2}{a2}\"\n\
        let a4 = \"{a3}{a3}{a3}{a3}{a3}{a3}{a3}{a3}{a3}{a3}\"\nlet other = \"{a4}b\"\nlet same = \"{a4}c\"\n";
    let list = "let xs = for i in 0..200000 { i }\nlet lengths = for i in 0..200000 { 1mm }\n";
    let many = |step: &str| format!("dbg(for _i in 0..500000 with n = 0 {{ n + {step} }})");
    for lines in [
        format!("{text}{}", many("if other == same { 1 } else { 2 }")),
        format!(
            "{text}{}",
            many("(match other { \"b\" => 1, _ => 2 } + if other != same { 1 } else { 2 })")
        ),
        format!("{text}{}", many("a4.upper().len()")),
        format!("{list}{}", many("xs.sum()")),
        format!("{list}{}", many("(lengths.sum() / 1mm).floor()")),
    ] {
        let start = Instant::now();
        let (values, codes) = values_and_codes(&lines);
        let limits = [["too_many_steps"], ["text_too_long"]];
        assert!(
            values.is_empty() && limits.iter().any(|own| *own == codes[..]),
            "{codes:?}"
        );
        assert!(start.elapsed() < Duration::from_secs(10), "{lines}");
    }
    // how long it is takes no walk
    let lines = format!("{text}{list}{}", many("(a4.len() + xs.len())"));
    assert_eq!(
        values_and_codes(&lines),
        (vec!["150000000000".to_string()], vec![])
    );
}

#[test]
fn a_match_too_large_to_look_through_is_refused_and_never_run() {
    let names: Vec<char> = ('a'..='m').collect();
    let list = |form: &str| {
        let all: Vec<String> = names
            .iter()
            .map(|name| form.replace('$', &name.to_string()))
            .collect();
        all.join(", ")
    };
    let arms: String = names
        .iter()
        .map(|name| format!("        .Pair({name}: .T, ..) => \"{name}\"\n"))
        .collect();
    let items = format!(
        "enum Bit {{ T, F }}\nenum Two {{ Pair({}, msg: Text), Other(x: Length) }}\n\n\
         fn bad(v: Two) -> Text {{\n    match v {{\n{arms}        .Pair({}, msg: s) => s\n    }}\n}}\n\n\
         fn example() -> Result<()> {{ dbg(bad(.Other(x: 5mm))) }}\n",
        list("$: Bit"),
        list("$: .F"),
    );
    let model = around("").replace("fn example() -> Result<()> {\n\n}\n", &items);
    let source = Source::new("example.bcad", model);
    let outcome = run_with(&source, &[]);
    let codes: Vec<&str> = errors(&outcome).iter().map(|own| own.code_text()).collect();
    assert!(
        matches!(codes[..], ["too_deep"] | ["missing_arm"]),
        "{codes:?}"
    );
    assert!(outcome.log.is_empty());
}

#[test]
fn what_a_loop_keeps_ends_at_the_memory_of_a_run() {
    let limits = Limits {
        memory: 200_000_000,
        ..Limits::default()
    };
    // each of these stays far below the limits for steps and for elements
    let maps = "let row = for i in 0..63 { if i == 0 { 0.0 } else { 1.0 } }
let grid = for _j in 0..50000 { row }
let _maps = for _k in 0..400 { height_map(grid)? }";
    let solids = "let ball = sphere(radius: 20mm, center: (0mm, 0mm, 0mm))?
let _all = for i in 0..200000 { ball.moved(by: (i * 1mm, 0mm, 0mm))? }";
    let fields = (0..14).map(|at| format!("f{at}: Direction"));
    let fields = fields.collect::<Vec<_>>().join(", ");
    let values = (0..14).map(|at| format!("f{at}: Z"));
    let values = values.collect::<Vec<_>>().join(", ");
    let records = format!(
        "struct Many {{ {fields} }}\nfn many() -> List<Many> {{ for _i in 0..900000 {{ Many({values}) }} }}\nfn build() -> Result<Design> {{ Err(fault(\"{{many().len()}}\")) }}"
    );
    for lines in [maps, solids, &records] {
        let source = Source::new("example.bcad", around(lines));
        let outcome = run(&Job {
            source: &source,
            sizes: &[],
            printer: Printer::unmeasured(),
            limits,
            read: &|_| unreachable!("the model names no file"),
        });
        let problems = errors(&outcome);
        let codes: Vec<&str> = problems.iter().map(|own| own.code.text()).collect();
        assert_eq!(codes, ["too_much_memory"], "{lines}");
        assert_eq!(
            problems[0].message,
            "the model takes more than 200 MB of memory"
        );
    }
}

#[test]
fn short_lists_that_a_call_reads_again_and_again_use_the_steps_up() {
    let lines = "let row = for i in 0..63 { if i == 0 { 0.0 } else { 1.0 } }
let grid = for _j in 0..500000 { row }
let _maps = for _k in 0..40 { height_map(grid)? }";
    let (values, codes) = values_and_codes(lines);
    assert!(values.is_empty());
    assert_eq!(codes, ["too_many_steps"]);
}

#[test]
fn a_record_holds_as_many_values_as_a_tuple() {
    let fields = |name: &str, count: usize| {
        let all = (0..count).map(|at| format!("{name}{at}: Int"));
        all.collect::<Vec<_>>().join(", ")
    };
    let codes = |lines: String| values_and_codes(&lines).1;
    assert_eq!(
        codes(format!("struct Wide {{ {} }}", fields("f", 99))),
        Vec::<String>::new()
    );
    assert_eq!(
        codes(format!("struct Wide {{ {} }}", fields("f", 100))),
        ["too_deep"]
    );
    assert_eq!(
        codes(format!("enum Wide {{ Many({}) }}", fields("f", 100))),
        ["too_deep"]
    );
    // two of these are too many together
    let nested = format!(
        "struct Half {{ {} }}\nstruct Whole {{ a: Half, b: Half }}",
        fields("f", 60)
    );
    assert_eq!(codes(nested), ["too_deep"]);
    // each of these holds the one before twice, so the last holds millions
    let doubled: String = (1..=25)
        .map(|at| format!("struct S{at} {{ a: S{0}, b: S{0} }}\n", at - 1))
        .collect();
    let refused = codes(format!("struct S0 {{ a: Int }}\n{doubled}"));
    assert!(
        !refused.is_empty() && refused.iter().all(|own| own == "too_deep"),
        "{refused:?}"
    );
    // a value has only the fields of its own case
    let cases = format!(
        "enum Either {{ A({}), B({}) }}",
        fields("a", 60),
        fields("b", 60)
    );
    assert_eq!(codes(cases), Vec::<String>::new());
}
