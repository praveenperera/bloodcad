//! Proofs that Kani checks for every input in a range, not only for some of them
//!
//! They cover the small functions that everything else rests on: the numbers of sides and triangles,
//! the order of keys, the curve of the search tree, boxes and signs. Other modules have proofs of
//! their own in a file `proofs.rs` below them. None covers a whole operation, a long exact sum or a
//! product, which are too much for the solver. A test compares those with whole numbers of 128 bits
//!
//! `rust/proofs/code/README.md` lists all of them, with what stays open and how to run them

use crate::bounds::Bounds;
use crate::exact::Sign;
use crate::ids::{Id, Side, Triangle};
use crate::tree::{every_third_bit, rank_of};
use crate::vector::{V3, v3};

/// Any number of a side in a mesh of any size
fn any_side() -> Side {
    let row: u32 = kani::any();
    // three sides belong to each triangle, so the last numbers are never in use
    kani::assume(row < u32::MAX / 3 * 3);
    Side::new(row as usize)
}

#[kani::proof]
fn sides_go_around_their_triangle() {
    let side = any_side();
    let own = side.triangle();
    assert_eq!(side.after().triangle(), own);
    assert_eq!(side.before().triangle(), own);
    assert_eq!(side.after().before(), side);
    assert_eq!(side.before().after(), side);
    assert_eq!(side.after().after().after(), side);
    assert_ne!(side.after(), side);
    assert_ne!(side.after(), side.before());
}

#[kani::proof]
fn a_triangle_has_its_three_sides_and_no_others() {
    let side = any_side();
    let sides = side.triangle().sides();
    assert_eq!(sides[side.place()], side);
    assert_eq!(side.triangle().side(side.place()), side);
    let row: u32 = kani::any();
    kani::assume(row < u32::MAX / 3);
    let t = Triangle::new(row as usize);
    for (place, s) in t.sides().into_iter().enumerate() {
        assert_eq!((s.triangle(), s.place()), (t, place));
        assert_eq!(s.after(), t.sides()[(place + 1) % 3]);
    }
}

#[kani::proof]
fn ranks_sort_as_numbers_do() {
    let (a, b): (f64, f64) = (kani::any(), kani::any());
    kani::assume(!a.is_nan() && !b.is_nan());
    assert_eq!(rank_of(a).cmp(&rank_of(b)), a.partial_cmp(&b).unwrap());
}

#[kani::proof]
fn each_bit_goes_to_the_third_place_of_it() {
    let x: u32 = kani::any();
    let bit: u32 = kani::any();
    kani::assume(x < 1 << 21 && bit < 64);
    let spread = every_third_bit(f64::from(x));
    let wanted = if bit.is_multiple_of(3) && bit < 63 {
        x >> (bit / 3) & 1
    } else {
        0
    };
    assert_eq!((spread >> bit & 1) as u32, wanted);
}

/// A point with coordinates that are numbers, however large
fn any_point() -> V3 {
    let p = v3(kani::any(), kani::any(), kani::any());
    kani::assume(!p.x.is_nan() && !p.y.is_nan() && !p.z.is_nan());
    p
}

/// Any box, also one around nothing, whose low corner is above the high one
fn any_box() -> Bounds {
    Bounds {
        low: any_point(),
        high: any_point(),
    }
}

#[kani::proof]
fn a_joined_box_holds_both_and_meets_what_either_meets() {
    let (a, b, probe) = (any_box(), any_box(), any_box());
    let both = a.join(b);
    assert!(both.holds(a) && both.holds(b));
    // the search leaves out a node of the tree only when it leaves out all below it
    if a.touches(probe) || b.touches(probe) {
        assert!(both.touches(probe));
    }
    assert_eq!(a.touches(probe), probe.touches(a));
    assert_eq!(Bounds::NONE.join(a), a);
    kani::cover!(a.low.x > a.high.x && both.touches(probe));
}

#[kani::proof]
fn a_sign_is_that_of_its_number() {
    let x: f64 = kani::any();
    kani::assume(!x.is_nan());
    let sign = Sign::of(x);
    assert_eq!(f64::from(sign.count()) > 0.0, x > 0.0);
    assert_eq!(f64::from(sign.count()) < 0.0, x < 0.0);
}
