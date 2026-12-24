//! Surfaces that cross, and those that only touch

use crate::affine::Affine;
use crate::test_support::{Beside, both_of, cube};
use crate::vector::v3;

#[test]
fn boxes_with_parallel_sides_cross_when_they_share_room_and_only_touch_when_they_do_not() {
    let a = cube(2.0, 0.0, 0.0, 0.0);
    let slanted = Affine::turn_z(33.0)
        .then(Affine::turn_x(21.0))
        .then(Affine::shift(v3(50.0, 7.0, 90.0)));
    for (at, crosses) in [
        (v3(1.0, 1.0, 1.0), true),
        (v3(1.0, 1.0, 0.0), true),
        (v3(1.0, 0.0, 0.0), true),
        (v3(0.5, 0.5, 0.0), true),
        (v3(1.999, 0.0, 0.0), true),
        (v3(2.0, 0.0, 0.0), false),
        (v3(2.0, 1.0, 0.0), false),
        (v3(2.0, 2.0, 0.0), false),
        (v3(2.0, 2.0, 1.0), false),
        (v3(2.0, 2.0, 2.0), false),
        (v3(2.001, 0.0, 0.0), false),
    ] {
        let both = both_of(&a, &cube(2.0, at.x, at.y, at.z), Beside::AsItIs);
        assert_eq!(both.self_crossing().is_some(), crosses, "{at:?}");
        // turned, no number is exact any more
        let turned = both.moved(slanted).unwrap();
        assert_eq!(turned.self_crossing().is_some(), crosses, "{at:?} turned");
    }
}

#[test]
fn a_cavity_may_touch_the_outside_from_within_and_not_pass_through_it() {
    let block = cube(4.0, 0.0, 0.0, 0.0);
    for (x, crosses) in [(0.0, false), (1.0, false), (2.0, true)] {
        let s = both_of(&block, &cube(2.0, x, 0.0, 0.0), Beside::InsideOut);
        assert_eq!(s.self_crossing().is_some(), crosses, "{x}");
    }
}
