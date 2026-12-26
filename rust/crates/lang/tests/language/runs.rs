//! What values come to

use feruscad::{Input, InputFile, InputValue, Printer, mm};
use feruscad_lang::source::Source;
use feruscad_lang::{Job, Limits, run};

use crate::model::{around, errors, printed, run_with};

/// One line for `dbg`, and what stands behind the equals sign
fn assert_value(expression: &str, value: &str) {
    assert_values("", &[(expression, value)]);
}

fn assert_values(lines: &str, values: &[(&str, &str)]) {
    let calls: Vec<String> = values
        .iter()
        .map(|(expression, _)| format!("dbg({expression})"))
        .collect();
    let printed = printed(&format!("{lines}\n{}", calls.join("\n")));
    let expected: Vec<String> = values
        .iter()
        .map(|(expression, value)| format!("{expression} = {value}"))
        .collect();
    assert_eq!(printed, expected);
}

/// What stands behind the equals signs
fn values_of(lines: &str) -> Vec<String> {
    let value = |text: String| text.rsplit_once(" = ").map(|(_, value)| value.to_string());
    printed(lines).into_iter().filter_map(value).collect()
}

#[test]
fn a_zero_has_no_sign() {
    // `atan2` gives -180deg for a zero with one, and everything else shows both alike
    let zeros = [
        "-0.0mm",
        "-(0mm)",
        "-1e-400mm",
        "0mm * -1",
        "0mm / -2",
        "-0.0mm - 0mm",
        "-6mm % 3mm",
        "-0.0mm + -0.0mm",
        "(-0.0mm).abs()",
        "max(-0.0mm, -0.0mm)",
        "-(1e-200mm * 1e-200)",
        "(-(0mm, 0mm)).x",
        "((0mm, 1mm) * -1).x",
        "(X * -0.0mm).y",
        "(for _ in 0..0 { 1mm }).sum()",
        "whole * -1mm",
        "low",
    ];
    let values: Vec<(String, &str)> = zeros
        .iter()
        .map(|zero| (format!("atan2({zero}, -1mm)"), "180deg"))
        .collect();
    let values: Vec<(&str, &str)> = values.iter().map(|(a, b)| (a.as_str(), *b)).collect();
    let lines = "let whole = 0\nlet low = if whole == 0 { -0.0mm } else { 1mm }";
    assert_values(lines, &values);
}

#[test]
fn a_rest_is_at_least_zero_and_below_its_size() {
    assert_values(
        "let tiny = -1e-20mm",
        &[
            ("tiny % 3mm", "0mm"),
            ("tiny % 3mm == 0mm", "true"),
            ("tiny % -3mm", "0mm"),
            ("-1e-320mm % 1e-320mm", "0mm"),
            ("-1.7e308mm % 0.1mm < 0.1mm", "true"),
            ("-7.5mm % 2mm", "0.5mm"),
            ("-7.5mm % -2mm", "0.5mm"),
            ("7.5mm % -2mm", "1.5mm"),
            ("370deg % 360deg", "10deg"),
            ("-10deg % 360deg", "350deg"),
        ],
    );
}

#[test]
fn quantities_keep_track_of_their_units() {
    assert_values(
        "",
        &[
            ("2cm + 5mm", "25mm"),
            ("1in - 0.4mm", "25mm"),
            ("1.005m == 1005mm && 3in == 76.2mm", "true"),
            ("12in == 1ft && 3ft == 0.9144m", "true"),
            ("2mm * 3mm", "6mm2"),
            ("(2mm * 8mm).sqrt()", "4mm"),
            ("6mm / 3mm", "2"),
            ("7 / 2", "3.5"),
            ("7.div(2)", "3"),
            ("-7 % 4", "1"),
            ("2 * 3 + 4 * 5", "26"),
            ("-(1mm - 3mm)", "2mm"),
            ("90deg.radians() * 2 / 90deg.radians()", "2"),
            ("sin(30deg)", "0.5"),
            ("0.25turn.cos()", "0"),
            ("atan2(1mm, 1mm)", "45deg"),
            ("hypot(3mm, 4mm)", "5mm"),
            ("max(1mm, 0)", "1mm"),
            ("clamp(9mm, 1mm, 5mm)", "5mm"),
            ("clamp(9mm, 5mm, 5mm)", "5mm"),
            ("(width / 1mm).floor()", "20"),
            ("(2.4mm / 1mm).round()", "2"),
            ("1kg / 1cm3", "1000g/cm3"),
            ("(1mm, 2mm) * 2 + (1mm, 0mm)", "(3mm, 4mm)"),
            ("polar(2mm, 90deg)", "(0mm, 2mm)"),
            ("1mm < 2mm && 3 != 4 || false", "true"),
        ],
    );
}

#[test]
fn lists_and_loops_have_values() {
    assert_values(
        "let sizes = [3mm, 1mm, 2mm]",
        &[
            ("for x in sizes if x > 1mm { x * 2 }", "[6mm, 4mm]"),
            ("for i in 0..=3 { i * i }", "[0, 1, 4, 9]"),
            ("for i in 3..0 { i }", "[]"),
            ("for x in sizes with sum = 0mm { sum + x }", "6mm"),
            (
                "(for a in 0..2 { for b in 0..2 { (a, b) } }).flat()",
                "[(0, 0), (0, 1), (1, 0), (1, 1)]",
            ),
            ("sizes.sum()", "6mm"),
            ("sizes.reversed().concat([9mm])", "[2mm, 1mm, 3mm, 9mm]"),
            ("sizes.last().or(0mm)", "2mm"),
            ("sizes[1]", "1mm"),
            ("[[1, 2], [3]].last()", "Some([3])"),
            ("sizes.len()", "3"),
            ("\"{sizes[0]} and {1 + 1}\"", "3mm and 2"),
        ],
    );
}

#[test]
fn cases_and_records_are_taken_apart() {
    let lines = "enum Hole { None, Bore(radius: Length), Slot(size: Point2, turn: Angle) }
struct Plate { size: Point2, holes: List<Hole> }
fn wide(hole: Hole) -> Length {
    match hole {
        .None => 0mm
        .Bore(radius) => 2 * radius
        .Slot(size, turn: 0deg) => size.x
        .Slot(size, ..) => size.y
    }
}";
    // a pattern cannot ask for a size, since sizes are seldom exactly equal
    let source = Source::new("example.fcad", around(lines));
    let outcome = run_with(&source, &[]);
    assert_eq!(
        errors(&outcome)[0].hint.as_deref(),
        Some("compare sizes with `if`, as in `if width > 80mm { .. } else { .. }`")
    );

    let lines = lines.replace("        .Slot(size, turn: 0deg) => size.x\n", "")
        + "\nfn example_too() -> Length {
    let plate = Plate(size: (1mm, 2mm), holes: [.None, .Bore(radius: 3mm), .Slot(size: (4mm, 5mm), turn: 10deg)])
    dbg(for hole in plate.holes { wide(hole) })
    dbg(plate)
    plate.size.y
}
let _size = dbg(example_too())";
    let source = Source::new("example.fcad", around(&lines));
    let outcome = run_with(&source, &[]);
    let text: Vec<String> = errors(&outcome)
        .iter()
        .map(|problem| problem.render(&source))
        .collect();
    assert!(text.is_empty(), "{}", text.join("\n"));
    let log: Vec<&str> = outcome.log.iter().map(|(_, text)| text.as_str()).collect();
    assert_eq!(
        log,
        [
            "for hole in plate.holes { wide(hole) } = [0mm, 6mm, 5mm]",
            "plate = Plate(size: (1mm, 2mm), holes: [None, Bore(radius: 3mm), Slot(size: (4mm, 5mm), turn: 10deg)])",
            "example_too() = 2mm",
        ]
    );
}

#[test]
fn a_fault_ends_the_function_or_is_looked_at() {
    let lines = "fn ring(radius: Length) -> Result<Loop> {
    ensure(radius > 1mm, \"the ring is too small: {radius}\")?
    if radius > 80mm { return Err(fault(\"too large\")) }
    circle(radius)
}
fn told(radius: Length) -> Text {
    match ring(radius) {
        Ok(ring) => \"{ring.bounds().width()}\"
        Err(fault) => \"{fault.code}: {fault.reason}\"
    }
}
let _all = dbg([told(5mm), told(1mm), told(81mm)])";
    let source = Source::new("example.fcad", around(lines));
    let outcome = run_with(&source, &[]);
    let text: Vec<String> = errors(&outcome)
        .iter()
        .map(|problem| problem.render(&source))
        .collect();
    assert!(text.is_empty(), "{}", text.join("\n"));
    assert!(
        outcome.log[0]
            .1
            .ends_with("= [10mm, Refused: the ring is too small: 1mm, Refused: too large]"),
        "{}",
        outcome.log[0].1
    );
}

#[test]
fn a_fault_names_its_step_and_all_calls_around_it() {
    let lines = "fn post(radius: Length) -> Result<Solid> {
    cylinder(radius, height: 9mm, at: (0mm, 0mm, 0mm))
}
fn posts() -> Result<List<Solid>> {
    for radius in [1mm, 0mm] { post(radius)? }
}
let _all = posts()?";
    let source = Source::new("example.fcad", around(lines));
    let outcome = run_with(&source, &[]);
    let problems = errors(&outcome);
    assert_eq!(problems.len(), 1);
    assert_eq!(
        problems[0].code_text(),
        "degenerate",
        "{}",
        problems[0].render(&source)
    );
    assert_eq!(
        source.slice(problems[0].span),
        "cylinder(radius, height: 9mm, at: (0mm, 0mm, 0mm))"
    );
    let around: Vec<(&str, &str)> = problems[0]
        .notes
        .iter()
        .map(|note| (note.text.as_str(), source.slice(note.span)))
        .collect();
    assert_eq!(
        around,
        [
            ("in `post`, called here", "post(radius)"),
            ("in `posts`, called here", "posts()")
        ]
    );
}

#[test]
fn words_that_others_use_say_what_to_write_here() {
    let cases = [
        (
            "let x = width as Number",
            "a whole number fits wherever a number does",
        ),
        ("let x = [1, 2].map(double)", "for x in list"),
        ("let x = Some(1).unwrap()", "value.or(other)"),
        ("let x = Solid.new(1mm)", "`box(..)`"),
        ("let x = width > 1mm ? 1 : 2", "if"),
        ("while true { }", "for i in 0..10"),
        ("let x: f64 = 1", "Length"),
        ("let x = null", "`None`"),
        ("let x = width and true", "&&"),
        ("println(width)", "dbg"),
        ("let x = width.clone()", "leave it out"),
        ("let x = fn(a) { a }", ""),
    ];
    for (lines, hint) in cases {
        let source = Source::new("example.fcad", around(lines));
        let outcome = run_with(&source, &[]);
        let text: Vec<String> = errors(&outcome)
            .iter()
            .map(|problem| problem.render(&source))
            .collect();
        assert!(!text.is_empty(), "{lines}");
        assert!(
            text.join("\n").contains(hint),
            "{lines}\n{}",
            text.join("\n")
        );
        assert!(text.len() == 1, "{lines}\n{}", text.join("\n"));
    }
}

#[test]
fn whole_numbers_stay_exact() {
    assert_value("9007199254740991 + 1", "9007199254740992");
    assert_value("abs(-3)", "3");
    assert_value("1e20 / 1e20", "1");
}

#[test]
fn an_empty_list_takes_its_type_from_where_it_goes() {
    let lines = "let block = part(\"block\", sphere(radius: 5mm, center: (0mm, 0mm, 0mm))?)?
let made = design(parts: [block], fits: [], requirements: for i in 0..0 { volume_at_most(block, 1cm3)? })?
match made.verify() {
    Ok(_) => dbg(\"judged\"),
    Err(_) => dbg(\"judged\"),
}";
    assert_eq!(printed(lines), ["\"judged\" = judged"]);
}

#[test]
fn dbg_prints_wherever_a_step_stands() {
    let lines = "if width > 1mm { dbg(1) }
if width < 1mm { dbg(2) } else { dbg(\"three\") }
for i in 0..2 { dbg(i) }";
    assert_eq!(
        printed(lines),
        ["1 = 1", "\"three\" = three", "i = 0", "i = 1"]
    );
}

#[test]
fn dbg_prints_a_bare_zero_as_what_it_stands_for() {
    let lines = "let _a: Volume = dbg(0)
let _b: Volume = dbg({ 0 })
let _c: Volume = dbg(if width > 1mm { 0 } else { 0 })
let _d: Volume = dbg(match width > 1mm { true => 0, false => 0 })
let _e: Option<Length> = dbg(0)
let _f: Point3 = dbg((0, 0, 0))
let _g: Int = dbg(0)
dbg(0)";
    let shown: Vec<String> = printed(lines)
        .iter()
        .filter_map(|line| Some(line.rsplit_once(" = ")?.1.to_string()))
        .collect();
    assert_eq!(
        shown,
        [
            "0mm3",
            "0mm3",
            "0mm3",
            "0mm3",
            "0mm",
            "(0mm, 0mm, 0mm)",
            "0",
            "0"
        ]
    );
}

#[test]
fn dbg_prints_a_value_before_the_place_wraps_it() {
    let lines = "let _a: Option<Int> = dbg(3)
let _b: Option<Int> = dbg(if width > 1mm { 3 } else { 4 })
let c: Option<Int> = dbg(match width > 1mm { true => { 3 }, false => 4 })
let _c = dbg(c)
let _d: Option<Int> = dbg(if width > 1mm { 3 } else { None })
let _e: Option<Int> = dbg({ None })
let _f: Option<Int> = dbg(dbg(None))
let _g: Option<Int> = dbg(for i in 0..3 with last = 0 { if i > 1 { None } else { last } })
let _h: Option<Fit> = dbg(if width > 1mm { .Snug } else { .Loose })";
    let shown: Vec<String> = printed(lines)
        .iter()
        .filter_map(|line| Some(line.rsplit_once(" = ")?.1.to_string()))
        .collect();
    assert_eq!(
        shown,
        [
            "3", "3", "3", "Some(3)", "Some(3)", "None", "None", "None", "None", "Snug"
        ]
    );
}

#[test]
fn dbg_handles_nested_options_and_overloaded_call_arguments() {
    let lines = "fn make_loop() -> Result<Loop> { circle(radius: 5mm) }
fn make_solid() -> Result<Solid> { box(width: 4mm, depth: 4mm, height: 4mm, center: (0mm, 0mm, 0mm)) }
fn make_faces() -> FaceFinder { faces() }
let _a: Option<Option<Int>> = dbg(None)
let _b: Option<Option<Int>> = dbg(Some(3))
let _c: Option<Option<Length>> = dbg(0)
let _d: Option<Option<Int>> = dbg(if width > 1mm { 3 } else { 4 })
let _e = turned(angle: dbg(0), make_loop()?)?
let _f = at(place: dbg((0, 0, 0)), make_faces())
let _g = moved(by: dbg((0, 0, 0)), make_solid()?)?";
    let shown: Vec<String> = printed(lines)
        .iter()
        .filter_map(|line| Some(line.rsplit_once(" = ")?.1.to_string()))
        .collect();
    assert_eq!(
        shown,
        [
            "None",
            "Some(Some(3))",
            "0mm",
            "3",
            "0deg",
            "(0mm, 0mm, 0mm)",
            "(0mm, 0mm, 0mm)"
        ]
    );
}

#[test]
fn faults_are_told_apart_by_a_closed_code() {
    let model = |case: &str| {
        format!(
            "fn told(radius: Length) -> Text {{
    match small(radius) {{
        Ok(_) => \"ok\"
        Err(fault) => match fault.code {{
            .{case} => \"no size\"
            .Refused => \"own\"
            _ => \"other\"
        }}
    }}
}}
fn small(radius: Length) -> Result<Loop> {{
    ensure(radius < 5mm, \"too large\")?
    circle(radius)
}}
let _all = dbg([told(2mm), told(0mm), told(6mm), told(1mm)])"
        )
    };
    assert_eq!(
        printed(&model("Degenerate")),
        ["[told(2mm), told(0mm), told(6mm), told(1mm)] = [ok, no size, own, ok]"]
    );
    let source = Source::new("example.fcad", around(&model("Degenerat")));
    let outcome = run_with(&source, &[]);
    let told = errors(&outcome);
    assert_eq!(told[0].code.text(), "unknown_case");
    assert!(
        told[0]
            .hint
            .as_deref()
            .unwrap_or_default()
            .contains(".Degenerate"),
        "{:?}",
        told[0].hint
    );
}

#[test]
fn an_enum_of_the_sdk_can_be_matched_and_compared() {
    let lines = "let fit: Fit = .Loose
let least = match fit { .Press | .Snug => 1mm, .Sliding => 2mm, .Loose => 3mm }
dbg(least)
dbg(fit == .Loose)
dbg(printer.gap(fit) > 0mm)";
    assert_eq!(
        printed(lines),
        [
            "least = 3mm",
            "fit == .Loose = true",
            "printer.gap(fit) > 0mm = true"
        ]
    );
}

#[test]
fn a_name_goes_to_the_parameter_that_has_it() {
    // first in the call, and still the height
    let lines = "let height = 4mm
let r = 1mm
dbg(cylinder(height, radius: r, at: (0mm, 0mm, 0mm))?.bounds().size())";
    assert_eq!(
        printed(lines),
        ["cylinder(height, radius: r, at: (0mm, 0mm, 0mm))?.bounds().size() = (2mm, 2mm, 4mm)"]
    );
    // where the height has a value, a variable of this name must not become the radius
    let lines = "let height = 4mm
let _post = cylinder(height, height: 5mm, at: (0mm, 0mm, 0mm))?";
    let source = Source::new("example.fcad", around(lines));
    let outcome = run_with(&source, &[]);
    assert_eq!(errors(&outcome).len(), 1);
    assert!(outcome.design.is_none());
}

#[test]
fn a_model_cannot_catch_that_a_loop_uses_the_steps_up() {
    let lines = "fn many() -> Result<Int> { Ok(for _ in 0..9000000 with sum = 0 { sum + 1 }) }
fn caught() -> Int { match many() { Ok(count) => count, Err(_) => 0 } }
let _count = dbg(caught())";
    let source = Source::new("example.fcad", around(lines));
    let outcome = run_with(&source, &[]);
    let told: Vec<&str> = errors(&outcome).iter().map(|own| own.code.text()).collect();
    assert_eq!(told, ["too_many_steps"]);
    assert!(outcome.log.is_empty() && outcome.design.is_none());
}

#[test]
fn a_function_goes_on_after_one_fault_and_hands_on_the_others() {
    let lines = "fn rest(radius: Length, spare: Length) -> Result<Loop> {
    match circle(radius) {
        Ok(rest) => rest
        Err(fault) => match fault.code {
            .Degenerate => circle(radius: spare)?
            _ => return Err(fault)
        }
    }
}
let _widths = dbg([rest(0mm, spare: 3mm)?.bounds().width(), rest(1mm, spare: 3mm)?.bounds().width()])
let _far = rest(2000000mm, spare: 3mm)?";
    let source = Source::new("example.fcad", around(lines));
    let outcome = run_with(&source, &[]);
    let told: Vec<&str> = errors(&outcome).iter().map(|own| own.code_text()).collect();
    assert_eq!(told, ["out_of_reach"]);
    assert!(
        outcome.log[0].1.ends_with("= [6mm, 2mm]"),
        "{}",
        outcome.log[0].1
    );
}

#[test]
fn every_function_of_the_language_takes_its_values_by_name() {
    // written names win over the order, and a variable goes where its name says
    assert_values(
        "let (x, y) = (3mm, 0mm)\nlet (low, high) = (1mm, 5mm)\nlet by = 2",
        &[
            ("clamp(9mm, high: 5mm, low: 1mm)", "5mm"),
            ("clamp(x, high, low)", "3mm"),
            ("9mm.clamp(high: 5mm, low: 1mm)", "5mm"),
            ("clamp(high: 5mm, low: 1mm, x: 0.5mm)", "1mm"),
            ("atan2(x, y)", "0deg"),
            ("atan2(x: 0mm, y: 1mm)", "90deg"),
            ("div(7, by: by)", "3"),
            ("round(x: 2.6)", "3"),
            ("round(2.6)", "3"),
            ("pow(exponent: 3, x: 2)", "8"),
            ("[1].concat(more: [2])", "[1, 2]"),
            ("or(value: [5].first(), other: 4)", "5"),
            ("fault(reason: \"no\").reason()", "no"),
        ],
    );
}

#[test]
fn a_bare_zero_fits_every_quantity_on_either_side() {
    assert_values(
        "",
        &[
            ("max(0, 5mm)", "5mm"),
            ("min(0, -1mm)", "-1mm"),
            ("clamp(0, 1mm, 5mm)", "1mm"),
            ("max(0, 0)", "0"),
            ("max(1, 2.5)", "2.5"),
            ("hypot(0, 4mm)", "4mm"),
            ("atan2(0, 4mm)", "0deg"),
        ],
    );
    let lines = "let cube = box(width: 2mm, depth: 2mm, height: 2mm, center: (0, 0, 0))?
dbg(cube.moved((0, 0, 0))?.volume())
let one = part(\"one\", cube)?
let _gap = clearance(one, one, gap: 0.2mm, pulled: (0, 0, 0))";
    assert_eq!(printed(lines), ["cube.moved((0, 0, 0))?.volume() = 8mm3"]);
}

#[test]
fn each_branch_at_the_end_of_a_function_is_its_end() {
    let lines = "enum Size { Small, Wide, Odd }
fn wrapped(good: Bool) -> Result<Length> { if good { Ok(5mm) } else { Err(fault(\"no\")) } }
fn plain(good: Bool) -> Result<Length> { if good { 5mm } else if width > 1m { 6mm } else { Err(fault(\"no\")) } }
fn of(size: Size) -> Result<Length> {
    match size {
        .Small => 1mm
        .Wide => Ok(2mm)
        .Odd => { Err(fault(\"odd\")) }
    }
}
fn early(size: Size) -> Length { if size == .Odd { return 3mm } else { return 4mm } }
let _all = dbg([wrapped(true)?, plain(true)?, of(.Small)?, of(.Wide)?, early(.Odd), early(.Small)])
let _bad = dbg([wrapped(false), plain(false), of(.Odd)])";
    assert_eq!(
        values_of(lines),
        [
            "[5mm, 5mm, 1mm, 2mm, 3mm, 4mm]",
            "[Err(no), Err(no), Err(odd)]"
        ]
    );
}

#[test]
fn a_count_without_an_end_still_ends_the_loop() {
    let lines = "let many = printer.pieces_for(100000000000000000m, .Flat)?
let _all = for i in -1..=many with sum = 0 { sum + i }";
    let source = Source::new("example.fcad", around(lines));
    let outcome = run_with(&source, &[]);
    let told: Vec<&str> = errors(&outcome).iter().map(|own| own.code_text()).collect();
    assert_eq!(told, ["too_many_steps"]);
}

#[test]
fn a_value_without_a_name_goes_where_its_form_fits() {
    let lines =
        "fn long(name: Text, list: List<Length>, more: Length) -> Length { list.sum() + more }
fn placed(name: Text, by: Move, of: (Int, Int, Int, Int)) -> (Int, Int, Int, Int) { of }
let _long = dbg(long(\"a\", for i in 0..3 with sum = 1mm { sum + i * 1mm }, [1mm, 2mm]))
let _placed = dbg(placed(\"a\", (1, 2, 3, 4), (1mm, 2mm, 3mm)))";
    assert_eq!(values_of(lines), ["7mm", "(1, 2, 3, 4)"]);
}

#[test]
fn a_block_with_steps_stands_wherever_its_value_can() {
    // `#` is a value of each place, once alone and once behind steps that need places and memory of their own
    let places = [
        ("for i in #..=3 { i }", "1"),
        ("for i in 1..# { i }", "4"),
        ("for i in 1..=# with sum = 100 { sum + i }", "3"),
        (
            "for i in 1..#.or(2) with last = Some(9mm) { last }",
            "Some(4)",
        ),
        ("for i in 0..2 with sum = # { sum + 1mm }", "2mm"),
        ("for i in 0..3 if i > # { i }", "1"),
        ("for x in # { x * 2 }", "[1mm, 2mm]"),
        ("for i in 0..3 with last = 9mm { # }", "0"),
        ("if width > 1mm { # } else { 1mm }", "0"),
        ("[1mm, #]", "0"),
        ("[Some(1mm), #]", "0"),
        ("max(#, 1mm)", "0"),
        ("clamp(3, high: #, low: 1)", "2"),
        ("match # { 1 => 10, n => n }", "7"),
        ("match 5 { 1 => 10, n => n + # }", "7"),
        ("(#, 2mm)", "0"),
        ("(1mm, 2mm) + (#, 2mm)", "0"),
        (
            "box(width: 2mm, depth: 2mm, height: 2mm, center: (0mm, #, 0mm))?.bounds().center()",
            "0",
        ),
        ("polar(radius: 1mm, angle: #)", "0"),
        ("\"{ # } { # }\"", "4mm"),
        ("[1mm, 2mm][#]", "1"),
        ("# * 5mm", "0"),
        ("-#", "3mm"),
    ];
    for (place, value) in places {
        let plain = values_of(&format!("let it = {}\ndbg(it)", place.replace('#', value)));
        assert_eq!(plain.len(), 1, "{place}");
        let steps = format!(
            "{{ let (a, b) = (true, 4mm); let c = 7; let d = Some(b); let _ring = circle(radius: b)?; dbg((a, c, d)); {value} }}"
        );
        let behind = values_of(&format!("let it = {}\ndbg(it)", place.replace('#', &steps)));
        assert_eq!(behind.last(), plain.last(), "{place}");
        assert!(behind.len() > 1, "{place} drops the steps: {behind:?}");
    }
}

#[test]
fn a_step_before_a_zero_still_fails() {
    for lines in [
        "let _a = if width > 1mm { ensure(false, \"no\")?; 0 } else { 1mm }",
        "let _a = for i in 0..2 with acc = 1mm { ensure(i < 0, \"no\")?; 0 }",
        "let _a: List<Length> = for i in 0..2 { ensure(i < 0, \"no\")?; 0 }",
        "let _a = match width > 1mm { true => { ensure(false, \"no\")?; 0 }, false => 1mm }",
    ] {
        let source = Source::new("example.fcad", around(lines));
        let outcome = run_with(&source, &[]);
        let told: Vec<&str> = errors(&outcome).iter().map(|own| own.code_text()).collect();
        assert_eq!(told, ["refused"], "{lines}");
    }
}

#[test]
fn a_zero_takes_its_unit_through_all_that_holds_it() {
    assert_values(
        "let wide = width > 1mm
let corner = if wide { (0, 0) } else { (1mm, 2mm) }
let steps = if wide { [0, 0] } else { [1mm] }
let rows = if wide { [[0], []] } else { [[1mm]] }
let named = if wide { [(0, \"a\")] } else { [(5mm, \"b\")] }
let found = if wide { Some(0) } else { Some(5mm) }
let missing = if wide { None } else { Some(0) }
let every: List<Length> = for _i in 0..2 { 0 }
let turned: List<(Text, Angle)> = [(\"a\", 0)]",
        &[
            ("5mm + if wide { 0 } else { 0 }", "5mm"),
            ("max(if wide { 0 } else { 0 }, 5mm)", "5mm"),
            (
                "(if wide { 0 } else { 0 }).clamp(low: 1mm, high: 2mm)",
                "1mm",
            ),
            ("5mm - match wide { true => 0, false => { 0 } }", "5mm"),
            ("cos(if wide { 0 } else { 0 })", "1"),
            ("width > if wide { 0 } else { 0 }", "true"),
            ("corner.x + 1mm", "1mm"),
            ("steps", "[0mm, 0mm]"),
            ("steps.sum() + 1mm", "1mm"),
            ("rows", "[[0mm], []]"),
            ("named", "[(0mm, a)]"),
            ("found.or(1mm) + 1mm", "1mm"),
            ("missing", "None"),
            ("every", "[0mm, 0mm]"),
            ("turned", "[(a, 0deg)]"),
        ],
    );
}

#[test]
fn a_zero_that_nothing_asks_for_is_a_whole_number() {
    assert_values(
        "let none = 0
let zeros = [0, 0]
let pair = (0, \"a\")
let held = Some(0)
let sum = for i in 0..3 with sum = 0 { sum + i }",
        &[
            ("none + 1", "1"),
            ("zeros[1] + 1", "1"),
            ("[0, 0].len()", "2"),
            ("[0, 0].sum()", "0"),
            ("0.max(0)", "0"),
            ("0 + 0", "0"),
            ("held.or(3)", "0"),
            ("pair", "(0, a)"),
            ("sum", "3"),
            ("\"{0}\"", "0"),
            ("0", "0"),
        ],
    );
    for line in [
        "let none = 0\nlet _size = 5mm + none",
        "let zeros = [0, 0]\nlet _size = 5mm + zeros[0]",
        "let _size = 5mm + 0 * 2",
    ] {
        let source = Source::new("example.fcad", around(line));
        let outcome = run_with(&source, &[]);
        let codes: Vec<&str> = errors(&outcome)
            .iter()
            .map(|problem| problem.code_text())
            .collect();
        assert_eq!(codes, ["missing_unit"], "{line}");
    }
}

#[test]
fn the_steps_before_a_zero_run_once() {
    let lines = "let wide = width > 1mm
let _size = 5mm + if wide { dbg(1)
0 } else { 0 }
let _list = if wide { dbg(2)
[0, 0] } else { [1mm] }
let _corner = if wide { dbg(3)
(0, 0) } else { (1mm, 1mm) }";
    assert_eq!(printed(lines), ["1 = 1", "2 = 2", "3 = 3"]);
}

#[test]
fn a_variable_keeps_its_value_beside_others_of_its_kind() {
    // blocks, rounds and arms with variables of one kind, which would lie on each other if one place served two of them
    assert_values(
        "let a = 1mm
let b = { let c = 2mm
let d = { let e = 3mm
e + c }
d + a }
let kept = for i in 0..3 with sum = 10mm { let x = i * 1mm
let y = if i == 1 { let z = x + 100mm
z } else { x }
sum + y + x }
let f = match Some(4mm) { Some(g) => { let h = g + a
h }, None => a }
let ends = for i in { let n = 2
n }..{ let m = 5
m } { i }",
        &[
            ("a", "1mm"),
            ("b", "6mm"),
            ("kept", "116mm"),
            ("f", "5mm"),
            ("(a, b, f)", "(1mm, 6mm, 5mm)"),
            ("ends", "[2, 3, 4]"),
        ],
    );
}

#[test]
fn a_factor_of_zero_has_no_unit() {
    assert_values(
        "",
        &[
            ("0 * 5mm", "0mm"),
            ("5mm * 0", "0mm"),
            ("0 * 5mm + 1mm", "1mm"),
            ("0 / 5mm * 1mm", "0"),
            ("0 + 5mm", "5mm"),
            ("sin(0)", "0"),
            ("cos(0)", "1"),
            ("0.tan()", "0"),
            ("0.radians()", "0"),
            ("radians(angle: 0)", "0"),
        ],
    );
}

#[test]
fn a_branch_that_leaves_the_function_stands_in_any_order() {
    let lines = "fn first(length: Length) -> Result<Length> {
    let size = match circle(radius: length) {
        Err(fault) => match fault.code { .Degenerate => return Err(fault), _ => return Err(fault) }
        Ok(ring) => ring.bounds().width()
    }
    size + 1mm
}
fn second(length: Length) -> Result<Length> {
    let size = match circle(radius: length) {
        Err(fault) => if length == 0 { return Err(fault) } else { 0 }
        Ok(ring) => ring.bounds().width()
    }
    size + 1mm
}
let _all = dbg([first(2mm)?, second(3mm)?])
let _bad = dbg([first(0mm), second(0mm)])";
    let values = values_of(lines);
    assert_eq!(values[0], "[5mm, 7mm]");
    assert_eq!(values[1].matches("Err(").count(), 2, "{}", values[1]);
}

#[test]
fn a_design_knows_its_inputs_with_their_units_and_files() {
    let text = "//! An example

/// Wide
input width: Length = 60mm in 20mm..=250mm
/// How many
input holes: Int = 4 in 1..=9
/// Whether
input lid: Bool = true
/// Name on the part
input label: Text = \"tag\" in 1..=10
/// How two parts meet
input fit: Fit = .Sliding
/// A list
input list: File = \"list.txt\"

fn build() -> Result<Design> {
    let _ = holes
    let _ = lid
    let _ = label
    let _ = fit
    let _ = list
    design(parts: [part(\"block\", box(width, depth: 5mm, height: 5mm, center: (0mm, 0mm, 0mm))?)?])
}
";
    let source = Source::new("example.fcad", text);
    let made = |sizes: &[(&str, &str)]| {
        let sizes: Vec<_> = sizes.iter().map(|&(a, b)| (a.into(), b.into())).collect();
        let outcome = run(&Job {
            source: &source,
            sizes: &sizes,
            printer: Printer::unmeasured(),
            limits: Limits::default(),
            read: &|_| Ok(b"a\nb\n".to_vec()),
        });
        let problems: Vec<String> = errors(&outcome).iter().map(|e| e.render(&source)).collect();
        assert!(problems.is_empty(), "{}", problems.join("\n"));
        let design = outcome.design.expect("the model is right");
        let told = |own: &Input| {
            (
                own.name().to_string(),
                own.value().clone(),
                own.is_default(),
            )
        };
        design.inputs().iter().map(told).collect::<Vec<_>>()
    };
    let wide = |x: f64| InputValue::Quantity(mm(x).into());
    let own =
        |name: &str, value: InputValue, is_default: bool| (name.to_string(), value, is_default);
    let file = |path: &str| InputValue::File(InputFile::new(path, b"a\nb\n"));
    let usual = [
        own("width", wide(60.0), true),
        own("holes", InputValue::Count(4), true),
        own("lid", InputValue::Switch(true), true),
        own("label", InputValue::Text("tag".into()), true),
        own("fit", InputValue::Choice("Sliding".into()), true),
        own("list", file("list.txt"), true),
    ];
    assert_eq!(made(&[]), usual);
    // the usual value in another unit is still the usual one
    assert_eq!(made(&[("width", "6cm")]), usual);
    let chosen = made(&[
        ("width", "8cm"),
        ("holes", "5"),
        ("lid", "no"),
        ("label", "box"),
        ("fit", "Loose"),
        ("list", "own.txt"),
    ]);
    let wanted = [
        own("width", wide(80.0), false),
        own("holes", InputValue::Count(5), false),
        own("lid", InputValue::Switch(false), false),
        own("label", InputValue::Text("box".into()), false),
        own("fit", InputValue::Choice("Loose".into()), false),
        own("list", file("own.txt"), false),
    ];
    assert_eq!(chosen, wanted);
}

#[test]
fn a_named_value_is_found_behind_others() {
    let lines = "let ring = circle(radius: 2mm)?
let _a = dbg(moved(by: (1mm, 0mm), outline: ring)?.bounds().center())
let _b = dbg(distance_to(to: (3mm, 0mm), from: (0mm, 4mm)))";
    assert_eq!(values_of(lines), ["(1mm, 0mm)", "5mm"]);
}

#[test]
fn a_file_with_other_bytes_makes_another_design() {
    let text = around("/// Letters\ninput font: Font = \"any.ttf\"\nfn letters() -> Font { font }");
    let source = Source::new("example.fcad", text.as_str());
    let digest = |bytes: &'static [u8]| {
        let outcome = run(&Job {
            source: &source,
            sizes: &[],
            printer: Printer::unmeasured(),
            limits: Limits::default(),
            read: &|_| Ok(bytes.to_vec()),
        });
        outcome.design.expect("the model is right").digest()
    };
    // the same letters in two kinds of font file
    let truetype = include_bytes!("../../../../../fonts/inter/Inter-Bold-subset.ttf");
    let opentype = include_bytes!("../../../../../fonts/inter/Inter-Bold-subset.otf");
    assert_eq!(digest(truetype), digest(truetype));
    assert_ne!(digest(truetype), digest(opentype));
}

#[test]
fn a_missing_value_becomes_a_fault_with_a_reason() {
    let lines = "fn first(values: List<Length>) -> Option<Length> { if values.len() > 0 { Some(values[0]) } else { None } }
let _there = dbg(first([3mm, 4mm]).ok_or(\"no length\")?)
let _missing = dbg(match first([]).ok_or(\"no length\") { Ok(_) => \"there\", Err(own) => own.reason() })
let block = box(width: 4mm, depth: 4mm, height: 4mm, center: (0mm, 0mm, 0mm))?
let _solid = dbg(Some(block).ok_or(\"no solid\")?.volume())";
    assert_eq!(values_of(lines), ["3mm", "no length", "64mm3"]);
}

#[test]
fn many_solids_go_through_one_step() {
    let lines = "let block = box(width: 40mm, depth: 10mm, height: 10mm, center: (0mm, 0mm, 5mm))?
let tools = for i in 0..3 { box(width: 2mm, depth: 2mm, height: 20mm, center: (10mm * (i - 1), 0mm, 5mm))? }
let _cut = dbg(block.cut_all(tools)?.volume())
let _all = dbg(join_all(tools)?.summary()?.bodies)
let _with = dbg(tools[0].join_all(tools)?.volume() == join_all(tools)?.volume())
let joint: Joint = .Pins()
let _seams = dbg(block.seams(along: X, pieces: 4, joint)?.len())
let _one = dbg(block.seams(along: X, pieces: 1, joint)?.len())";
    assert_eq!(values_of(lines), ["3880mm3", "3", "true", "3", "0"]);
}

#[test]
fn text_is_set_as_its_options_say() {
    let lines = "let left = font.draw(\"HH\", size: 10mm)?.bounds()
let right = font.draw(\"HH\", size: 10mm, align: .Right)?.bounds()
let middle = font.draw(\"HH\", size: 10mm, align: .Center)?.bounds()
let _sides = dbg(left.low().x > 0mm && right.high().x < 0mm)
let _middle = dbg(abs(middle.low().x + middle.high().x) < 0.001mm)
let wide = font.draw(\"HH\", size: 10mm, letter_spacing: 3mm)?.bounds()
let _wide = dbg(abs(wide.width() - left.width() - 3mm) < 0.001mm)
let size = font.size_for_capitals(10mm)?
let _height = dbg(abs(font.capital_height(size)? - 10mm) < 0.001mm)
let _tall = dbg(abs(font.draw(\"H\", size)?.bounds().height() - 10mm) < 0.001mm)
let room = font.measure(\"HH\", size: 10mm)?
let _room = dbg(room.width > left.width() && abs(room.above + room.below - room.height) < 0.001mm)";
    let text = around(&format!(
        "/// Letters\ninput font: Font = \"any.ttf\"\nfn all() -> Result<Bool> {{\n{lines}\ntrue\n}}\nlet _all = all()"
    ));
    let source = Source::new("example.fcad", text.as_str());
    let outcome = run(&Job {
        source: &source,
        sizes: &[],
        printer: Printer::unmeasured(),
        limits: Limits::default(),
        read: &|_| Ok(include_bytes!("../../../../../fonts/inter/Inter-Bold-subset.ttf").to_vec()),
    });
    let told: Vec<&str> = outcome.log.iter().map(|(_, text)| &**text).collect();
    assert_eq!(told.len(), 6, "{told:?} {:?}", outcome.checked.problems);
    assert!(told.iter().all(|own| own.ends_with(" = true")), "{told:#?}");
}

#[test]
fn given_requires_the_declared_literal_kind_before_reading_files() {
    let model = around(
        r#"/// A file
input list: File = "list.txt"
/// On the block
input label: Text = "tag" in 1..=10
/// How many
input count: Int = 1 in 1..=9
/// Scale factor
input scale: Number = 1.5 in 1..=9
/// Whether to include a lid
input lid: Bool = true
/// How two parts meet
input fit: Fit = .Sliding
"#,
    );
    for (input, valid, invalid) in [
        ("list", r#""other.txt""#, &["10mm", "true", ".Wide"][..]),
        ("label", r#""true""#, &["10mm", "true", ".Wide"]),
        ("count", "2", &[r#""2""#, "2.0"]),
        ("scale", "2.5", &[r#""2.5""#]),
        ("width", "20mm", &[r#""20mm""#]),
        ("lid", "true", &[r#""yes""#]),
        ("fit", ".Sliding", &[r#""Sliding""#]),
    ] {
        let check = |literal| {
            let text = format!("{model}\ntest \"example\" {{ given {input} = {literal}; holds }}");
            feruscad_lang::check_only(&Source::new("example.fcad", &text))
        };
        let checked = check(valid);
        assert!(!checked.is_refused(), "{input}: {:?}", checked.problems);
        for literal in invalid {
            let checked = check(literal);
            assert!(
                checked
                    .problems
                    .iter()
                    .any(|problem| problem.code_text() == "unreadable_size"),
                "{input} = {literal}: {:?}",
                checked.problems
            );
        }
    }
}
