//! Which way up a part prints best

use feruscad::Exceptions;
use feruscad_lang::source::Source;

use crate::model::{around, errors, printed, run_with};

/// A top of 60 x 40 x 4 mm on a leg of 20 x 20 mm
const TABLE: &str =
    "let leg = box(width: 20mm, depth: 20mm, height: 31mm, center: (0mm, 0mm, 15.5mm))?
let top = box(width: 60mm, depth: 40mm, height: 4mm, center: (0mm, 0mm, 32mm))?
let table = leg.join(top)?
";

fn values(lines: &str) -> Vec<String> {
    let value = |text: String| text.split_once(" = ").expect("a value").1.to_string();
    printed(&format!("{TABLE}{lines}"))
        .into_iter()
        .map(value)
        .collect()
}

/// The first error of lines about the table
fn refused(lines: &str) -> (String, String) {
    let source = Source::new("example.fcad", around(&format!("{TABLE}{lines}")));
    let outcome = run_with(&source, &[]);
    let error = *errors(&outcome).first().expect("an error");
    (error.code_text().to_string(), error.render(&source))
}

#[test]
fn a_table_prints_on_its_top() {
    let told = values(
        "let ways = table.print_directions(printer)?
let best = ways.best
let now = ways.all[ways.present_at]
let _same = dbg(ways.is_worth_a_turn)
let _ways = dbg(ways.all.len() > 2)
let _present = dbg((best.is_present, now.is_present))
let _fits = dbg((best.fits, best.bed_turn.is_none(), best.load_angle.is_none()))
let _contact = dbg(((best.contact / 1mm2).round(), (now.contact / 1mm2).round()))
let _support = dbg(((best.support / 1mm3).round(), (now.support / 1mm3).round()))
let _overhang = dbg((now.overhang / 1mm2).round())
let _places = dbg((best.places.len(), now.places.len(), now.starts.len()))
let _height = dbg((best.height / 1mm).round())
let _margin = dbg((now.margin.or(0mm) / 1mm).round())
let _lean = dbg(now.lean > 5deg)
let laid = table.moved(best.lay)?
let _laid = dbg((laid.bounds().size().z / 1mm).round())
let _why = dbg(ways.why)",
    );
    assert_eq!(
        told[..told.len() - 1],
        [
            "true",
            "true",
            "(false, true)",
            "(true, true, true)",
            "(2400, 400)",
            "(0, 60000)",
            "2000",
            "(0, 1, 0)",
            "34",
            "10",
            "true",
            "34",
        ]
    );
    let why = told.last().expect("a reason");
    assert!(why.contains("needs no support"), "{why}");
}

#[test]
fn a_part_that_lies_well_has_nothing_better() {
    let told = values(
        "let ways = top.print_directions(printer)?
let _better = dbg(ways.is_worth_a_turn)
let _best = dbg(ways.best.is_present)",
    );
    assert_eq!(told, ["false", "true"]);
}

#[test]
fn a_model_keeps_the_ways_of_two_parts_in_one_record() {
    let source = Source::new(
        "example.fcad",
        around(
            "struct Both { one: PrintDirections, other: PrintDirections }
fn build() -> Result<Design> {
    let one = box(width: 20mm, depth: 20mm, height: 20mm, center: (0mm, 0mm, 0mm))?
    let ways = one.print_directions(printer)?
    let both = Both(one: ways, other: ways)
    let _same = dbg(both.one.best.height == both.other.best.height)
    design(parts: [part(\"one\", one, print: both.one.best.lay)?])
}",
        ),
    );
    let outcome = run_with(&source, &[]);
    let problems: Vec<String> = errors(&outcome)
        .iter()
        .map(|own| own.render(&source))
        .collect();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert!(outcome.log[0].1.ends_with("= true"), "{:?}", outcome.log);
}

#[test]
fn goals_and_loads_change_the_choice() {
    let told = values(
        "let bar = box(width: 60mm, depth: 12mm, height: 10mm, center: (0mm, 0mm, 5mm))?
let ways = bar.print_directions(printer, goals: [.AlongLayers, .LeastSupport], loads: [Z])?
let best = ways.best
let _along = dbg(best.load_angle.or(90deg) < 1deg)
let low = bar.print_directions(printer, goals: [.Lowest])?
let _low = dbg((low.best.height / 1mm).round())
let large = bar.print_directions(printer, goals: [.MostContact])?
let _large = dbg((large.best.contact / 1mm2).round())
let few = bar.print_directions(printer, goals: [.FewestStarts])?
let _few = dbg(few.best.starts.len())",
    );
    assert_eq!(told, ["true", "10", "720", "0"]);
}

#[test]
fn numbers_without_sense_are_refused() {
    let cases = [
        ("overhang: 91deg", "91deg"),
        ("least_contact: -2mm2", "-2mm2"),
        ("least_lean: -1deg", "-1deg"),
        ("margin: -1mm", "-1mm"),
    ];
    for (option, number) in cases {
        let (_, text) = refused(&format!(
            "let _ways = table.print_directions(printer, {option})?"
        ));
        assert!(text.contains(number), "{option}: {text}");
    }
    let (_, text) = refused("let _ways = table.print_directions()?");
    assert!(text.contains("printer"), "{text}");
}

/// The notes about parts and whether the design passes
fn design(print: &str) -> (Vec<String>, bool) {
    let text = around(&format!(
        "fn table() -> Result<Solid> {{
    let leg = box(width: 20mm, depth: 20mm, height: 31mm, center: (0mm, 0mm, 15.5mm))?
    leg.join(box(width: 60mm, depth: 40mm, height: 4mm, center: (0mm, 0mm, 32mm))?)
}}
fn build() -> Result<Design> {{
    example()?
    design(parts: [part(\"table\", table()?{print})?])
}}"
    ));
    let source = Source::new("example.fcad", text);
    let outcome = run_with(&source, &[]);
    let problems = errors(&outcome);
    let problems: Vec<String> = problems.iter().map(|own| own.render(&source)).collect();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    let design = outcome.design.expect("a design");
    let (report, is_good) = match design.verify(&Exceptions::none()) {
        Ok(verified) => (verified.report().clone(), true),
        Err(refused) => (refused.report, false),
    };
    let told = report.notes.iter().filter(|note| note.part.is_some());
    (told.map(|note| note.text.clone()).collect(), is_good)
}

#[test]
fn a_tip_is_written_as_a_model_takes_it() {
    let (told, is_good) = design("");
    assert!(is_good);
    let [tip] = &told[..] else {
        panic!("{told:?}");
    };
    let (print, gain) = tip
        .strip_prefix("with `")
        .and_then(|rest| rest.split_once("` it "))
        .expect("a turn");
    assert!(
        gain.starts_with("needs no support, instead of support for "),
        "{gain}"
    );
    assert_eq!(design(&format!(", {print}")), (vec![], true));
}

#[test]
fn both_turns_of_a_tip_and_angles_below_zero_are_words_of_the_language() {
    for print in [
        "turn(-150deg, around: Y)",
        "turn(33.3deg, around: X).then(turn(-12.345deg, around: Y))",
        "turn(9deg, around: X).then(turn(8deg, around: Y)).then(turn(7deg, around: Z))",
    ] {
        design(&format!(", print: {print}"));
    }
}
