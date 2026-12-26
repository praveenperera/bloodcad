//! Proofs that Kani checks for every `f64`

use super::Positive;
use crate::{Clearance, Length, Typed};

#[kani::proof]
fn only_finite_values_above_zero_are_positive() {
    let x: f64 = kani::any();
    let is_good = x > 0.0 && x < f64::INFINITY;
    let found = Positive::new(Length::from_stored(x));
    assert_eq!(found.is_ok(), is_good);
    let gap = Clearance::new(Length::from_stored(x));
    assert_eq!(gap.is_ok(), is_good);
    if let (Ok(found), Ok(gap)) = (found, gap) {
        assert_eq!(found.get().stored().to_bits(), x.to_bits());
        assert_eq!(gap.gap().stored().to_bits(), x.to_bits());
    }
    kani::cover!(is_good);
    kani::cover!(x.is_nan());
}
