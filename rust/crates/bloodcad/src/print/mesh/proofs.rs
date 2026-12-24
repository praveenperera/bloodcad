//! Proofs that Kani checks about points on their way to single precision

use std::fmt::Arguments;

use bloodcad_kernel::{V3, v3};

use super::{MOST_DISTANCE, bits, single};

fn no_text(_: Arguments<'_>) -> String {
    String::new()
}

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
#[kani::stub(std::fmt::format, no_text)]
fn a_point_is_rounded_once_or_refused() {
    let p = any_point();
    let found = single(p, 0);
    assert_eq!(found.is_ok(), all(p, |x| x.abs() <= MOST_DISTANCE));
    if let Ok(q) = found {
        assert!(all(q, |x| x.abs() <= MOST_DISTANCE));
        assert!(all(q, |x| x != 0.0 || x.is_sign_positive()));
        for (x, y) in [(p.x, q.x), (p.y, q.y), (p.z, q.z)] {
            assert_eq!(f64::from(x as f32), y);
            assert_eq!(f64::from(y as f32).to_bits(), y.to_bits());
        }
        kani::cover!(q != p);
        kani::cover!(p.x.is_sign_negative() && q.x == 0.0);
    }
    kani::cover!(found.is_err() && p.x.is_nan());
}

/// Points become one by the bits of their coordinates, so those must tell whether they are equal
#[kani::proof]
#[kani::unwind(8)]
#[kani::stub(std::fmt::format, no_text)]
fn equal_bits_mean_the_same_place() {
    let (p, q) = (any_point(), any_point());
    let (Ok(p), Ok(q)) = (single(p, 0), single(q, 1)) else {
        return;
    };
    for (x, y) in [(p.x, q.x), (p.y, q.y), (p.z, q.z)] {
        assert_eq!(bits(x) == bits(y), x == y);
        kani::cover!(x == y);
        kani::cover!(x != y);
    }
}
