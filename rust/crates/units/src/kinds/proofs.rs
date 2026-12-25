//! Proofs that Kani checks for every `f64`

use super::{Angle, Length, Typed};

fn any_length() -> Length {
    Length::from_stored(kani::any())
}

#[kani::proof]
fn the_smaller_and_the_larger_one_are_one_of_both() {
    let (a, b) = (any_length(), any_length());
    let (small, large) = (a.min(b), a.max(b));
    let (x, y) = (a.stored(), b.stored());
    if !x.is_nan() && !y.is_nan() {
        assert!(small <= a && small <= b && (small == a || small == b));
        assert!(large >= a && large >= b && (large == a || large == b));
    } else if x.is_nan() && y.is_nan() {
        assert!(small.stored().is_nan() && large.stored().is_nan());
    } else {
        let left = if x.is_nan() { b } else { a };
        assert!(small == left && large == left);
    }
    kani::cover!(x.is_nan() && !y.is_nan());
    kani::cover!(small == b && a != b);
}

#[kani::proof]
fn a_sign_changes_nothing_else() {
    let a = any_length();
    kani::assume(!a.stored().is_nan());
    assert!(a.abs() >= Length::ZERO && (a.abs() == a || a.abs() == -a));
    assert_eq!((-a).stored().to_bits(), a.stored().to_bits() ^ (1 << 63));
    kani::cover!(a.abs() != a);
}

#[kani::proof]
fn sums_are_those_of_the_stored_numbers() {
    let (a, b) = (any_length(), any_length());
    let (x, y) = (a.stored(), b.stored());
    kani::assume(x.is_finite() && y.is_finite());
    assert_eq!((a + b).stored().to_bits(), (x + y).to_bits());
    let mut more = a;
    more += b;
    assert_eq!(more, a + b);
    kani::cover!(!(a + b).is_finite());
}

#[kani::proof]
fn differences_are_those_of_the_stored_numbers() {
    let (a, b) = (any_length(), any_length());
    let (x, y) = (a.stored(), b.stored());
    kani::assume(x.is_finite() && y.is_finite());
    assert_eq!((a - b).stored().to_bits(), (x - y).to_bits());
    let mut less = a;
    less -= b;
    assert_eq!(less, a - b);
    kani::cover!(!(a - b).is_finite());
}

/// Units whose size is 1 give back every value bit by bit
#[kani::proof]
fn the_stored_units_change_nothing() {
    let x: f64 = kani::any();
    kani::assume(!x.is_nan());
    assert_eq!(Length::mm(x).stored().to_bits(), x.to_bits());
    assert_eq!(Length::mm(x).in_mm().to_bits(), x.to_bits());
    assert_eq!(Angle::degrees(x).stored().to_bits(), x.to_bits());
    assert_eq!(Angle::degrees(x).in_degrees().to_bits(), x.to_bits());
}
