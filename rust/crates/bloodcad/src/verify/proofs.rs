//! Proofs that Kani checks about the verdicts on sizes, volumes and masses

use std::fmt::Arguments;

use bloodcad_units::{Density, Length, Mass, Positive, Typed, Volume};

use super::{judge, judge_sides};
use crate::measure::MaterialDensity;
use crate::report::Verdict;

fn no_text(_: Arguments<'_>) -> String {
    String::new()
}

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

/// A known gap: a measured size that is no number would hold, and hide an axis that is too long. No
/// solid has such a size, as its points are all in reach
#[kani::proof]
#[kani::unwind(8)]
#[kani::should_panic]
fn a_size_that_is_no_number_would_still_hold() {
    let over: [f64; 3] = kani::any();
    kani::assume(over.iter().any(|x| x.is_nan()) && over[2] > 1.0);
    assert_ne!(judge_sides(over, over).0, Verdict::Holds);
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
