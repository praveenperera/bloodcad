//! Proofs that Kani checks about the numbers of copied triangles

use super::{Copied, Turn};
use crate::ids::{Id, Triangle};

fn any_triangle() -> Triangle {
    let row: u32 = kani::any();
    kani::assume(row < u32::MAX / 3);
    Triangle::new(row as usize)
}

/// So two copies that were neighbors stay neighbors, as `link_copies` pairs them by this function
#[kani::proof]
fn a_copy_has_the_sides_of_its_triangle_in_the_same_circle() {
    let turn = match kani::any() {
        0u8 => Turn::None,
        1 => Turn::One,
        _ => Turn::Two,
    };
    let copy = Copied {
        to: any_triangle(),
        turn,
    };
    let place: usize = kani::any();
    kani::assume(place < 3);
    let h = any_triangle().side(place);
    let now = copy.side(h);
    assert_eq!(now.triangle(), copy.to);
    assert_eq!(copy.side(h.after()), now.after());
    // the corners that `add` writes for each turn, by the place of the old one
    let written = match turn {
        Turn::None => [0, 1, 2],
        Turn::One => [2, 0, 1],
        Turn::Two => [1, 2, 0],
    };
    assert_eq!(written[now.place()], h.place());
}
