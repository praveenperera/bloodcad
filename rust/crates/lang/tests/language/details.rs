//! What the part "Rules in detail" of docs/language.md says

use bloodcad_lang::source::Source;

use crate::model::{around, errors, printed, run_with};

/// What stands behind the equals signs
fn values(lines: &str, all: &[(&str, &str)]) {
    let calls: Vec<String> = all.iter().map(|(own, _)| format!("dbg({own})")).collect();
    let found = printed(&format!("{lines}\n{}", calls.join("\n")));
    let expected: Vec<String> = all
        .iter()
        .map(|(own, value)| format!("{own} = {value}"))
        .collect();
    assert_eq!(found, expected);
}

/// The codes of all errors
fn codes(lines: &str) -> Vec<String> {
    let source = Source::new("example.bcad", around(lines));
    errors(&run_with(&source, &[]))
        .iter()
        .map(|own| own.code_text().to_string())
        .collect()
}

#[test]
fn numbers_do_what_the_page_says() {
    values(
        "let count = 10_000",
        &[
            ("-7.div(2)", "-3"),
            ("(-7).div(2)", "-4"),
            ("-7 % 2", "1"),
            ("1 + 2 * 3 == 7 && 1 < 2 || 1 > 2", "true"),
            ("1 > 2 && [true][9]", "false"),
            ("1 < 2 || [true][9]", "true"),
            ("2.5.round()", "3"),
            ("(-2.5).round()", "-3"),
            ("[max(1, 2), clamp(5, 1, 3), [1, 2].sum(), abs(-4)][3]", "4"),
            ("4.sqrt()", "2"),
            ("count", "10000"),
            ("max(0, 0)", "0"),
            ("[1mm, (0)][1]", "0mm"),
            ("0.1 + 0.2", "0.3"),
            ("0.1 + 0.2 == 0.3", "false"),
            ("2 / 3", "0.666667"),
            ("0.0000001", "0"),
            ("\"a\" == \"a\"", "true"),
            ("printer.hole(4mm)", "4.2mm"),
        ],
    );
    for (lines, code) in [
        ("let _x = 9007199254740992 + 1", "whole_too_large"),
        ("let _x = 1 / 0", "not_finite"),
        ("let _x = (-1).sqrt()", "not_finite"),
        ("let _x = tan(90deg)", "not_finite"),
        ("let _x = clamp(5, 3, 1)", "nothing_between"),
        ("let _x: Length = -0", "type_mismatch"),
        ("let _x: Length = max(0, 0)", "type_mismatch"),
        ("let _x = (1mm, 2mm) == (1mm, 2mm)", "type_mismatch"),
        (
            "let whole = Some(1)\nlet _x: Option<Number> = whole",
            "type_mismatch",
        ),
    ] {
        assert_eq!(codes(lines), [code], "{lines}");
    }
    assert!(codes("let whole = [1]\nlet _x: List<Number> = whole").is_empty());
}

#[test]
fn values_and_names_have_the_order_of_the_page() {
    let log = printed(
        "fn first(a: Int, b: Int) -> Int { a - b }
let late = dbg(early + 1)
let early = dbg(1)
let size = 2mm
fn size() -> Length { 3mm }
fn example_of() -> Int { late }
let _all = dbg(first(b: dbg(5), a: dbg(6)))
let _both = (size, size())
let _other = Some(1).or(dbg(7))
let _held = dbg(_both)",
    );
    assert_eq!(
        log,
        [
            "1 = 1",
            "early + 1 = 2",
            "6 = 6",
            "5 = 5",
            "first(b: dbg(5), a: dbg(6)) = 1",
            "_both = (2mm, 3mm)"
        ]
    );
    for lines in [
        "fn one() -> Int { 1 }\nlet (a, b) = (1, 2)",
        "fn one() -> Int { 1 }\nlet printer = 2",
    ] {
        assert_eq!(codes(lines).len(), 1, "{lines}: {:?}", codes(lines));
    }
}

#[test]
fn ends_and_patterns_are_those_of_the_page() {
    for lines in [
        "fn one(a: Int) -> Int { if a > 1 { return 2 } else { return 3 } }",
        "fn one(a: Int) -> Int { match a { 1 => 2, _ => { return 3 } } }",
        "fn one(a: Int) -> Result<Int> {\n    if a > 1 { return Err(fault(\"no\")) }\n    2\n}",
        "fn one(a: Int) -> Int {\n    let b = a\n        + 1\n    b\n        .abs()\n}",
        "fn one(a: Text) -> Int { match a { \"b\" => 1, _ => 2 } }",
        "fn one(a: Int) -> Int { if a > 1 { return 2 }\n    3 }",
        "fn one() -> Result<Int> {\n    for i in 0..3 { if i > 1 { return Err(fault(\"no\")) } }\n    1\n}",
    ] {
        assert!(codes(lines).is_empty(), "{lines}: {:?}", codes(lines));
    }
    for lines in [
        "fn one(a: Int) -> Int { for i in 0..3 { if i > a { return 2 } }\n    3 }",
        "fn one(a: Int) -> Int { if a > 1 { if a > 3 { return 2 } }\n    3 }",
        "fn one(a: Int) -> Int { match a { 1 => 2, _ => return 3 } }",
        "fn one() -> Result<Int> {\n    let a = return Err(fault(\"no\"))\n    1\n}",
        "fn one(a: Length) -> Int { match a { 1mm => 1, _ => 2 } }",
        "fn one(a: Int) -> Int { match a { 1..=2 => 1, _ => 2 } }",
        "fn one(a: Int) -> Int { match a { b if b > 1 => 1, _ => 2 } }",
        "fn one(a: (Int, Int)) -> Int { match a { (b, c) => b + c } }",
    ] {
        assert!(!codes(lines).is_empty(), "{lines}");
    }
    assert_eq!(codes("let sizes = [1mm]\nlet _x = sizes[9]"), ["bad_index"]);
}

#[test]
fn types_and_calls_have_the_depth_of_the_page() {
    let numbers = |count: usize| {
        let fields: Vec<String> = (0..count).map(|at| format!("a{at}: Int")).collect();
        codes(&format!("struct Many {{ {} }}", fields.join(", ")))
    };
    assert!(numbers(99).is_empty());
    assert_eq!(numbers(100).len(), 1);
    let calls = |count: usize| {
        let one = |at: usize| format!("fn f{at}() -> Int {{ f{}() }}", at + 1);
        let all: Vec<String> = (0..count).map(one).collect();
        codes(&format!("{}\nfn f{count}() -> Int {{ 1 }}", all.join("\n")))
    };
    assert!(calls(40).is_empty());
    assert_eq!(calls(60), ["too_deep"]);
    let brackets = |count: usize| {
        codes(&format!(
            "let _x = {}1{}",
            "(".repeat(count),
            ")".repeat(count)
        ))
    };
    assert!(brackets(70).is_empty());
    assert_eq!(brackets(90), ["too_deep"]);
}

#[test]
fn the_first_of_several_says_what_they_are() {
    for lines in [
        "let _a = [1, 1.5]",
        "let _a = [(1.5, 2), (1, 2)]",
        "let _a = [None, Some(2)]",
        "let _a = [[], [2]]",
        "let _a = if 1 == 1 { 1 } else { 1.5 }",
        "let _a = match 1 { 1 => None, _ => Some(2) }",
    ] {
        assert!(codes(lines).is_empty(), "{lines}: {:?}", codes(lines));
    }
    for (lines, code) in [
        ("let _a = [(1, 2), (1.5, 2)]", "type_mismatch"),
        (
            "let _a = if 1 == 1 { (1, 2) } else { (1.5, 2) }",
            "type_mismatch",
        ),
        ("let _a = [(1, None), (1, Some(2))]", "cannot_infer"),
    ] {
        assert_eq!(codes(lines), [code], "{lines}");
    }
}

#[test]
fn a_semicolon_ends_a_line_and_a_lone_value_needs_no_name() {
    for lines in [
        "let n = 1; let m = 2;\nlet _a = match n { 1 => 0; _ => m }",
        "enum Way { By(Length) }\nfn one(own: Way) -> Length { match own { .By(value: a) => a } }\nlet _a = one(.By(2mm)) + one(.By(value: 1mm))",
    ] {
        assert!(codes(lines).is_empty(), "{lines}: {:?}", codes(lines));
    }
    assert_eq!(
        codes("enum Way { By(Length, Int) }"),
        ["unexpected_token"],
        "two values need names"
    );
}
