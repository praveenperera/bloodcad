use std::cell::RefCell;

use feruscad_lang::diagnostic::{Code, Diagnostic};
use feruscad_lang::source::Span;
use feruscad_lang::{InputInfo, InputRule, InputRuleViolation};

use super::{EndBuild, Ends, Moved, Outcome, try_ends};

/// A whole number from 1 to 3 that stands at 2
fn number(name: &str) -> InputInfo {
    InputInfo {
        name: name.into(),
        doc: String::new(),
        ty: "Int".into(),
        default: "2".into(),
        range: Some(("1".into(), "3".into())),
        choices: Vec::new(),
        edges: vec!["1".into(), "3".into()],
    }
}

/// A switch that is on
fn switch(name: &str) -> InputInfo {
    InputInfo {
        ty: "Bool".into(),
        default: "true".into(),
        range: None,
        edges: vec!["false".into(), "true".into()],
        ..number(name)
    }
}

fn refused(why: &str) -> Outcome {
    let why = Diagnostic::new(Code::Refused, Span::default(), why);
    Outcome::ModelRefuses(Box::new(why))
}

/// A rule that reads these inputs and does not hold
fn ruled_out(text: &str, inputs: &[&str]) -> Outcome {
    let rule = InputRule {
        text: text.into(),
        reason: None,
        inputs: inputs.iter().map(|own| own.to_string()).collect(),
        span: Span::default(),
    };
    let values = Vec::new();
    Outcome::RuledOut(vec![InputRuleViolation { rule, values }])
}

/// Tries a model that is a rule about its sizes, and gives the builds that it took
fn tried(
    inputs: &[InputInfo],
    most: usize,
    rule: impl Fn(&dyn Fn(&str) -> i32) -> Outcome,
) -> (Ends, Vec<Moved>) {
    let stands: Vec<(String, String)> = inputs
        .iter()
        .map(|own| (own.name.clone(), own.default.clone()))
        .collect();
    let builds = RefCell::new(Vec::new());
    let mut build = |moved: Moved| {
        builds.borrow_mut().push(moved.clone());
        let value = |name: &str| {
            let mut all = moved.iter().chain(&stands);
            let (_, value) = all.find(|(own, _)| own == name).expect("a size");
            value.parse().unwrap_or(i32::from(value == "true"))
        };
        EndBuild {
            outcome: rule(&value),
            warnings: Some(Vec::new()),
            trouble: "nothing to stand on\n".into(),
            json: Vec::new(),
            moved,
        }
    };
    let ends = try_ends(inputs, &stands, Vec::new(), most, &mut build);
    (ends, builds.into_inner())
}

fn text(ends: &Ends) -> String {
    let mut out = String::new();
    ends.text(&mut out);
    out
}

/// The lines about combinations, so with two sizes at least
fn sets(ends: &Ends) -> Vec<String> {
    let text = text(ends);
    let lines = text.lines().filter(|line| line.matches('=').count() > 1);
    lines.map(String::from).collect()
}

/// Five sizes that are good alone, a rod that is only good with a short throw, and what goes wrong with two or three of them
fn clashing(size: &dyn Fn(&str) -> i32) -> Outcome {
    if size("rod") == 1 && size("throw") > 1 {
        refused("the rod is too short for the throw")
    } else if size("wall") == 3 && size("slot") == 1 {
        refused("there is no room for the slot")
    } else if ["rib", "wall", "slot"].iter().all(|own| size(own) == 3) {
        Outcome::Fails { has_finding: true }
    } else {
        Outcome::Holds
    }
}

fn clashing_inputs() -> Vec<InputInfo> {
    let mut all: Vec<InputInfo> = ["wall", "slot", "rib", "throw", "rod"].map(number).into();
    all.insert(3, switch("lid"));
    all
}

#[test]
fn sizes_are_tried_together_and_only_those_that_it_takes_are_named() {
    let (ends, builds) = tried(&clashing_inputs(), 40, clashing);
    let text = text(&ends);
    assert!(!ends.is_good());
    // an end where a size stands already is not built again
    let alone = builds.iter().filter(|own| own.len() == 1).count();
    assert_eq!(alone, 11);
    for line in [
        "\nthe model refuses it with rod=1: the rod is too short for the throw\n",
        "\n11 ends: 10 hold, the model refuses 1, which is no failure\n",
    ] {
        assert!(text.contains(line), "{text}");
    }
    // all low holds with the short rod, and all high needs only three of its five to fail
    assert_eq!(
        sets(&ends)[..2],
        [
            "holds with wall=1 slot=1 rib=1 throw=1 rod=1",
            "fails with wall=3 slot=3 rib=3"
        ]
    );
    assert_eq!(sets(&ends).len(), 3, "{text}");
    assert_eq!(
        sets(&ends)[2],
        "the model refuses it with wall=3 slot=1: there is no room for the slot"
    );
    // five numbers with two ends and a switch with one
    let together = builds.len() - alone;
    assert!(
        text.contains(&format!(
            "together: all 50 pairs of ends, in builds of {together} of 474 combinations\n"
        )),
        "{text}"
    );
    assert_eq!(ends.failures(), "1 combination of ends failed");
}

#[test]
fn no_more_is_built_than_allowed_and_the_rest_is_never_called_tried() {
    for most in [0, 1, 3, 7, 40] {
        let (ends, builds) = tried(&clashing_inputs(), most, clashing);
        let together = builds.iter().filter(|own| own.len() > 1).count();
        assert_eq!(ends.together.builds, together);
        assert!(together <= most, "{together} of {most}");
        // each build is another one
        for (at, own) in builds.iter().enumerate() {
            assert!(!builds[..at].contains(own), "{own:?} twice");
        }
        let text = text(&ends);
        assert_eq!(text.contains("all 50 pairs"), most == 40, "{text}");
        assert!(!text.contains("of all"), "{text}");
        if most == 0 {
            assert!(text.contains("only one size moved at a time. --builds 40 also"));
        } else if most < 40 {
            let more = format!(". --builds {} tries more\n", 2 * most);
            assert!(text.contains(&more), "{text}");
            assert!(
                text.contains(" of 50 pairs of ends, in builds of "),
                "{text}"
            );
        }
    }
}

#[test]
fn every_combination_is_only_all_when_all_were_built() {
    let two = [number("a"), number("b")];
    let (ends, builds) = tried(&two, 40, |_| Outcome::Holds);
    assert_eq!(builds.len(), 8);
    let whole = text(&ends);
    assert!(whole.contains(
        "together: all 4 pairs of ends, in builds of all 4 combinations\nvalues between the ends can still go wrong\n"
    ), "{whole}");
    let (ends, builds) = tried(&two, 3, |_| Outcome::Holds);
    assert_eq!(builds.len(), 7);
    assert!(
        text(&ends).contains("together: 3 of 4 pairs of ends, in builds of 3 of 4 combinations")
    );

    // three share their builds, so all pairs were there and most combinations were not
    let three = [number("a"), number("b"), number("c")];
    let (ends, builds) = tried(&three, 40, |_| Outcome::Holds);
    let together = builds.len() - 6;
    assert!(together < 12, "{together}");
    let part = format!(
        "all 12 pairs of ends, in builds of {together} of 20 combinations\nthe other combinations, and"
    );
    assert!(text(&ends).contains(&part), "{}", text(&ends));

    // one size alone has nothing to stand with
    let (ends, _) = tried(&two[..1], 40, |_| Outcome::Holds);
    assert_eq!(
        text(&ends),
        "holds with a=1\nholds with a=3\n2 ends: 2 hold\nrange ends [evidence: sampled]\n"
    );
}

/// Refuses the lowest three together, while two of them already give no shape
#[test]
fn no_failure_hides_behind_a_refusal() {
    let rule = |size: &dyn Fn(&str) -> i32| match ["a", "b", "c"].map(size) {
        [1, 1, 1] => refused("too small together"),
        [1, 1, _] => Outcome::Fails { has_finding: true },
        _ => Outcome::Holds,
    };
    // in the first of these no build is left after the first reduction
    for most in [4, 40] {
        let (ends, _) = tried(&["a", "b", "c"].map(number), most, rule);
        assert!(!ends.is_good());
        let sets = sets(&ends);
        assert!(sets.contains(&"fails with a=1 b=1".into()), "{sets:?}");
        let refusal = "the model refuses it with a=1 b=1 c=1: too small together";
        assert!(sets.contains(&refusal.into()), "{sets:?}");
    }
}

/// Refuses one end alone, and beside another end for a reason of its own or for the same one with other numbers
#[test]
fn a_pair_that_is_refused_for_a_new_reason_is_told() {
    let rule = |size: &dyn Fn(&str) -> i32| match ["a", "b", "c"].map(size) {
        [1, 3, _] => refused("the slot is wider than the wall"),
        [1, 2, c] => refused(&format!("it needs {} mm", 10 * c)),
        _ => Outcome::Holds,
    };
    let (ends, _) = tried(&["a", "b", "c"].map(number), 40, rule);
    assert!(ends.is_good());
    let text = text(&ends);
    assert!(text.contains("the model refuses it with a=1: it needs 20 mm\n"));
    assert!(text.contains("the model refuses it with a=1 b=3: the slot is wider than the wall\n"));
    // the same reason with 10 and 30 mm is no news
    assert!(!text.contains("a=1 c="), "{text}");
    assert!(text.contains("together: all 12 pairs"), "{text}");
}

#[test]
fn what_fails_alone_is_a_failure_and_stays_out_of_the_pairs() {
    let rule = |size: &dyn Fn(&str) -> i32| match size("a") {
        3 => Outcome::Fails { has_finding: true },
        _ => Outcome::Holds,
    };
    let (ends, builds) = tried(&["a", "b"].map(number), 40, rule);
    assert!(!ends.is_good());
    assert_eq!(ends.failures(), "1 of 4 ends failed");
    assert!(text(&ends).contains("\nfails with a=3\nnothing to stand on\n"));
    let with_it = |own: &&Moved| own.len() > 1 && own.contains(&("a".into(), "3".into()));
    assert_eq!(builds.iter().filter(with_it).count(), 0);
}

/// Any rule about sizes ends, with honest numbers and no failure that a build had and nobody hears of
#[test]
fn every_failure_that_was_built_is_told() {
    let inputs: Vec<InputInfo> = ["a", "b", "c", "d", "e"].map(number).into();
    for seed in 0..400_u64 {
        let failures = RefCell::new(0);
        let rule = |size: &dyn Fn(&str) -> i32| {
            let place = inputs
                .iter()
                .fold(seed, |at, own| at * 3 + size(&own.name) as u64 - 1);
            // spreads the places without a pattern
            let mixed = (place ^ (place >> 7)).wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 58;
            match mixed {
                0..4 => {
                    *failures.borrow_mut() += 1;
                    Outcome::Fails { has_finding: true }
                }
                4..10 => refused("they do not go together"),
                _ => Outcome::Holds,
            }
        };
        for most in [5, 40, 1000] {
            *failures.borrow_mut() = 0;
            let (ends, builds) = tried(&inputs, most, rule);
            let has_failed = *failures.borrow() > 0;
            assert_eq!(ends.is_good(), !has_failed, "seed {seed}: {}", text(&ends));
            let together = builds.iter().filter(|own| own.len() > 1).count();
            assert_eq!(ends.together.builds, together);
            assert!(together <= most);
        }
    }
}

/// Two of five sizes do not go together, so whatever the others are
#[test]
fn what_a_rule_does_not_allow_is_no_build_and_its_ends_are_named() {
    let rule = |size: &dyn Fn(&str) -> i32| match ["b", "d"].map(size) {
        [3, 1] => ruled_out("d > b - 2", &["d", "b"]),
        _ => Outcome::Holds,
    };
    let inputs = ["a", "b", "c", "d", "e"].map(number);
    let (ends, rows) = tried(&inputs, 40, rule);
    assert!(ends.is_good());
    let text = text(&ends);
    let line = "\nruled out by input rule with b=3 d=1: require d > b - 2\n";
    assert_eq!(text.matches("ruled out by input rule with").count(), 1);
    assert!(text.contains(line), "{text}");
    let own = &ends.together;
    assert_eq!(
        (own.pairs, own.pairs_tried, own.pairs_ruled_out),
        (40, 39, 1)
    );
    let together = rows.iter().filter(|own| own.len() > 1).count();
    assert_eq!(own.builds + own.ruled_out, together);
    assert!(text.contains("together: all 39 other pairs of ends, in builds of "));
}

#[test]
fn an_end_that_a_rule_does_not_allow_alone_is_tried_beside_others() {
    let rule = |size: &dyn Fn(&str) -> i32| match ["a", "b"].map(size) {
        [1, 1] => Outcome::Fails { has_finding: true },
        [1, 2 | 3] => ruled_out("a >= b", &["a", "b"]),
        _ => Outcome::Holds,
    };
    let (ends, _) = tried(&["a", "b"].map(number), 40, rule);
    assert!(!ends.is_good());
    let text = text(&ends);
    for line in [
        "ruled out by input rule with a=1: require a >= b\n",
        "\n4 ends: 3 hold, 1 is ruled out by input rules and not built\n",
        "\nfails with a=1 b=1\n",
        "\nruled out by input rules and not built: 1 pair and 1 combination of ends\n",
        "\ntogether: all 3 other pairs of ends, in builds of 3 of 4 combinations\nvalues between",
    ] {
        assert!(text.contains(line), "{text}");
    }
}

#[test]
fn ends_that_no_rule_allows_are_never_called_good() {
    let rule = |size: &dyn Fn(&str) -> i32| match ["a", "b"].map(size) {
        [2, 2] => Outcome::Holds,
        _ => ruled_out("a == 2 && b == 2", &["a", "b"]),
    };
    for most in [0, 1, 40] {
        for inputs in [&["a", "b"].map(number)[..], &[number("a"), switch("b")]] {
            let (ends, _) = tried(inputs, most, rule);
            assert!(!ends.is_good(), "{}", text(&ends));
            assert_eq!(
                ends.failures(),
                "every end is ruled out by input rules, so none was built"
            );
            assert!(text(&ends).contains("nothing was built at the ends, so nothing is known"));
            assert_eq!(ends.together.builds, 0);
        }
    }
    // without any end there was nothing to rule out
    assert!(tried(&[], 40, rule).0.is_good());
}

/// Builds and rows without one are counted apart for any rules, and a rule keeps no failure from being told
#[test]
fn rules_and_builds_are_counted_apart() {
    let inputs: Vec<InputInfo> = ["a", "b", "c", "d", "e"].map(number).into();
    for seed in 0..200_u64 {
        let (failures, allowed) = (RefCell::new(0), RefCell::new(0));
        let mixed = |place: u64| (place ^ (place >> 7)).wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 58;
        let rule = |size: &dyn Fn(&str) -> i32| {
            let place = |names: &[&str], start: u64| {
                let all = names.iter();
                all.fold(start, |at, own| at * 3 + size(own) as u64 - 1)
            };
            let as_given = |names: &[&str]| names.iter().all(|own| size(own) == 2);
            for names in [&["a", "b"][..], &["b", "c", "d"]] {
                if !as_given(names) && mixed(place(names, seed + 1000)) < 16 {
                    return ruled_out("they go together", names);
                }
            }
            if inputs.iter().filter(|own| size(&own.name) != 2).count() > 1 {
                *allowed.borrow_mut() += 1;
            }
            if mixed(place(&["a", "b", "c", "d", "e"], seed)) < 4 {
                *failures.borrow_mut() += 1;
                return Outcome::Fails { has_finding: true };
            }
            Outcome::Holds
        };
        for most in [5, 40, 1000] {
            (*failures.borrow_mut(), *allowed.borrow_mut()) = (0, 0);
            let (ends, rows) = tried(&inputs, most, rule);
            assert_eq!(ends.is_good(), *failures.borrow() == 0, "{}", text(&ends));
            let own = &ends.together;
            assert_eq!(own.builds, *allowed.borrow(), "seed {seed}");
            let together = rows.iter().filter(|own| own.len() > 1).count();
            assert_eq!(own.builds + own.ruled_out, together);
            assert!(own.builds <= most);
            assert!(own.pairs_tried + own.pairs_ruled_out <= own.pairs);
        }
    }
}
