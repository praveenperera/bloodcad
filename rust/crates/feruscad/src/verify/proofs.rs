//! Proofs that Kani checks about the verdicts on sizes, volumes and masses

use crate::report::Basis;

use std::fmt::Arguments;

use feruscad_units::{Density, Length, Mass, Positive, Typed, Volume};

use super::{judge, judge_sides};
use crate::measure::MaterialDensity;
use crate::report::Verdict;

fn no_text(_: Arguments<'_>) -> String {
    String::new()
}

/// Rounding that a size may have over its limit, in mm
const SLACK: f64 = 1e-9;

/// The verdict on a size tells of all three axes, and not only of the one in its text. It is clear
/// only when all of them are numbers
#[kani::proof]
#[kani::unwind(8)]
fn a_size_holds_when_all_three_axes_surely_fit() {
    let (sure, possible): ([f64; 3], [f64; 3]) = (kani::any(), kani::any());
    let is_over = |of: [f64; 3]| of.iter().any(|&x| x > SLACK);
    let (found, axis) = judge_sides(sure, possible);
    if sure.iter().chain(&possible).any(|x| x.is_nan()) {
        assert_eq!(found, Verdict::NotClear);
        assert!(sure[axis].is_nan() || possible[axis].is_nan());
        kani::cover!(sure[0] > 1.0 && axis == 2);
        return;
    }
    assert_eq!(found == Verdict::Fails(Basis::Bounded), is_over(sure));
    assert_eq!(
        found == Verdict::Holds(Basis::Bounded),
        !is_over(sure) && !is_over(possible)
    );
    // and it names the axis that is the worst
    let of = if found == Verdict::Fails(Basis::Bounded) {
        sure
    } else {
        possible
    };
    assert!(of.iter().all(|&x| x <= of[axis]));
    kani::cover!(found == Verdict::Fails(Basis::Bounded));
    kani::cover!(found == Verdict::Holds(Basis::Bounded));
    kani::cover!(found == Verdict::NotClear && axis == 1);
}

/// What a requirement takes as a limit or as a density is finite and above zero, so neither can turn
/// a verdict around
#[kani::proof]
#[kani::unwind(8)]
#[kani::stub(std::fmt::format, no_text)]
fn limits_and_densities_are_finite_and_above_zero() {
    let x: f64 = kani::any();
    let is_good = x > 0.0 && x.is_finite();
    assert_eq!(Positive::new(Volume::from_stored(x)).is_ok(), is_good);
    assert_eq!(Positive::new(Mass::from_stored(x)).is_ok(), is_good);
    assert_eq!(Positive::new(Length::from_stored(x)).is_ok(), is_good);
    let density = MaterialDensity::new(String::new(), Density::from_stored(x));
    let is_taken = density.is_ok();
    match density {
        Ok(density) => assert!(is_good && density.get().stored() == x),
        // freeing the texts of a fault is too much for the solver, and says nothing about the density
        Err(fault) => std::mem::forget(fault),
    }
    kani::cover!(is_taken);
    kani::cover!(!is_taken && x.is_nan());
    kani::cover!(!is_taken && x < 0.0);
}

/// A mass comes from a volume and a density that was taken, so it is a number and not below zero, as
/// the next proofs ask of a value
#[kani::proof]
#[kani::unwind(8)]
#[kani::stub(std::fmt::format, no_text)]
fn a_mass_is_never_below_zero() {
    let (volume, density): (f64, f64) = (kani::any(), kani::any());
    kani::assume(volume >= 0.0 && volume.is_finite());
    match MaterialDensity::new(String::new(), Density::from_stored(density)) {
        Ok(density) => {
            let mass = Volume::from_stored(volume) * density.get();
            assert!(mass.in_grams() >= 0.0);
            kani::cover!(mass.in_grams() > 0.0);
        }
        Err(fault) => std::mem::forget(fault),
    }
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
/// The numbers have 24 bits, as the solver does not get through sums and products of longer ones.
/// All that it may be is taken as `f64` rounds it here, so this looks at the comparisons. The next
/// proof takes sums that are exact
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
        (Verdict::Holds(_), true) => assert!(most <= limit),
        (Verdict::Holds(_), false) => assert!(least >= limit),
        (Verdict::Fails(_), true) => assert!(least > limit),
        (Verdict::Fails(_), false) => assert!(most < limit),
        _ => {}
    }
    kani::cover!(verdict == Verdict::Holds(Basis::Bounded) && is_most && error > 0.0);
    kani::cover!(verdict == Verdict::Fails(Basis::Bounded) && !is_most && error > 0.0);
    kani::cover!(verdict == Verdict::NotClear && error > 0.0);
}

/// The verdict is the one of whole numbers, which nothing rounds: it holds when all that the value may
/// be is within the limit, fails when nothing is, and is not clear in between. They have 16 bits, as
/// longer ones are too much for the solver
#[kani::proof]
#[kani::solver(kissat)]
fn a_verdict_on_whole_numbers_is_the_exact_one() {
    let [found, error, limit]: [u16; 3] = kani::any();
    let is_most: bool = kani::any();
    let verdict = judge(found.into(), error.into(), limit.into(), is_most);
    let [found, error, limit] = [found, error, limit].map(i64::from);
    // how far the closest and the farthest that it may be are over the limit, or below the least
    let over = if is_most {
        found - limit
    } else {
        limit - found
    };
    let wanted = if over + error <= 0 {
        Verdict::Holds(Basis::Bounded)
    } else if over - error > 0 {
        Verdict::Fails(Basis::Bounded)
    } else {
        Verdict::NotClear
    };
    assert_eq!(verdict, wanted);
    kani::cover!(over + error == 0 && error > 0);
    kani::cover!(over == error && error > 0);
    kani::cover!(verdict == Verdict::Fails(Basis::Bounded) && !is_most && error > 0);
}
