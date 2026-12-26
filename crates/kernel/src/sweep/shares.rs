//! Outlines with different edges, brought together by the share of the way around

use super::joined::LoftWalls;
use crate::affine::Affine;
use crate::around::best_start;
use crate::budget::Limit;
use crate::path::{Loop, runs_on};
use crate::vector::{V2, V3};

/// Places within this share of the way around count as one
const SAME_SHARE: f64 = 1e-6;

/// Sampled rings for one loop across all sections, with explicit profile corners marked
pub(super) struct MatchedLoop {
    /// One sampled ring per section, all with the same vertex count
    pub(super) rings: Vec<Vec<V2>>,
    pub(super) outline: MatchedOutline,
}

/// Which parts of the drawn outline survive matching
pub(super) struct MatchedOutline {
    /// Which vertex indices correspond to an explicit corner or line-to-curve junction in any
    /// source section
    pub(super) corners: Vec<bool>,
    /// Common facet counts when sides follow drawn edges, absent for walks along polygons
    pub(super) edge_facets: Option<Vec<usize>>,
}

/// Start indices of drawn sides and of curves that do not continue the previous heading
fn corners(outline: &Loop, facets: &[usize]) -> impl Iterator<Item = usize> {
    let curves = outline.curves();
    let mut start = 0;
    facets.iter().enumerate().filter_map(move |(i, n)| {
        let before = curves[(i + curves.len() - 1) % curves.len()];
        let after = curves[i];
        let at = start;
        start += n;
        (before.is_line() || after.is_line() || !runs_on(before.heading(1.0), after.heading(0.0)))
            .then_some(at)
    })
}

/// The part behind the point, from 0 to 1
pub(super) fn fraction(x: f64) -> f64 {
    x - x.floor()
}

/// Samples one loop of every section, with as many facets as given or more, by the same number of
/// points, so that point `i` of one joins point `i` of the next
///
/// `walls` tells how neighbors join. Those that join by the share of the way around are turned so
/// that their walls are as short as possible, and every corner of one gets a point on all others
pub(super) fn matched_loops(
    loops: &[&Loop],
    mut facets: Vec<Vec<usize>>,
    walls: &[LoftWalls],
    places: &[Affine],
) -> Result<MatchedLoop, Limit> {
    // neighbors that are alike need as many facets as the roundest of them
    let mut first = vec![0];
    for (k, w) in walls.iter().enumerate() {
        first.push(match w {
            LoftWalls::Edges => first[k],
            LoftWalls::Shares => k + 1,
        });
    }
    for k in 1..loops.len() {
        if first[k] != k {
            let (all, own) = facets.split_at_mut(k);
            for (most, &n) in all[first[k]].iter_mut().zip(&own[0]) {
                *most = n.max(*most);
            }
        }
    }
    let rings: Vec<Vec<V2>> = loops
        .iter()
        .zip(&first)
        .map(|(l, &f)| l.sample(&facets[f]))
        .collect();
    let drawn = loops
        .iter()
        .zip(&first)
        .map(|(l, &f)| corners(l, &facets[f]));
    if first[loops.len() - 1] == 0 {
        let mut corners = vec![false; rings[0].len()];
        for index in drawn.flatten() {
            corners[index] = true;
        }
        return Ok(MatchedLoop {
            rings,
            outline: MatchedOutline {
                corners,
                edge_facets: Some(facets.swap_remove(0)),
            },
        });
    }
    // where each point lies on the way that all rings share, from 0 to 1
    let mut at: Vec<Vec<f64>> = vec![shares_of(&rings[0])];
    for k in 1..loops.len() {
        if first[k] != k {
            at.push(at[k - 1].clone());
            continue;
        }
        let before = shares_of(&rings[k - 1]);
        let carry = places[k].carried(places[k - 1]);
        let last: Vec<V3> = places[k - 1].all_along(&rings[k - 1]);
        let next: Vec<V3> = carry.all_along(&rings[k]);
        let turn = best_start(&last, &next, places[k - 1].normal())?;
        let own = shares_of(&rings[k])
            .into_iter()
            .map(|s| shared_place(&before, &at[k - 1], fraction(s + turn)))
            .collect();
        at.push(own);
    }
    let stops = stops_of(at.concat());
    let mut corners = vec![false; stops.len()];
    for (own, shares) in drawn.zip(&at) {
        for index in own {
            corners[stop_for(&stops, shares[index])] = true;
        }
    }
    let walked = rings
        .iter()
        .zip(&at)
        .map(|(ring, at)| walk_polygon(ring, at, &stops))
        .collect();
    Ok(MatchedLoop {
        rings: walked,
        outline: MatchedOutline {
            corners,
            edge_facets: None,
        },
    })
}

/// The places that all rings get a point at, rising
fn stops_of(mut all: Vec<f64>) -> Vec<f64> {
    all.sort_by(f64::total_cmp);
    let mut stops: Vec<f64> = Vec::new();
    for x in all {
        // stops closer than this would leave slivers
        if stops.last().is_none_or(|last| x > last + SAME_SHARE) {
            stops.push(x);
        }
    }
    if stops[stops.len() - 1] > stops[0] + 1.0 - SAME_SHARE {
        stops.pop();
    }
    stops
}

/// How far around the polygon each corner lies, from 0 to 1
fn shares_of(points: &[V2]) -> Vec<f64> {
    let mut sums = Vec::with_capacity(points.len());
    let mut total = 0.0;
    for (i, &p) in points.iter().enumerate() {
        sums.push(total);
        total += (points[(i + 1) % points.len()] - p).len();
    }
    sums.iter().map(|s| s / total).collect()
}

/// The last of rising numbers that is not above `x`, or the first if all are
fn last_up_to(rising: &[f64], x: f64) -> usize {
    rising.partition_point(|&r| r <= x).saturating_sub(1)
}

/// Turns a share of a ring into a place on the shared way, from the shares and places of its
/// corners
fn shared_place(shares: &[f64], at: &[f64], share: f64) -> f64 {
    let i = last_up_to(shares, share);
    let (end, after) = if i + 1 < shares.len() {
        (shares[i + 1], at[i + 1])
    } else {
        (1.0, at[0])
    };
    // the places rise as well, but for one step across the start of the way
    let step = fraction(after - at[i]);
    let t = ((share - shares[i]) / (end - shares[i])).clamp(0.0, 1.0);
    fraction(at[i] + step * t)
}

/// A corner of a ring and the stop that it belongs to
#[derive(Clone, Copy)]
struct Corner {
    stop: usize,
    at: V2,
}

/// The stop below a vertex, wrapping the last group back to the first stop
fn stop_for(stops: &[f64], x: f64) -> usize {
    let below = last_up_to(stops, x);
    if x > stops[below] + 2.0 * SAME_SHARE {
        0
    } else {
        below
    }
}

/// Points of a ring at rising places on the shared way, from the places of its corners
fn walk_polygon(points: &[V2], at: &[f64], stops: &[f64]) -> Vec<V2> {
    let count = stops.len();
    // every corner belongs to the stop below it. One just below the start of the way belongs to the
    // first stop
    let mut corner_at: Vec<Option<V2>> = vec![None; count];
    for (&p, &x) in points.iter().zip(at) {
        corner_at[stop_for(stops, x)] = Some(p);
    }
    let corners: Vec<Corner> = corner_at
        .iter()
        .enumerate()
        .filter_map(|(stop, p)| p.map(|at| Corner { stop, at }))
        .collect();
    let mut out = vec![points[0]; count];
    for (k, &from) in corners.iter().enumerate() {
        let to = corners[(k + 1) % corners.len()];
        // a corner stays exact
        out[from.stop] = from.at;
        let whole = fraction(stops[to.stop] - stops[from.stop]);
        let mut j = (from.stop + 1) % count;
        while j != to.stop {
            out[j] = from.at + (to.at - from.at) * (fraction(stops[j] - stops[from.stop]) / whole);
            j = (j + 1) % count;
        }
    }
    out
}
