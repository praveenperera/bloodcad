//! Proofs that Kani checks about signs, sums without rounding and the order of corners along x

mod settled;

use super::{Nudged, Sign, is_before, two_sum};
use crate::vector::v3;

/// A corner of either solid, where each that moves has a push of its own. The order never looks at its
/// y and z
fn any_corner() -> Nudged {
    let (x, push): (f64, f64) = (kani::any(), kani::any());
    kani::assume(x.is_finite() && push.is_finite());
    let moves: bool = kani::any();
    Nudged {
        at: v3(x, 0.0, 0.0),
        push: v3(if moves { push } else { 0.0 }, 0.0, 0.0),
        moves,
    }
}

/// The nudge puts all corners in one order, so no two steps of a Boolean take a pair of corners
/// different ways round
#[kani::proof]
fn corners_have_one_order_along_x() {
    let [a, b, c] = [(); 3].map(|()| any_corner());
    assert!(!is_before(a, a));
    assert!(!(is_before(a, b) && is_before(b, a)));
    assert!(!(is_before(a, b) && is_before(b, c)) || is_before(a, c));
    // corners of two solids never tie, however they lie, and two of one solid only where they agree
    if a.moves != b.moves || a.push.x != b.push.x || a.at.x != b.at.x {
        assert!(is_before(a, b) || is_before(b, a));
    }
    kani::cover!(a.at.x == b.at.x && a.moves != b.moves && a.push.x == b.push.x);
    kani::cover!(a.at.x == b.at.x && a.moves && b.moves && is_before(a, b));
    kani::cover!(is_before(a, b) && is_before(b, c));
}

fn any_sign() -> Sign {
    match kani::any::<u8>() {
        0 => Sign::Minus,
        1 => Sign::Zero,
        _ => Sign::Plus,
    }
}

/// The first answer that is not zero counts, and nobody asks further
#[kani::proof]
fn signs_keep_their_first_answer() {
    let (first, second) = (any_sign(), any_sign());
    let mut is_asked = false;
    let found = first.or(|| {
        is_asked = true;
        second
    });
    assert_eq!(is_asked, first == Sign::Zero);
    assert_eq!(found, if is_asked { second } else { first });
    kani::cover!(is_asked && found == Sign::Minus);
}

/// A whole number of `BITS` bits with a sign, `up` places higher, which a float holds exactly
fn any_whole<const BITS: u32>(up: u32) -> i64 {
    let small: i64 = kani::any();
    kani::assume(-(1i64 << BITS) < small && small < 1i64 << BITS);
    small << up
}

/// What rounding took from a sum is given back. The sum has up to 62 bits, and a float holds 53
#[kani::proof]
fn a_sum_and_its_rest_are_exact() {
    let (m, n) = (any_whole::<24>(0), any_whole::<24>(38));
    let (x, y) = two_sum(m as f64, n as f64);
    assert_eq!(x as i64 + y as i64, m + n);
    kani::cover!(y != 0.0);
}
