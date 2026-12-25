//! Proofs that Kani checks for every number

use super::{LEAST, rounded};

/// The whole number below 2^53 and the power of two that an `f64` from 0 up is
fn parts(value: f64) -> (u128, i32) {
    let bits = value.to_bits();
    let fraction = u128::from(bits & ((1 << 52) - 1));
    match (bits >> 52) as i32 {
        0 => (fraction, LEAST),
        own => (fraction | 1 << 52, LEAST + own - 1),
    }
}

/// Compares in whole numbers of 128 bits, with no step of `f64`
#[kani::proof]
fn a_whole_number_is_rounded_to_the_nearest() {
    let (whole, power): (u128, i32) = (kani::any(), kani::any());
    kani::assume(whole >> 63 != 0 && (LEAST - 127..=1100).contains(&power));
    let value = rounded(whole, power);
    assert!(value.is_sign_positive() && !value.is_nan());
    if value.is_infinite() {
        // from half a step above the largest number on, which has 53 ones and the power 971
        let shift = 970 - power;
        assert!(shift < 0 || whole >> shift >= (1 << 54) - 1);
        return;
    }
    let (kept, own) = parts(value);
    // how many bits of the whole number stand behind the last one of the value
    let behind = own - power;
    assert!((11..=128).contains(&behind));
    let half = 1_u128 << (behind - 1);
    // the whole number less the half of a step, which is no whole step below or above the value
    if kept == 0 {
        assert!(whole <= half);
    } else {
        // in steps of `half`, so that nothing needs more than 128 bits
        let (steps, rest) = (whole >> (behind - 1), whole & (half - 1));
        let twice = kept * 2;
        let is_below = steps + 1 == twice;
        assert!(is_below || steps == twice || (steps == twice + 1 && rest == 0));
        // a tie goes to the even one
        assert!(!(is_below && rest == 0 || steps == twice + 1) || kept % 2 == 0);
        // a step below a power of two is half as long
        if kept == 1 << 52 && own > LEAST && is_below {
            assert!(rest >= half / 2);
        }
    }
    kani::cover!(kept == 0);
    kani::cover!(kept == 1 << 52 && own > LEAST);
    kani::cover!(own == LEAST && kept > 0);
}
