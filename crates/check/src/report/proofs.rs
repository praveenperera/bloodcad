//! Proofs that Kani checks about what a report means

use super::{Answer, InsideOut, Pairs, Report, Unchecked, Verdict};
use crate::point::{Bounds, Point};

fn any_answer<F>(found: F) -> Answer<F> {
    match kani::any::<u8>() {
        0 => Answer::Passed,
        1 => Answer::Found(found),
        2 => Answer::NotChecked(Unchecked::Open),
        3 => Answer::NotChecked(Unchecked::TooMuchContact),
        _ => Answer::NotChecked(Unchecked::Sides),
    }
}

/// Only a surface that passed every question is clean, and one with a fault is told as faulty
/// also when something else was not looked at
#[kani::proof]
#[kani::unwind(9)]
fn a_surface_is_clean_only_when_every_question_passed() {
    let pairs = Pairs {
        count: 1,
        at: Point::ORIGIN,
    };
    let report = Report {
        triangles: kani::any(),
        bounds: Bounds::NOTHING,
        edges: any_answer(1),
        flat: any_answer(1),
        crossing: any_answer(pairs),
        folded: any_answer(1),
        skins: any_answer(pairs),
        inside_out: any_answer(InsideOut::Whole),
        shared: any_answer(Point::ORIGIN),
        parts: kani::any(),
        pieces: kani::any(),
        hollows: kani::any(),
        euler: kani::any(),
        sum: 0.0,
    };
    let numbers = [&report.edges, &report.flat, &report.folded];
    let places = [&report.crossing, &report.skins];
    let all_passed = numbers.iter().all(|a| a.has_passed())
        && places.iter().all(|a| a.has_passed())
        && report.inside_out.has_passed()
        && report.shared.has_passed();
    let any_found = numbers.iter().any(|a| a.found().is_some())
        || places.iter().any(|a| a.found().is_some())
        || report.inside_out.found().is_some()
        || report.shared.found().is_some();
    let verdict = report.verdict();
    assert_eq!(matches!(verdict, Verdict::Clean(_)), all_passed);
    assert_eq!(matches!(verdict, Verdict::Faulty(_)), any_found);
    kani::cover!(matches!(verdict, Verdict::Clean(_)));
    kani::cover!(matches!(verdict, Verdict::NotChecked(_)));
}
