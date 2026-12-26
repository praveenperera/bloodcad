//! Deduplicates co-located same-origin candidate starts without making any wall/tip verdict

use std::collections::BTreeMap;

use super::between::{Between, Pair};
use super::sides::Sides;
use super::{ThinOrigin, ThinStart};
use crate::budget::{Limit, step};

/// Same-origin starts within this 3D distance and width tolerance settle to the same disc, in mm
const NEAR_PLACE: f64 = 0.01;
const NEAR_WIDTH: f64 = 2e-3;

/// Turns all found wall pairs into raw candidate starts
pub(super) fn raw(
    sides: &Sides<'_>,
    pairs: BTreeMap<Pair, Between>,
    below: f64,
) -> Result<Vec<ThinStart>, Limit> {
    let mut raw: Vec<ThinStart> = Vec::with_capacity(pairs.len());
    for pair in pairs.into_values() {
        step(10)?;
        raw.push(pair.start(sides, below));
    }
    Ok(raw)
}

/// Sorts deterministically and drops only duplicate starts with matching boundary ownership
pub(super) fn dedup(mut raw: Vec<ThinStart>) -> Vec<ThinStart> {
    raw.sort_by(|a, b| {
        a.width
            .total_cmp(&b.width)
            .then(a.at.z.total_cmp(&b.at.z))
            .then(a.at.x.total_cmp(&b.at.x))
            .then(a.at.y.total_cmp(&b.at.y))
            .then(a.origin.cmp(&b.origin))
    });
    let mut by_origin: BTreeMap<ThinOrigin, Vec<ThinStart>> = BTreeMap::new();
    let mut out = Vec::with_capacity(raw.len());
    for start in raw {
        let bucket = by_origin.entry(start.origin).or_default();
        let dup = bucket.iter().any(|kept| {
            kept.at.distance_to(start.at) <= NEAR_PLACE
                && (kept.width - start.width).abs() <= NEAR_WIDTH
        });
        if !dup {
            bucket.push(start);
            out.push(start);
        }
    }
    out
}
