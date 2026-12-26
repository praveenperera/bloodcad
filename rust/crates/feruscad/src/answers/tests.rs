use crate::report::{Basis, Evidence};
use feruscad_units::{Length, Quantity};

use super::*;
use crate::name::Name;
use crate::point::Point3;
use crate::report::Subject;

fn mm(count: f64) -> Quantity {
    Length::mm(count).into()
}

/// A gap between two bodies of a part, which should be 0.2 mm wide
fn gap(verdict: Verdict, wide: f64, text: &str) -> Answer {
    Answer {
        parts: vec![Name::new("chain").unwrap()],
        measured: Some(mm(wide)),
        limits: Some(Limits::AtLeast(mm(0.2))),
        place: Some(Point3::new(Length::mm(wide), Length::ZERO, Length::ZERO)),
        ..Answer::new(Subject::BodyGap, verdict, text.into())
    }
}

#[test]
fn what_is_found_about_one_question_is_one_answer_that_tells_all_of_it() {
    let warned = Answer {
        assumptions: vec!["the nozzle is new".into()],
        ..Answer::warning(
            Subject::BodyGap,
            Verdict::Holds(Basis::Bounded),
            "wide between c and d at (0.3, 0, 0)".into(),
        )
    };
    let warned = Answer {
        text: warned.text,
        is_warning: true,
        assumptions: warned.assumptions,
        ..gap(Verdict::Holds(Basis::Bounded), 0.3, "")
    };
    let unclear = Answer {
        measured: None,
        limits: None,
        place: None,
        ..gap(Verdict::NotClear, 0.0, "nobody measured d and e")
    };
    let lid = Answer {
        parts: vec![Name::new("lid").unwrap()],
        ..gap(Verdict::Holds(Basis::Bounded), 0.5, "between its bodies")
    };
    let found = Answers::gather([
        gap(Verdict::Holds(Basis::Bounded), 0.7, "between nothing"),
        warned,
        gap(Verdict::Fails(Basis::Bounded), 0.15, "between a and b."),
        lid.clone(),
        unclear,
        gap(Verdict::Fails(Basis::Bounded), 0.05, "between b and c"),
    ]);
    let ids: Vec<String> = found.iter().map(Answer::id).collect();
    assert_eq!(ids, ["body-gap:chain", "body-gap:lid"]);
    assert_eq!(found[1], lid);
    let chain = &found[0];
    assert_eq!(
        (chain.verdict, chain.measured, chain.is_warning),
        (Verdict::Fails(Basis::Bounded), Some(mm(0.05)), true)
    );
    assert_eq!(chain.place.unwrap().x, Length::mm(0.05));
    assert_eq!(
        chain.text,
        "between b and c. Also, 0.15mm between a and b, at (0.15, 0, 0). Also, nobody measured d and e. Also, 0.3mm warning: wide between c and d at (0.3, 0, 0)"
    );
    assert_eq!(chain.assumptions, ["the nozzle is new"]);
}

#[test]
fn a_warning_beside_what_holds_is_the_answer() {
    let holds = gap(Verdict::Holds(Basis::Bounded), 0.21, "between a and b");
    let warned = Answer {
        is_warning: true,
        ..gap(Verdict::Holds(Basis::Bounded), 0.4, "between b and c")
    };
    let found = Answers::gather([holds, warned.clone()]);
    assert_eq!(found[..], [warned]);
}

#[test]
fn a_skipped_check_keeps_a_combined_answer_from_holding() {
    let proof = gap(Verdict::Holds(Basis::Proof), 0.3, "the first gap holds");
    let skipped = Answer {
        parts: proof.parts.clone(),
        ..Answer::new(
            Subject::BodyGap,
            Verdict::Skipped,
            "the second gap was skipped".into(),
        )
    };
    assert!(proof.is_proven());
    for checks in [
        [proof.clone(), skipped.clone()],
        [skipped.clone(), proof.clone()],
    ] {
        let all = Answers::gather(checks);
        assert_eq!(&all[..], std::slice::from_ref(&skipped));
        assert!(!all[0].is_proven());
        assert!(!all[0].holds_with(Evidence::Proof));
    }

    let failure = gap(Verdict::Fails(Basis::Bounded), 0.1, "the first gap fails");
    let all = Answers::gather([proof, skipped, failure]);
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].verdict, Verdict::Fails(Basis::Bounded));
    assert!(all[0].text.contains("the second gap was skipped"));
}

#[test]
fn a_combined_hold_uses_the_weakest_basis() {
    let proof = gap(
        Verdict::Holds(Basis::Proof),
        0.3,
        "proved at the closest place",
    );
    let sampled = gap(
        Verdict::Holds(Basis::Sampled),
        0.4,
        "looked at a few other places",
    );
    assert!(proof.is_proven());
    for checks in [
        [proof.clone(), sampled.clone()],
        [sampled.clone(), proof.clone()],
    ] {
        let all = Answers::gather(checks);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].evidence(), Evidence::Sampled);
        assert!(all[0].holds_with(Evidence::Sampled));
        assert!(!all[0].holds_with(Evidence::Bounded));
        assert!(!all[0].is_proven());
    }
}
