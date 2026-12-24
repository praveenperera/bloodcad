//! Every explanation is true: its mistake gives its code, and its cure does not

use bloodcad_lang::source::Source;
use bloodcad_lang::{codes, explain};

use crate::model::{around, run_with};

/// These have no example, as they need a command, a file beyond any size, or both. Other tests give them
const WITHOUT: [&str; 8] = [
    "too_deep",
    "too_long",
    "unknown_size",
    "bad_size",
    "size_out_of_range",
    "missing_file",
    "geometry",
    "internal",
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
            let of_sdk = bloodcad::FaultCode::ALL
                .iter()
                .any(|own| own.as_str() == code);
            assert!(of_sdk || WITHOUT.contains(&code), "{code} has no example");
            continue;
        };
        let found = |lines: &str| {
            let source = Source::new("example.bcad", around(lines));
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
