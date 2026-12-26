//! Points along directions, angles between them, regular outlines and fits whose class is an input

use feruscad::Exceptions;
use feruscad_lang::source::Source;

use crate::model::{around, errors, printed, run_with};

/// What `dbg` prints behind the sign
fn values(lines: &str) -> Vec<String> {
    let lines = printed(lines).into_iter();
    let values = lines.map(|line| line.split_once(" = ").expect("a value").1.to_string());
    values.collect()
}

#[test]
fn a_direction_times_a_length_is_a_step_to_a_point() {
    let lines = "let way = direction(toward: (3mm, 0mm, -4mm))?
let from = (1mm, 2mm, 3mm)
dbg(from + way * 5mm)
dbg(from - 5mm * way)
dbg(-Z * (width / 2))
dbg(axis(through: from, along: way).at(-5mm))
dbg(way)
dbg(way.angle_to(-X))
dbg(Z.angle_to(X))";
    assert_eq!(
        values(lines),
        [
            "(4mm, 2mm, -1mm)",
            "(-2mm, 2mm, 7mm)",
            "(0mm, 0mm, -10mm)",
            "(-2mm, 2mm, 7mm)",
            "(0.6, 0, -0.8)",
            "126.869898deg",
            "90deg",
        ]
    );
}

#[test]
fn a_direction_without_a_length_says_how_to_make_a_step() {
    for line in [
        "dbg((1mm, 2mm, 3mm) + Z)",
        "dbg(Z * 5)",
        "dbg(X + Z)",
        "dbg(Z / 2mm)",
    ] {
        let source = Source::new("example.fcad", around(line));
        let outcome = run_with(&source, &[]);
        let [problem] = &errors(&outcome)[..] else {
            panic!("`{line}` gives one error");
        };
        let hint = problem.hint.as_deref().expect("a hint");
        assert!(hint.contains("`at + Z * 5mm`"), "`{line}`: {hint}");
    }
}

#[test]
fn a_regular_outline_goes_from_flat_to_flat() {
    let lines = "let nut = regular(sides: 6, across: 7mm)?
dbg(nut.bounds())
dbg(nut.turned(90deg)?.bounds().high)
dbg(regular(sides: 4, across: 10mm, at: (20mm, 0mm))?.area())";
    assert_eq!(
        values(lines),
        [
            "low: (-4.041mm, -3.5mm), high: (4.041mm, 3.5mm)",
            "(3.5mm, 4.041452mm)",
            "100mm2",
        ]
    );
    let source = Source::new(
        "example.fcad",
        around("dbg(regular(sides: 2, across: 7mm)?)"),
    );
    let outcome = run_with(&source, &[]);
    let [problem] = &errors(&outcome)[..] else {
        panic!("two sides are refused");
    };
    assert_eq!(
        problem.message,
        "regular outline: an outline has at least 3 sides, not 2"
    );
}

#[test]
fn a_class_of_fit_that_is_an_input_takes_one_call() {
    let model = "/// How tight the peg sits
input class: Fit = .Sliding
fn build() -> Result<Design> {
    // the peg stands on the plate until it is pulled up
    let plate = box(width: 20mm, depth: 20mm, height: 4mm, center: (0mm, 0mm, 2mm))?
    let peg = box(width: 5mm, depth: 5mm, height: 9mm, center: (0mm, 0mm, 8.5mm))?
    let plate = part(\"plate\", plate)?
    let peg = part(\"peg\", peg)?
    design(parts: [plate, peg], fits: [plate.fit_of(peg, class: class, pulled: Z * printer.gap(class))?])
}";
    for class in ["Press", "Snug", "Sliding", "Loose"] {
        let source = Source::new("example.fcad", around(model));
        let outcome = run_with(&source, &[&format!("class={}", class.to_lowercase())]);
        assert!(
            errors(&outcome).is_empty(),
            "{class}: {:?}",
            errors(&outcome)
        );
        let design = outcome.design.expect("a design");
        let report = match design.verify(&Exceptions::none()) {
            Ok(verified) => verified.report().clone(),
            Err(refused) => refused.report,
        };
        // parts that press are not pulled apart before the gap is measured
        let fit = match class {
            "Press" => "clearance:plate+peg",
            _ => "clearance:plate+peg/0,0,",
        };
        let ids: Vec<String> = report.answers.iter().map(|own| own.id()).collect();
        let of_fit = |id: &&String| id.starts_with("clearance:plate+peg");
        let found: Vec<&String> = ids.iter().filter(of_fit).collect();
        assert!(
            found.len() == 1 && found[0].starts_with(fit) && (class != "Press" || found[0] == fit),
            "{class}: {found:?}"
        );
        let open: Vec<_> = report.open().map(|own| own.id()).collect();
        assert!(open.is_empty(), "{class}: {open:?}");
    }
}
