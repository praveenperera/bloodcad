//! Parts at a place on a plate that the model chooses

use bloodcad::Exceptions;
use bloodcad_lang::source::Source;

use crate::model::{errors, run_with};

const ANGLES: &str = "//! Two angles that reach beside each other as they print

/// Between them
input apart: Length = 2mm in 0mm..=5mm

fn build() -> Result<Design> {
    let angle = polygon([(0mm, 0mm), (60mm, 0mm), (60mm, 10mm), (10mm, 10mm), (10mm, 60mm), (0mm, 60mm)])?.extrude(5mm)?
    let first = part(\"first\", angle, plate: 1, spot: (-35mm, -35mm))?
    let second = SECOND?
    design(parts: [first, second])
}
";

fn angles(second: &str) -> Source {
    Source::new("example.bcad", ANGLES.replace("SECOND", second))
}

#[test]
fn a_spot_puts_parts_closer_than_boxes_around_them_could_lie() {
    let second = "part(\"second\", angle, print: turn(180deg, around: Z), place: (200mm, 0mm, 0mm), plate: 1, spot: (35mm + apart, 30mm))";
    let source = angles(second);
    for (size, gap) in [("apart=2mm", 2.0), ("apart=1.5mm", 1.5)] {
        let outcome = run_with(&source, &[size]);
        let design = outcome.design.expect("the model is right");
        let verified = design.verify(&Exceptions::none()).unwrap();
        let told = |id: &str| {
            let answers = &verified.report().answers;
            let mut found = answers.iter().filter(|a| a.id() == id);
            let answer = found.next().expect("it is asked for");
            assert!(found.next().is_none());
            answer.clone()
        };
        assert_eq!(told("plates").text, "the parts take 1 plate");
        let measured = told("plate-gap:first+second").measured.unwrap().value;
        assert!((measured - gap).abs() < 1e-5, "{measured}");
    }
    // the model never moves a part away by itself
    let close = run_with(&source, &["apart=0mm"]).design.unwrap();
    let refused = close.verify(&Exceptions::none()).unwrap_err();
    assert!(refused.to_string().contains("plate-gap"), "{refused}");
}

#[test]
fn a_spot_that_makes_no_sense_is_refused_at_its_part() {
    let seam = "seam(plane(at: (30mm, 0mm, 0mm), facing: X)?, .Flat)?";
    let split =
        |more: &str| format!("split(\"second\", angle, seams: [{seam}], {more}spot: (0mm, 0mm))");
    // the reason is the same without a plate, since adding one would not help
    let (placed, split) = (split("plate: 1, "), split(""));
    for (call, at, code, hint) in [
        (
            "part(\"second\", angle, spot: (35mm, 30mm))",
            "part(\"second\", angle, spot: (35mm, 30mm))",
            "bad_options",
            "name the plate too, as in `plate: 1`",
        ),
        (
            &*placed,
            &*placed,
            "bad_options",
            "give it a plate, or none",
        ),
        (&*split, &*split, "bad_options", "give it a plate, or none"),
        (
            "part(\"second\", angle, plate: 1, spot: (35mm, 30mm, 0mm))",
            "(35mm, 30mm, 0mm)",
            "type_mismatch",
            "",
        ),
    ] {
        let source = angles(call);
        let outcome = run_with(&source, &[]);
        let problems = errors(&outcome);
        let texts: Vec<String> = problems.iter().map(|p| p.render(&source)).collect();
        let text = texts.join("\n");
        assert_eq!(problems.len(), 1, "{call}: {text}");
        assert_eq!(problems[0].code_text(), code, "{text}");
        assert_eq!(source.slice(problems[0].span), at, "{text}");
        let told = problems[0].hint.as_deref().unwrap_or_default();
        assert!(told.contains(hint), "{text}");
    }
}
