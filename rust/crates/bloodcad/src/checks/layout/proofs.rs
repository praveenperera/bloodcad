//! Proofs that Kani checks about the room on a bed

use bloodcad_units::Length;

use super::over_the_edge;
use crate::checks::proofs::any_box;
use crate::printer::Bed;

/// A box that is said to have room lies on the bed with every point, and no other box is refused
#[kani::proof]
fn a_box_has_room_exactly_when_it_lies_on_the_bed() {
    let (b, p) = any_box();
    let [width, depth, height]: [f64; 3] = kani::any();
    let is_size = |x: f64| x > 0.0 && x.is_finite();
    kani::assume(is_size(width) && is_size(depth) && is_size(height));
    let bed = Bed {
        width: Length::mm(width),
        depth: Length::mm(depth),
        height: Length::mm(height),
    };
    let has_room = over_the_edge(b, bed) <= 0.0;
    let (half, side) = (width / 2.0, depth / 2.0);
    let is_on_bed = -half <= b.low.x
        && b.high.x <= half
        && -side <= b.low.y
        && b.high.y <= side
        && b.high.z <= height;
    assert_eq!(has_room, is_on_bed);
    if has_room {
        assert!(p.x.abs() <= half && p.y.abs() <= side && p.z <= height);
    }
    kani::cover!(has_room);
    kani::cover!(!has_room);
}
