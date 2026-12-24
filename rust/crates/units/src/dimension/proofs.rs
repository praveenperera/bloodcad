//! Proofs that Kani checks for every pair of dimensions that this crate can make

use super::{Dimension, TooManyPowers};

/// Every dimension that a caller can get hold of, as [`Dimension::times`] and the others keep the
/// powers in this range
fn any_dimension() -> Dimension {
    let powers: [i8; 5] = kani::any();
    let is_small = |p: i8| -Dimension::MOST_POWER <= p && p <= Dimension::MOST_POWER;
    kani::assume(powers.into_iter().all(is_small));
    let [length, mass, time, temperature, angle] = powers;
    Dimension::new(length, mass, time, temperature, angle)
}

/// Whether the result has exactly the wanted powers, or was refused because one is too large
fn is_exact(found: Result<Dimension, TooManyPowers>, wanted: [i32; 5]) -> bool {
    let most = i32::from(Dimension::MOST_POWER);
    let has_room = wanted.iter().all(|p| -most <= *p && *p <= most);
    match found {
        Ok(d) => has_room && d.powers().map(i32::from) == wanted,
        Err(TooManyPowers) => !has_room,
    }
}

#[kani::proof]
fn products_and_quotients_have_the_exact_powers_or_are_refused() {
    let (a, b) = (any_dimension(), any_dimension());
    let (x, y) = (a.powers().map(i32::from), b.powers().map(i32::from));
    let each =
        |with: fn(i32, i32) -> i32| -> [i32; 5] { std::array::from_fn(|i| with(x[i], y[i])) };
    assert!(is_exact(a.times(b), each(|p, q| p + q)));
    assert!(is_exact(a.over(b), each(|p, q| p - q)));
    kani::cover!(a.times(b).is_err());
    kani::cover!(a.times(b).is_ok() && a != Dimension::NONE && b != Dimension::NONE);
}

/// But for results of exactly -128, where the function panics today, see the next proof
#[kani::proof]
fn whole_powers_are_exact_or_refused() {
    let a = any_dimension();
    let exponent: i8 = kani::any();
    let wanted = a.powers().map(|p| i32::from(p) * i32::from(exponent));
    kani::assume(wanted.iter().all(|p| *p != -128));
    assert!(is_exact(a.power(exponent), wanted));
    kani::cover!(a.power(exponent).is_ok() && exponent == -4 && a != Dimension::NONE);
}

/// A known fault. This proof fails once it is repaired, and the exception above can go then
#[kani::proof]
#[kani::should_panic]
fn a_power_of_minus_128_still_panics() {
    let _ = Dimension::AREA.power(-64);
}

#[kani::proof]
fn a_root_squared_is_the_dimension_itself() {
    let a = any_dimension();
    match a.root() {
        Some(root) => assert_eq!(root.times(root), Ok(a)),
        None => assert!(a.powers().iter().any(|p| p % 2 != 0)),
    }
    kani::cover!(a.root().is_some() && a != Dimension::NONE);
}
