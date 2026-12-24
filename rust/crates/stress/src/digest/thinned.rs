//! What is left of solids that get fewer triangles

use super::{Hash, digest_of};
use crate::thinned::Thinned;

/// Cells of a grid along the longest side, few enough for thousands of solids
const CELLS: u64 = 8;

/// The solids of a seed before and after they got fewer triangles, and how far the surface moved
pub fn digest_thinned(kind: Thinned, seed: u64) -> String {
    let parts = kind.solids(seed, CELLS);
    if parts.is_empty() {
        return "unbuilt".into();
    }
    let lines = parts.iter().map(|part| {
        let before = digest_of(&part.solid);
        match part.solid.with_fewer_triangles(part.within, &part.options) {
            Ok(made) => {
                let mut h = Hash::new();
                h.number(made.farthest);
                format!("{before} {} {}", digest_of(&made.solid), h.done("f", 1))
            }
            Err(e) => format!("{before} SimplifyError.{:?}", e.kind),
        }
    });
    lines.collect::<Vec<_>>().join(" ")
}
