//! Proofs that Kani checks for every float, about the numbers that the proofs in Lean start from
//!
//! `rust/proofs/lean` takes for granted that a number of a corner is zero or has a size between
//! 2^-305 and 2^20, and is otherwise the number that was given

use crate::exact::{MOST, MOST_AT, Nudged, settled};
use crate::vector::{ORIGIN, V3, v3};

/// Whether a number has a size of 2^-305 or more, told from its bits
///
/// The proofs in Lean have the limit as a power of two. So it is not taken from the code here
fn counts(x: f64) -> bool {
    x.to_bits() >> 52 & 0x7ff >= 1023 - 305
}

fn any_place(most: f64) -> V3 {
    let p = v3(kani::any(), kani::any(), kani::any());
    kani::assume(p.x.abs() <= most && p.y.abs() <= most && p.z.abs() <= most);
    p
}

fn is_settled(given: V3, taken: V3) -> bool {
    let is_own = |(x, y): (f64, f64)| {
        y == if counts(x) { x } else { 0.0 } && y.is_sign_negative() == x.is_sign_negative()
    };
    is_own((given.x, taken.x)) && is_own((given.y, taken.y)) && is_own((given.z, taken.z))
}

/// Everything else stays as it is, to the last bit
#[kani::proof]
fn only_what_is_too_small_to_count_turns_into_zero() {
    let given = any_place(f64::INFINITY);
    assert!(is_settled(given, settled(given)));
    kani::cover!(given.x != 0.0 && settled(given).x == 0.0);
}

/// No corner within the reach of a solid is refused, however long its push is up to 2^20, as an assertion inside would fail the proof
#[kani::proof]
fn a_corner_has_only_numbers_that_the_proofs_allow() {
    let (at, push) = (any_place(MOST_AT), any_place(MOST));
    let moves: bool = kani::any();
    let made = if moves {
        Nudged::moving(at, push)
    } else {
        Nudged::still(at)
    };
    let push = if moves { push } else { ORIGIN };
    assert!(is_settled(at, made.at) && is_settled(push, made.push));
    assert!(made.moves == moves);
    // the proofs in Lean go up to 2^20
    for p in [made.at, made.push] {
        assert!(p.x.abs() <= 1_048_576.0 && p.y.abs() <= 1_048_576.0 && p.z.abs() <= 1_048_576.0);
    }
    kani::cover!(moves && made.push.x != push.x);
}
