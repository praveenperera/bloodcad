//! Proofs that Kani checks about the boxes that the checks compare

use feruscad_kernel::{Bounds, V3, v3};

use super::box_gap;

/// A point without an infinite or undefined coordinate
pub(super) fn any_point() -> V3 {
    let [x, y, z]: [f64; 3] = kani::any();
    kani::assume(x.is_finite() && y.is_finite() && z.is_finite());
    v3(x, y, z)
}

/// A box with a point of it
pub(super) fn any_box() -> (Bounds, V3) {
    let b = Bounds {
        low: any_point(),
        high: any_point(),
    };
    let p = any_point();
    kani::assume(b.low.x <= p.x && p.x <= b.high.x);
    kani::assume(b.low.y <= p.y && p.y <= b.high.y);
    kani::assume(b.low.z <= p.z && p.z <= b.high.z);
    (b, p)
}

/// Boxes with a gap between them share no point
#[kani::proof]
fn boxes_with_a_gap_share_no_point() {
    let ((a, p), (b, q)) = (any_box(), any_box());
    let gap = box_gap(a, b);
    assert!(gap <= 0.0 || p != q);
    kani::cover!(gap > 0.0);
    kani::cover!(gap <= 0.0 && p != q);
}
