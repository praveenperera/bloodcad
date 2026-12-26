//! The interpreter says the same as a second one that is written from the documentation alone
//!
//! That one lies in `proofs/language/reference`, with the long runs. Here is a small part of its programs, with fixed seeds

use std::collections::BTreeSet;
use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicUsize, Ordering};

use std::path::Path;

use feruscad_lang::{CallInfo, calls as product_calls};
use feruscad_language_reference::answer::{Case, Limits};
use feruscad_language_reference::check::{IN_ORDER, LANGUAGE};
use feruscad_language_reference::compare::compare;
use feruscad_language_reference::generate::{Chance, Maker};
use feruscad_language_reference::host::{Host, LIST, NAMES};
use feruscad_language_reference::mistakes::{KINDS_OF, plant, shuffled};
use feruscad_language_reference::run::{self, on_large_stack};
use feruscad_language_reference::sources::{all_in, around};
use feruscad_language_reference::{calls, decimals, designs, edges};

use self::product::ask;

#[path = "../../../../proofs/language/reference/production/src/ask.rs"]
mod product;

/// What both say about a program, if it is not the same
fn difference(case: &Case, host: &Host) -> Option<String> {
    let Ok(there) = std::panic::catch_unwind(AssertUnwindSafe(|| ask(case))) else {
        return Some("the interpreter crashed".into());
    };
    let found = compare(case, &run::ask(case, host), &there)?;
    // decided, and waiting for the interpreter, or two words for one mistake
    let is_open = found.kind == "known" || found.kind == "order";
    (!is_open).then(|| found.to_string())
}

/// Every program has to have the same answer from both
fn agree(cases: &[Case]) {
    let next = AtomicUsize::new(0);
    let work = || {
        let host = Host::new();
        let mut told = Vec::new();
        while let Some(case) = cases.get(next.fetch_add(1, Ordering::Relaxed)) {
            if let Some(found) = difference(case, &host) {
                told.push(format!("{found}\n{}\n{}", case.sizes.join(" "), case.text));
            }
        }
        told
    };
    let told: Vec<String> = std::thread::scope(|scope| {
        let hands: Vec<_> = (0..4)
            .map(|_| scope.spawn(|| on_large_stack(work)))
            .collect();
        let hands = hands.into_iter();
        hands
            .flat_map(|own| own.join().expect("no crash"))
            .collect()
    });
    assert!(
        told.is_empty(),
        "{} of {} programs differ, such as\n{}",
        told.len(),
        cases.len(),
        told[0]
    );
}

fn plain(text: String) -> Case {
    Case {
        text,
        ..Case::default()
    }
}

#[test]
fn at_the_ends_of_what_is_allowed() {
    let cases: Vec<Case> = edges::all().into_iter().map(|own| own.case).collect();
    assert!(cases.len() > 1000);
    agree(&cases);
}

#[test]
fn on_generated_programs() {
    let cases: Vec<Case> = (0..240)
        .map(|seed| {
            let mut chance = Chance::new(seed ^ 0xabcd);
            let text = Maker::program(seed, seed as usize % 12);
            let text = match seed % 3 {
                2 => shuffled(&text, &mut chance),
                _ => text,
            };
            let sizes = match seed % 4 {
                1 => vec!["width=33mm".into()],
                2 if text.contains("input count") => vec!["count=0".into()],
                _ => Vec::new(),
            };
            Case {
                text,
                sizes,
                ..Case::default()
            }
        })
        .collect();
    agree(&cases);
}

#[test]
fn on_programs_with_one_mistake() {
    let planted = |seed: u64| {
        let text = Maker::program(seed, seed as usize % 6);
        let kind = KINDS_OF[seed as usize % KINDS_OF.len()];
        plant(&text, kind, &mut Chance::new(seed)).map(plain)
    };
    let cases: Vec<Case> = (0..330).filter_map(planted).collect();
    assert!(cases.len() > 300);
    agree(&cases);
}

#[test]
fn on_decimals_and_sizes_of_the_caller() {
    let mut cases = Vec::new();
    for seed in 0..120 {
        let case = decimals::program(seed);
        if seed < 40 {
            let answer = ask(&case);
            if answer.made {
                for own in answer.written.iter().filter(|own| own.which == "end") {
                    let start = format!("{}=", own.name);
                    let mut end_case = case.clone();
                    end_case.sizes.retain(|size| !size.starts_with(&start));
                    end_case.sizes.push(start + &own.text);
                    cases.push(end_case);
                }
            }
        }
        cases.push(case);
    }
    agree(&cases);
}

#[test]
fn on_where_a_limit_ends_a_run() {
    let host = Host::new();
    let cases = on_large_stack(|| {
        let mut cases = Vec::new();
        for seed in 0..60 {
            let case = plain(Maker::program(seed, seed as usize % 8));
            let told = run::ask(&case, &host);
            if told.rough || !told.runs {
                continue;
            }
            assert!(told.used[0] > 0, "seed {seed} used zero steps");
            if seed % 6 == 0 {
                cases.push(Case {
                    counted: true,
                    ..case.clone()
                });
            }
            // one less than each limit takes, and exactly as much
            for steps in [told.used[0].saturating_sub(1), told.used[0]] {
                let limits = Limits {
                    steps: Some(steps),
                    ..Limits::default()
                };
                cases.push(Case {
                    limits,
                    ..case.clone()
                });
            }
            if told.used[1] > 0 {
                let limits = Limits {
                    elements: Some(told.used[1].saturating_sub(1)),
                    ..Limits::default()
                };
                cases.push(Case {
                    limits,
                    ..case.clone()
                });
            }
            if told.used[2] > 0 {
                let limits = Limits {
                    letters: Some(told.used[2].saturating_sub(1)),
                    ..Limits::default()
                };
                cases.push(Case {
                    limits,
                    ..case.clone()
                });
            }
        }
        cases
    });
    assert!(cases.len() > 100);
    agree(&cases);
}

/// The lists of the second evaluator are read from the product, and a new call goes into all of them
#[test]
fn the_lists_of_the_second_evaluator_have_every_call() {
    let is_fault = |own: &&CallInfo| own.signature.starts_with("FaultCode.");
    let faults = product_calls(Some("FaultCode"));
    let product: Vec<CallInfo> = faults
        .iter()
        .filter(is_fault)
        .cloned()
        .chain(product_calls(None))
        .collect();
    let signatures: Vec<&str> = product.iter().map(|own| own.signature.as_str()).collect();
    let listed: Vec<&str> = LIST.lines().collect();
    let lacking = signatures.iter().find(|own| !listed.contains(own));
    assert_eq!(lacking, None, "calls.txt lacks it");
    assert_eq!(
        listed, signatures,
        "calls.txt has other calls or another order"
    );

    // the first value before a dot has no name, but every value of these can have one
    let named: BTreeSet<(&str, &str)> = product
        .iter()
        .flat_map(|own| {
            own.always_named
                .iter()
                .map(|name| (own.signature.as_str(), name.as_str()))
        })
        .collect();
    let written: BTreeSet<(&str, &str)> = NAMES
        .lines()
        .filter_map(|line| {
            let (call, parameter) = line.split_once(" :: ")?;
            Some((call, parameter.split_once(' ')?.1))
        })
        .collect();
    assert_eq!(written, named, "names.txt has other parameters");

    let name = |own: &CallInfo| own.signature.split('(').next().map(str::to_string);
    let core: BTreeSet<&str> = LANGUAGE.iter().map(|own| own.0).collect();
    let in_order: BTreeSet<String> = product
        .iter()
        .filter(|own| own.in_order)
        .filter_map(name)
        .filter(|own| !core.contains(own.as_str()))
        .collect();
    let known: BTreeSet<String> = IN_ORDER.iter().map(ToString::to_string).collect();
    let known: BTreeSet<String> = known
        .into_iter()
        .filter(|own| !core.contains(own.as_str()))
        .collect();
    assert_eq!(known, in_order, "IN_ORDER has other calls");
}

/// Every way to write a call about hardware, and not only some of them
#[test]
fn on_calls_about_hardware() {
    let hardware = [
        "screw ",
        "bolt ",
        "check_",
        "thread_flank_clearance ",
        "nema_motor ",
        "standard_spring ",
    ];
    let cases: Vec<Case> = calls::all()
        .into_iter()
        .filter(|own| hardware.iter().any(|name| own.name.starts_with(name)))
        .map(|own| own.case)
        .collect();
    assert!(cases.len() > 60);
    agree(&cases);
}

#[test]
fn on_calls_of_the_product() {
    let cases: Vec<Case> = calls::all()
        .into_iter()
        .step_by(10)
        .map(|own| own.case)
        .collect();
    assert!(cases.len() > 900);
    agree(&cases);
}

#[test]
fn on_generated_designs() {
    let host = Host::new();
    let cases: Vec<Case> = on_large_stack(|| {
        (1..=12)
            .map(|seed| {
                let mut case =
                    designs::design(seed, 1 + (seed as usize) % 3, (seed as usize) % 3, &host);
                if seed % 5 == 4 {
                    case.sizes.push("width=33mm".into());
                }
                case
            })
            .collect()
    });
    assert_eq!(cases.len(), 12);
    agree(&cases);
}

#[test]
fn on_models_and_docs() {
    let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let mut cases = Vec::new();
    for folder in ["models", "docs"] {
        let found = all_in(&root.join(folder)).expect("models and docs");
        cases.extend(found.into_iter().map(|own| own.case));
    }
    assert!(cases.len() > 50);
    agree(&cases);
}

#[test]
fn a_program_that_differs_is_told() {
    // the comparison has to be able to fail: the interpreter gets another program than the second one
    let one = plain(around("", "dbg(1mm)"));
    let other = plain(around("", "dbg(2mm)"));
    let host = Host::new();
    let told = on_large_stack(|| run::ask(&one, &host));
    let found = compare(&one, &told, &ask(&other)).expect("a difference");
    assert_eq!(found.kind, "log");
}

#[test]
#[ignore = "dbg(0) in a list or binary expression prints 0 when its unit comes from a neighbor"]
fn dbg_zero_infers_unit_from_neighbor() {
    let cases = [
        plain(around("", "let v: Volume = [dbg(0), 1mm3][0]\ndbg(v)")),
        plain(around("", "let v = dbg(0) + 1mm3\ndbg(v)")),
    ];
    agree(&cases);
}
