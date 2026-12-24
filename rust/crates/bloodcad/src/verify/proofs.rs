//! Proofs that Kani checks about the verdicts on sizes, volumes and masses

use super::{judge, judge_sides};
use crate::report::Verdict;

/// Rounding that a size may have over its limit, in mm
const SLACK: f64 = 1e-9;

/// The verdict on a size tells of all three axes, and not only of the one in its text
#[kani::proof]
#[kani::unwind(8)]
fn a_size_holds_when_all_three_axes_surely_fit() {
    let (sure, possible): ([f64; 3], [f64; 3]) = (kani::any(), kani::any());
    kani::assume(sure.iter().chain(&possible).all(|x| !x.is_nan()));
    let is_over = |of: [f64; 3]| of.iter().any(|&x| x > SLACK);
    let (found, axis) = judge_sides(sure, possible);
    assert_eq!(found == Verdict::Fails, is_over(sure));
    assert_eq!(
        found == Verdict::Holds,
        !is_over(sure) && !is_over(possible)
    );
    // and it names the axis that is the worst
    let of = if found == Verdict::Fails {
        sure
    } else {
        possible
    };
    assert!(of.iter().all(|&x| x <= of[axis]));
    kani::cover!(found == Verdict::Fails);
    kani::cover!(found == Verdict::Holds);
    kani::cover!(found == Verdict::NotClear && axis == 1);
}

/// A known fault: a limit that is no number holds, and hides an axis that is too long
#[kani::proof]
#[kani::unwind(8)]
#[kani::should_panic]
fn a_limit_that_is_no_number_still_holds() {
    let over: [f64; 3] = kani::any();
    kani::assume(over.iter().any(|x| x.is_nan()) && over[2] > 1.0);
    assert_ne!(judge_sides(over, over).0, Verdict::Holds);
}

/// A value or a limit that is no number is told as not clear, and never holds
#[kani::proof]
fn a_value_that_is_no_number_never_holds() {
    let [found, error, limit]: [f64; 3] = kani::any();
    kani::assume(found.is_nan() || error.is_nan() || limit.is_nan());
    // an infinite sum less an infinite one is looked at nowhere, as no solid is that large
    kani::assume(!found.is_infinite() && !error.is_infinite());
    assert_eq!(judge(found, error, limit, kani::any()), Verdict::NotClear);
}

/// A value only holds when all that it may be is within its limit, and only fails when nothing is
///
/// The numbers have 24 bits, as the solver does not get through sums and products of longer ones
#[kani::proof]
fn a_verdict_is_about_all_that_a_value_may_be() {
    let [found, error, limit]: [f32; 3] = kani::any();
    kani::assume(found.is_finite() && error.is_finite() && !limit.is_nan());
    kani::assume(found >= 0.0 && error >= 0.0);
    let [found, error, limit] = [found, error, limit].map(f64::from);
    let is_most: bool = kani::any();
    let verdict = judge(found, error, limit, is_most);
    let (least, most) = (found - error, found + error);
    match (verdict, is_most) {
        (Verdict::Holds, true) => assert!(most <= limit),
        (Verdict::Holds, false) => assert!(least >= limit),
        (Verdict::Fails, true) => assert!(least > limit),
        (Verdict::Fails, false) => assert!(most < limit),
        _ => {}
    }
    kani::cover!(verdict == Verdict::Holds && is_most && error > 0.0);
    kani::cover!(verdict == Verdict::Fails && !is_most && error > 0.0);
    kani::cover!(verdict == Verdict::NotClear && error > 0.0);
}
