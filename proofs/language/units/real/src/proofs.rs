//! Proofs that Kani checks for every number

use crate::real::{Real, lifted};
use crate::source::Span;

/// The most that a whole number of a model holds, as `lexer.rs` has it
const MOST_INT: i64 = 1 << 53;

/// Whether a number of a model is this one, where both zeros are the one without a sign
fn is_same(own: Real, x: f64) -> bool {
    own.get().to_bits() == if x == 0.0 { 0 } else { x.to_bits() }
}

/// Whether it is any number but a zero with a sign
fn is_sound(own: Real) -> bool {
    own.get().is_finite() && own.get().to_bits() != (-0.0_f64).to_bits()
}

/// The tests of the language say what an error looks like. Its texts only cost the solver time
#[kani::proof]
fn a_step_gives_a_finite_number_or_ends_the_run() {
    let x: f64 = kani::any();
    let span = Span { start: 0, end: 0 };
    match Real::new(x, span) {
        Ok(own) => {
            assert!(x.is_finite() && is_same(own, x));
        }
        Err(stop) => {
            assert!(!x.is_finite());
            // dropping the texts of the error is no part of the claim
            std::mem::forget(stop);
        }
    }
    kani::cover!(x.is_finite());
    kani::cover!(x.is_nan());
}

#[kani::proof]
fn a_written_number_is_finite() {
    let x: f64 = kani::any();
    let found = Real::finite(x);
    assert_eq!(found.is_some(), x.is_finite());
    if let Some(own) = found {
        assert!(is_same(own, x));
        assert!(is_sound(own) && is_sound(-own) && is_sound(own.abs()) && is_sound(-own.abs()));
        assert!((-own).get() == -x && own.abs().get() >= 0.0);
        assert!(own.abs() == own || own.abs() == -own);
    }
    kani::cover!(found.is_some());
}

#[kani::proof]
fn a_whole_number_of_a_model_stays_exact_as_a_fraction() {
    let (a, b): (i64, i64) = (kani::any(), kani::any());
    kani::assume(a.unsigned_abs() <= MOST_INT.unsigned_abs());
    kani::assume(b.unsigned_abs() <= MOST_INT.unsigned_abs());
    let (x, y) = (Real::from(a), Real::from(b));
    assert_eq!(x.get() as i64, a);
    assert!(is_sound(x));
    // so two of them are alike as fractions only where they are alike
    assert_eq!(x == y, a == b);
    assert_eq!(x < y, a < b);
    kani::cover!(a == MOST_INT && b == -MOST_INT);
}

/// What `%` of two finite numbers gives is taken for granted: it is exact, smaller than the second one, and not a number only
/// where that is 0. `Real::remainder` adds only this step and `Real::new` to it
#[kani::proof]
fn a_rest_is_at_least_zero_and_below_the_size() {
    let (rest, size): (f64, f64) = (kani::any(), kani::any());
    kani::assume(size.is_finite() && rest.abs() < size);
    let found = Real::finite(lifted(rest, size)).unwrap();
    assert!(found.get() >= 0.0 && found.get() < size && is_sound(found));
    assert!(rest < 0.0 || found.get() == rest);
    kani::cover!(rest < 0.0 && found.get() > 0.0);
    kani::cover!(rest < 0.0 && found.get() == 0.0);
}

/// Nothing is left of a step of size 0, so the run ends
#[kani::proof]
fn a_rest_of_no_size_ends_the_run() {
    let size: f64 = kani::any();
    kani::assume(size == 0.0);
    assert!(Real::finite(lifted(f64::NAN, size.abs())).is_none());
}
