//! Booleans of many solids in one step

use std::borrow::Cow;

use crate::error::{ShapeError, ShapeErrorKind::Nothing};
use crate::solid::Solid;
use crate::threads::both;

/// Joins of solids with fewer triangles than this in all take too little time for a second thread
const LONG: usize = 1000;

impl Solid {
    /// Material in any of the solids. brepjs calls this `fuseAll`
    ///
    /// One solid comes back unchanged, and none at all fails with `Nothing`. No surface of the
    /// result passes through itself, not even one that came in like that
    pub fn join_all(solids: &[&Self]) -> Result<Self, ShapeError> {
        joined(solids)?.into_owned().proven()
    }

    /// Material in this solid and in none of the tools. No tools leave it unchanged
    pub fn cut_all(&self, tools: &[&Self]) -> Result<Self, ShapeError> {
        if tools.is_empty() {
            return Ok(self.clone());
        }
        self.cut(joined(tools)?.as_ref())?.proven_made()
    }
}

/// Joins neighbors in pairs, so that no point goes through more Booleans than needed
fn joined<'a>(solids: &[&'a Solid]) -> Result<Cow<'a, Solid>, ShapeError> {
    match solids {
        [] => Err(Nothing.into()),
        &[one] => Ok(Cow::Borrowed(one)),
        _ => {
            // the first half has a power of two, as when pairs of neighbors are joined row by row
            let (first, second) = solids.split_at(solids.len().next_power_of_two() / 2);
            let triangles: usize = solids.iter().map(|s| s.triangle_count()).sum();
            let (first, second) = both(triangles >= LONG, || joined(first), || joined(second));
            Ok(Cow::Owned(first?.union(second?.as_ref())?))
        }
    }
}
