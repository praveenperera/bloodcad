//! Proofs that Kani checks about numbers with 32 bits

use super::joined::bits;
use super::round32;

/// A number is rounded once: the second time changes nothing, and equal numbers have equal bits
#[kani::proof]
fn a_rounded_number_stays_as_it_is() {
    let (x, y): (f64, f64) = (kani::any(), kani::any());
    kani::assume(!x.is_nan() && !y.is_nan());
    let (a, b) = (round32(x), round32(y));
    assert_eq!(round32(f64::from(a)).to_bits(), a.to_bits());
    assert_eq!(a.to_bits() == b.to_bits(), a == b);
    // and rounding never turns two numbers around
    assert!(!(x <= y) || a <= b);
    kani::cover!(f64::from(a) != x && a == b && x != y);
    kani::cover!(x == 0.0 && x.is_sign_negative());
}

/// Points become one by the bits of their rounded coordinates, so those must tell whether they are
/// equal
#[kani::proof]
fn equal_bits_mean_the_same_place() {
    let (x, y): (f64, f64) = (kani::any(), kani::any());
    kani::assume(!x.is_nan() && !y.is_nan());
    let (a, b) = (f64::from(round32(x)), f64::from(round32(y)));
    assert_eq!(bits(a) == bits(b), a == b);
    kani::cover!(a == b && x != y);
    kani::cover!(a != b);
}
