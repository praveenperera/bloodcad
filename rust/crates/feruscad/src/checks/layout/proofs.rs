//! Proofs that Kani checks about the room on a bed

use feruscad_units::Length;

use super::over_the_edge;
use crate::checks::proofs::any_box;
use crate::printer::{Bed, BedEdges, BedMargin, PrintArea};

/// A box that is said to have room lies on the bed inside of the margins with every point, and no
/// other box is refused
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
    let edges: [f64; 4] = kani::any();
    kani::assume(edges.iter().all(|&x| x >= 0.0 && x.is_finite()));
    let [left, right, front, back] = edges.map(Length::mm);
    let margin = BedEdges {
        left,
        right,
        front,
        back,
    };
    let margin = BedMargin::edges(margin).unwrap();
    let area = PrintArea { bed, margin };
    let has_room = over_the_edge(b, area) <= 0.0;
    let (half, side) = (width / 2.0, depth / 2.0);
    let (low, high) = (area.low(), area.high());
    let is_on_bed = low.x <= b.low.x
        && b.high.x <= high.x
        && low.y <= b.low.y
        && b.high.y <= high.y
        && b.high.z <= height;
    assert_eq!(has_room, is_on_bed);
    if has_room {
        assert!(p.x.abs() <= half && p.y.abs() <= side && p.z <= height);
    }
    kani::cover!(has_room);
    kani::cover!(!has_room);
}
