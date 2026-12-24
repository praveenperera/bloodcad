//! Proofs that Kani checks about points on their way to single precision

use bloodcad_kernel::{V3, point_in_file, v3};

use super::{MOST_DISTANCE, is_in_reach};

fn any_point() -> V3 {
    let [x, y, z]: [f64; 3] = kani::any();
    v3(x, y, z)
}

fn all(p: V3, holds: impl Fn(f64) -> bool) -> bool {
    holds(p.x) && holds(p.y) && holds(p.z)
}

/// A point that a file cannot hold is refused, also one that is no number. Every other one becomes
/// the closest that the file holds, and is the same when it is rounded again
#[kani::proof]
#[kani::unwind(8)]
fn a_point_is_rounded_once_or_refused() {
    let p = any_point();
    let is_taken = is_in_reach(p);
    assert_eq!(is_taken, all(p, |x| x.abs() <= MOST_DISTANCE));
    if is_taken {
        let q = point_in_file(p);
        assert!(all(q, |x| x.abs() <= MOST_DISTANCE));
        assert!(all(q, |x| x != 0.0 || x.is_sign_positive()));
        for (x, y) in [(p.x, q.x), (p.y, q.y), (p.z, q.z)] {
            assert_eq!(f64::from(x as f32), y);
            assert_eq!(f64::from(y as f32).to_bits(), y.to_bits());
        }
        kani::cover!(q != p);
        kani::cover!(p.x.is_sign_negative() && q.x == 0.0);
    }
    kani::cover!(!is_taken && p.x.is_nan());
}
