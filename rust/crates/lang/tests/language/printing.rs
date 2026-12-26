//! How a part prints, as the options of its call say it

use feruscad::Basis;

use feruscad::{Exceptions, Verdict};
use feruscad_lang::source::Source;

use crate::model::{around, errors, printed, run_with};

/// The answers about two blocks beside each other that print as one part, with these options
fn told_with(options: &str) -> Vec<(String, Verdict, bool)> {
    let model = format!(
        "fn build() -> Result<Design> {{
    let one = box(width: 10mm, depth: 10mm, height: 5mm, center: (0mm, 0mm, 2.5mm))?
    let other = box(width: 10mm, depth: 10mm, height: 5mm, center: (10.3mm, 0mm, 2.5mm))?
    design(parts: [part(\"pair\", one.join(other)?, pieces: 2{options})?])
}}"
    );
    let source = Source::new("example.fcad", around(&model));
    let outcome = run_with(&source, &[]);
    assert!(errors(&outcome).is_empty(), "{:?}", errors(&outcome));
    let report = match outcome.design.unwrap().verify(&Exceptions::none()) {
        Ok(verified) => verified.report().clone(),
        Err(refused) => refused.report,
    };
    let told = report.answers.iter();
    told.map(|a| (a.id(), a.verdict, a.is_warning)).collect()
}

#[track_caller]
fn assert_told(options: &str, id: &str, verdict: Verdict, is_warning: bool) {
    let all = told_with(options);
    let own = (id.to_string(), verdict, is_warning);
    assert!(all.contains(&own), "{options}: {all:?}");
}

#[test]
fn a_relief_and_a_gap_between_bodies_are_options_of_a_part() {
    let (gap, first) = ("body-gap:pair", "first-layer:pair");
    assert_told("", gap, Verdict::Holds(Basis::Bounded), false);
    // the first layer of both spreads over the gap
    assert_told("", first, Verdict::Holds(Basis::Bounded), true);
    for relief in [
        "relief: .ByPrinter",
        "relief: .By(0.2mm)",
        "relief: .By(printer.first_layer_spread())",
    ] {
        assert_told(
            &format!(", {relief}"),
            first,
            Verdict::Holds(Basis::Bounded),
            false,
        );
    }
    assert_told(
        ", body_gap: .Loose",
        gap,
        Verdict::Holds(Basis::Bounded),
        false,
    );
    assert_told(
        ", body_gap: 0.3mm",
        gap,
        Verdict::Holds(Basis::Bounded),
        false,
    );
    assert_told(
        ", body_gap: 0.4mm",
        gap,
        Verdict::Fails(Basis::Bounded),
        false,
    );
}

#[test]
fn the_spread_of_the_first_layer_is_a_length_of_the_printer() {
    assert_eq!(
        printed("let _spread = dbg(printer.first_layer_spread())"),
        ["printer.first_layer_spread() = 0.15mm"]
    );
}

#[test]
fn a_relief_or_a_gap_that_no_part_can_have_is_refused() {
    for (option, words) in [
        (
            "relief: .By(2mm)",
            "a first layer gets from 0 to 1 mm narrower on each side",
        ),
        (
            "relief: .By(-0.1mm)",
            "a first layer gets from 0 to 1 mm narrower on each side",
        ),
        (
            "relief: .By(1.01mm)",
            "a first layer gets from 0 to 1 mm narrower on each side",
        ),
        ("body_gap: .Press", "a press fit has no gap"),
        ("body_gap: 0.01mm", "body gap"),
        ("body_gap: 0mm", "write a gap above 0.02mm"),
        ("relief: .No", "the cases are ByPrinter, By"),
    ] {
        let line = format!(
            "let _own = part(\"a\", box(width: 9mm, depth: 9mm, height: 9mm, center: (0mm, 0mm, 0mm))?, {option})?"
        );
        let source = Source::new("example.fcad", around(&line));
        let outcome = run_with(&source, &[]);
        let told = errors(&outcome);
        assert_eq!(told.len(), 1, "{option}: {told:?}");
        let text = told[0].render(&source);
        assert!(text.contains(words), "{option}: {text}");
    }
}
