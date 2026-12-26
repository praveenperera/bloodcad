//! Every explanation is true: its mistake gives its code, and its cure does not

use feruscad_lang::source::Source;
use feruscad_lang::{calls, codes, explain};

use crate::model::{around, run_with};

/// These have no example, as they need a command, or a file or a run beyond any size. Other tests give them
const WITHOUT: [&str; 17] = [
    "too_deep",
    "too_long",
    "unknown_size",
    "unreadable_size",
    "size_out_of_range",
    "broken_rule",
    "missing_file",
    "bad_command",
    "unknown_exception",
    "unknown_code",
    "unknown_topic",
    "bad_printer_profile",
    "bad_values_file",
    "unwritable_file",
    "geometry",
    "internal",
    "too_much_memory",
];

#[test]
fn mistakes_give_their_code_and_cures_do_not() {
    let mut examples = 0;
    for code in codes() {
        let explanation = explain(code).expect("every code has a text");
        assert!(
            explanation.text.len() > 20,
            "{code} says {:?}",
            explanation.text
        );
        let Some(wrong) = explanation.wrong else {
            let of_sdk = feruscad::FaultCode::ALL
                .iter()
                .any(|own| own.as_str() == code);
            assert!(of_sdk || WITHOUT.contains(&code), "{code} has no example");
            continue;
        };
        let found = |lines: &str| {
            let source = Source::new("example.fcad", around(lines));
            let problems = run_with(&source, &[]).checked.problems;
            let texts: Vec<String> = problems
                .iter()
                .map(|problem| problem.render(&source))
                .collect();
            (
                problems
                    .iter()
                    .map(|problem| problem.code_text().to_string())
                    .collect::<Vec<_>>(),
                texts.join("\n"),
            )
        };
        let (codes, text) = found(wrong);
        assert!(
            codes.iter().any(|own| own == code),
            "the mistake of {code} gives {codes:?}\n{text}"
        );
        if let Some(right) = explanation.right {
            let (codes, text) = found(right);
            let others: Vec<&String> = codes
                .iter()
                .filter(|own| *own != "unused_binding")
                .collect();
            assert!(
                others.is_empty(),
                "the cure of {code} gives {codes:?}\n{text}"
            );
            assert!(code != "unused_binding" || codes.is_empty(), "{text}");
        }
        examples += 1;
    }
    assert!(examples >= 40, "only {examples} examples ran");
}

#[test]
fn a_code_of_the_sdk_has_its_meaning() {
    let fault = explain("crosses_itself").expect("the SDK has this code");
    assert_eq!(fault.text, "An outline crosses or touches itself or a hole");
    assert_eq!(explain("no_such_code"), None);
}

#[test]
fn the_list_of_fault_codes_has_the_one_of_the_model() {
    let listed: Vec<String> = calls(Some("FaultCode"))
        .into_iter()
        .map(|own| own.signature)
        .collect();
    assert!(listed.contains(&"FaultCode.Degenerate".to_string()));
    assert!(
        listed.contains(&"FaultCode.Refused".to_string()),
        "{listed:?}"
    );
}

#[test]
fn every_code_has_one_meaning() {
    let mut all: Vec<&str> = codes().collect();
    let count = all.len();
    assert!(count > feruscad::FaultCode::ALL.len() + 40, "{count} codes");
    all.sort_unstable();
    let twice: Vec<&str> = all
        .windows(2)
        .filter(|two| two[0] == two[1])
        .map(|two| two[0])
        .collect();
    assert!(
        twice.is_empty(),
        "codes of the language and of the SDK: {twice:?}"
    );
}

#[test]
fn the_units_of_the_explanation_are_the_ones_there_are() {
    let text = explain("unknown_unit").expect("it is a code").text;
    let mut named: Vec<&str> = text
        .split(". ")
        .filter_map(|part| part.split_once(": "))
        .flat_map(|(_, units)| units.trim_end_matches('.').split(", "))
        .collect();
    let mut all: Vec<&str> = feruscad_units::UNITS
        .iter()
        .map(|unit| unit.symbol)
        .collect();
    named.sort_unstable();
    all.sort_unstable();
    assert_eq!(named, all);
}
