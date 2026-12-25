//! What is left of a place in a file, where a number has 32 bits

mod crossing;
mod joined;

use crate::tolerance::SPECK;
use crate::vector::{ORIGIN, V3, v3};

pub use joined::{JoinedInFile, PlaceOrder, join_in_file};

/// A 32-bit number has 23 bits after the first
const STEPS: f64 = 8_388_608.0;

/// The largest step between two numbers of a file at any of the places
pub(crate) fn grain<'a>(places: impl IntoIterator<Item = &'a V3>) -> f64 {
    let far = places.into_iter().fold(0f64, |far, p| {
        far.max(p.x.abs()).max(p.y.abs()).max(p.z.abs())
    });
    far / STEPS
}

/// The step along each axis at the farthest corner
fn steps_at(corners: [V3; 3]) -> V3 {
    let far = corners.iter().fold(ORIGIN, |far, p| {
        far.high(v3(p.x.abs(), p.y.abs(), p.z.abs()))
    });
    far * (1.0 / STEPS)
}

/// How deep a crossing with a plane has to be to count, when the corners have these steps. Measured
/// in lengths of the normal `n`
pub(crate) fn least_depth(steps: V3, n: V3) -> f64 {
    (SPECK * n.len()).max(v3(steps.x * n.x, steps.y * n.y, steps.z * n.z).len())
}

/// How far rounding can move a triangle across its plane, which is little for a flat wall at z = 10
/// even when x is large
pub(crate) fn depth_across(corners: [V3; 3], normal: V3) -> f64 {
    least_depth(steps_at(corners), normal)
}

/// A number as a file holds it, with one zero
#[inline]
pub(crate) fn round32(x: f64) -> f32 {
    x as f32 + 0.0
}

/// A point as a file holds it, with 32 bits for each number and one zero
#[inline]
pub fn point_in_file(p: V3) -> V3 {
    v3(
        round32(p.x).into(),
        round32(p.y).into(),
        round32(p.z).into(),
    )
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;
