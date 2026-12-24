//! What values come to

use bloodcad_lang::source::Source;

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

#[test]
fn quantities_keep_track_of_their_units() {
    assert_values(
        "",
        &[
            ("2cm + 5mm", "25mm"),
            ("1in - 0.4mm", "25mm"),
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
    let source = Source::new("example.bcad", around(lines));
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
    let source = Source::new("example.bcad", around(&lines));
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
    let source = Source::new("example.bcad", around(lines));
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
    let source = Source::new("example.bcad", around(lines));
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
        let source = Source::new("example.bcad", around(lines));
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
let made = design(parts: [block], fits: [], requirements: for i in 0..0 { volume_at_most(block, 1cm3) })?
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
    let source = Source::new("example.bcad", around(&model("Degenerat")));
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
    let source = Source::new("example.bcad", around(lines));
    let outcome = run_with(&source, &[]);
    assert_eq!(errors(&outcome).len(), 1);
    assert!(outcome.design.is_none());
}

#[test]
fn a_model_cannot_catch_that_a_loop_uses_the_steps_up() {
    let lines = "fn many() -> Result<Int> { Ok(for _ in 0..9000000 with sum = 0 { sum + 1 }) }
fn caught() -> Int { match many() { Ok(count) => count, Err(_) => 0 } }
let _count = dbg(caught())";
    let source = Source::new("example.bcad", around(lines));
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
    let source = Source::new("example.bcad", around(lines));
    let outcome = run_with(&source, &[]);
    let told: Vec<&str> = errors(&outcome).iter().map(|own| own.code_text()).collect();
    assert_eq!(told, ["out_of_reach"]);
    assert!(
        outcome.log[0].1.ends_with("= [6mm, 2mm]"),
        "{}",
        outcome.log[0].1
    );
}
