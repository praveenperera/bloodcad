//! Proofs that Kani checks for every finite `f64` and every dimension within the limit

use super::{Quantity, QuantityError};
use crate::{Angle, Dimension, Length, Pressure, TooManyPowers};

fn any_quantity() -> Quantity {
    let powers: [i8; 5] = kani::any();
    let is_small = |power: i8| power.unsigned_abs() <= Dimension::MOST_POWER.unsigned_abs();
    kani::assume(powers.into_iter().all(is_small));
    let base = [
        Dimension::LENGTH,
        Dimension::MASS,
        Dimension::TIME,
        Dimension::TEMPERATURE,
        Dimension::ANGLE,
    ];
    let mut dimension = Dimension::NONE;
    for (one, power) in base.into_iter().zip(powers) {
        dimension = dimension.times(one.power(power).unwrap()).unwrap();
    }
    // Kani calls every step that gives a NaN a fault, though here it is refused right behind the step
    let value: f64 = kani::any();
    kani::assume(value.is_finite());
    Quantity::new(value, dimension)
}

/// Taken exactly where the dimensions are the same and the value is finite, with that value and that dimension
fn is_like(found: Result<Quantity, QuantityError>, a: Quantity, b: Quantity, value: f64) -> bool {
    match found {
        Ok(own) => {
            a.dimension == b.dimension
                && value.is_finite()
                && own.dimension == a.dimension
                && own.value.to_bits() == value.to_bits()
        }
        Err(QuantityError::Mismatch(told)) => {
            a.dimension != b.dimension && told.expected == a.dimension && told.found == b.dimension
        }
        Err(QuantityError::NotFinite) => a.dimension == b.dimension && !value.is_finite(),
        Err(QuantityError::TooManyPowers) => false,
    }
}

#[kani::proof]
fn a_sum_takes_like_quantities_and_no_others() {
    let (a, b) = (any_quantity(), any_quantity());
    assert!(is_like(a.plus(b), a, b, a.value + b.value));
    kani::cover!(a.plus(b).is_ok());
    kani::cover!(a.plus(b) == Err(QuantityError::NotFinite));
    kani::cover!(a.dimension != b.dimension);
}

#[kani::proof]
fn a_difference_takes_like_quantities_and_no_others() {
    let (a, b) = (any_quantity(), any_quantity());
    assert!(is_like(a.minus(b), a, b, a.value - b.value));
    kani::cover!(a.minus(b).is_ok());
    kani::cover!(a.dimension != b.dimension);
}

#[kani::proof]
fn only_like_quantities_have_an_order() {
    let (a, b) = (any_quantity(), any_quantity());
    match a.compare(b) {
        Ok(order) => {
            assert!(a.dimension == b.dimension);
            assert_eq!(order, a.value.partial_cmp(&b.value));
        }
        Err(told) => {
            assert!(a.dimension != b.dimension);
            assert!(told.expected == a.dimension && told.found == b.dimension);
        }
    }
    kani::cover!(a.compare(b).is_ok());
}

/// With three pairs of values, as the solver takes too long for a product of any two. The dimensions are any
#[kani::proof]
fn a_product_and_a_quotient_carry_their_dimension() {
    let (mut a, mut b) = (any_quantity(), any_quantity());
    let product = a.dimension.times(b.dimension);
    let quotient = a.dimension.over(b.dimension);
    for (x, y, times, over) in [
        (6.0, 1.5, Some(9.0), Some(4.0)),
        (f64::MAX, -0.5, Some(f64::MAX / -2.0), None),
        (-3.0, 0.0, Some(-0.0), None),
    ] {
        (a.value, b.value) = (x, y);
        assert!(is_of(a.times(b), product, times));
        assert!(is_of(a.over(b), quotient, over));
    }
    kani::cover!(product.is_ok() && a.dimension != b.dimension);
    kani::cover!(product.is_err() && quotient.is_ok());
}

/// The value with its dimension. A power past the limit is told first, and then a value that is not finite
fn is_of(
    found: Result<Quantity, QuantityError>,
    dimension: Result<Dimension, TooManyPowers>,
    value: Option<f64>,
) -> bool {
    match (dimension, value) {
        (Err(_), _) => found == Err(QuantityError::TooManyPowers),
        (Ok(_), None) => found == Err(QuantityError::NotFinite),
        (Ok(dimension), Some(value)) => found == Ok(Quantity::new(value, dimension)),
    }
}

#[kani::proof]
fn a_quantity_becomes_only_the_type_that_it_is() {
    let a = any_quantity();
    let bits = |found: Option<f64>| found.map(f64::to_bits);
    let own = Some(a.value);
    let when = |dimension: Dimension| bits(own.filter(|_| a.dimension == dimension));
    assert_eq!(
        bits(a.typed::<Length>().ok().map(crate::Typed::stored)),
        when(Dimension::LENGTH)
    );
    assert_eq!(
        bits(a.typed::<Angle>().ok().map(crate::Typed::stored)),
        when(Dimension::ANGLE)
    );
    assert_eq!(
        bits(a.typed::<Pressure>().ok().map(crate::Typed::stored)),
        when(Dimension::PRESSURE)
    );
    kani::cover!(a.typed::<Pressure>().is_ok());
}
