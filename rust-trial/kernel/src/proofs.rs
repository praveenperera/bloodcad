//! What Kani tries every input of. `cargo kani -p kernel --harness NAME`
//!
//! Whole numbers stand for floats here: a sum or product of them can be worked out again in `i128`, without rounding

use crate::exact::{Expansion, Nudged, is_before, side_of_line, two_product, two_sum};
use crate::faces::{FaceNumber, Faces};
use crate::math::{ORIGIN, V3, v3};
use crate::solid::{Solid, after};

/// Any float that is a whole number below `2^bits`
fn whole(bits: u32) -> f64 {
    let x: f64 = kani::any();
    kani::assume(x.abs() < (1u128 << bits) as f64);
    kani::assume(x as i128 as f64 == x);
    x
}

/// Any whole number of at most `bits` bits, which is a smaller set than `whole` from 53 bits on
fn small(bits: u32) -> f64 {
    let x: i64 = kani::any();
    kani::assume(x > -(1i64 << bits) && x < 1i64 << bits);
    x as f64
}

fn sum_is_exact(bits: u32) {
    let (a, b) = (whole(bits), whole(bits));
    let (x, y) = two_sum(a, b);
    assert!(x as i128 + y as i128 == a as i128 + b as i128);
    assert!(x == a + b);
}

#[kani::proof]
fn two_sum_loses_nothing_up_to_2_60() {
    sum_is_exact(60);
}

#[kani::proof]
fn two_sum_loses_nothing_up_to_2_100() {
    sum_is_exact(100);
}

fn product_is_exact(bits: u32) {
    let (a, b) = (small(bits), small(bits));
    let (x, y) = two_product(a, b);
    assert!(x as i128 + y as i128 == (a as i128) * (b as i128));
}

#[kani::proof]
fn two_product_loses_nothing_up_to_2_8() {
    product_is_exact(8);
}

#[kani::proof]
fn two_product_loses_nothing_up_to_2_30() {
    product_is_exact(30);
}

fn sign_of_three_is_right(bits: u32) {
    let (a, b, c) = (whole(bits), whole(bits), whole(bits));
    let mut sum = Expansion::between(a, b);
    sum.plus_float(c);
    let exact = a as i128 - b as i128 + c as i128;
    assert!(i128::from(sum.sign()) == exact.signum());
}

#[kani::proof]
#[kani::unwind(4)]
fn the_sign_of_three_numbers_is_right_up_to_2_60() {
    sign_of_three_is_right(60);
}

fn still(at: V3) -> Nudged {
    Nudged { at, push: ORIGIN, first: false }
}

fn line_is_right(bits: u32) {
    let (a, b, p) =
        (v3(small(bits), small(bits), 0.0), v3(small(bits), small(bits), 0.0), v3(small(bits), small(bits), 0.0));
    let n = |x: f64| x as i128;
    let exact = (n(b.x) - n(a.x)) * (n(p.y) - n(a.y)) - (n(b.y) - n(a.y)) * (n(p.x) - n(a.x));
    kani::assume(exact != 0);
    assert!(i128::from(side_of_line(&still(a), &still(b), &still(p))) == exact.signum());
}

#[kani::proof]
#[kani::unwind(10)]
fn the_side_of_a_line_is_right_up_to_2_4() {
    line_is_right(4);
}

fn any_nudged() -> Nudged {
    let x = |_| {
        let x: f64 = kani::any();
        kani::assume(x.is_finite());
        x
    };
    Nudged { at: v3(x(0), 0.0, 0.0), push: v3(x(1), 0.0, 0.0), first: kani::any() }
}

/// Any finite numbers, not only whole ones
#[kani::proof]
fn what_comes_before_is_an_order() {
    let (a, b, c) = (any_nudged(), any_nudged(), any_nudged());
    assert!(!(is_before(&a, &b) && is_before(&b, &a)));
    assert!(!is_before(&a, &a));
    if is_before(&a, &b) && is_before(&b, &c) {
        assert!(is_before(&a, &c));
    }
}

/// For any way to pair the sides of `TRIANGLES` triangles, two corners get one point just when they are in one fan
fn fans_get_points_of_their_own<const TRIANGLES: usize, const SIDES: usize>() {
    let pair: [usize; SIDES] = kani::any();
    for h in 0..SIDES {
        kani::assume(pair[h] < SIDES && pair[h] != h);
    }
    for h in 0..SIDES {
        kani::assume(pair[pair[h]] == h);
    }
    let points: Vec<V3> = (0..SIDES).map(|h| v3(h as f64, 0.0, 0.0)).collect();
    let corners: Vec<usize> = (0..SIDES).collect();
    let faces = Faces { of: vec![FaceNumber { index: 0 }; TRIANGLES], surfaces: vec![], names: vec![], sides: None };
    let made = Solid::from_sides(&points, &corners, pair.to_vec(), faces);
    let h: usize = kani::any();
    let g: usize = kani::any();
    kani::assume(h < SIDES && g < SIDES);
    // the next corner of the same fan has the same point
    assert!(made.corners()[after(pair[h])] == made.corners()[h]);
    // and a point comes from the fan of its first corner alone
    if made.corners()[h] == made.corners()[g] {
        let mut k = h;
        let mut met = false;
        for _ in 0..SIDES {
            met |= k == g;
            k = after(pair[k]);
        }
        assert!(met);
    }
}

#[kani::proof]
#[kani::unwind(8)]
fn fans_of_2_triangles_get_points_of_their_own() {
    fans_get_points_of_their_own::<2, 6>();
}

#[kani::proof]
#[kani::unwind(14)]
fn fans_of_4_triangles_get_points_of_their_own() {
    fans_get_points_of_their_own::<4, 12>();
}
