//! Cuts curves where they meet

use std::collections::HashSet;

use super::{Strand, check_count};
use crate::budget::{CURVES, step};
use crate::curve::{Curve, MEET, by_place};
use crate::error::ShapeError;
use crate::tolerance::MOST_DRAWN;
use crate::vector::V2;

/// The most places and pieces while curves are cut. Curves that all cross each other have far more
/// of them than there are curves, and most go away again
const MOST_PIECES: usize = 4 * MOST_DRAWN;

/// Cuts every strand where it meets another one
///
/// Fails when that takes more than `MOST_PIECES`
pub(super) fn cut_strands(strands: &[Strand]) -> Result<Vec<Strand>, ShapeError> {
    let boxes: Vec<_> = strands.iter().map(|s| s.curve.bounds()).collect();
    let mut places: Vec<Vec<f64>> = vec![Vec::new(); strands.len()];
    let mut cuts = 0;
    let mut order: Vec<usize> = (0..strands.len()).collect();
    order.sort_by(|&a, &b| by_place(&boxes[a].low().x, &boxes[b].low().x));
    for (i, &a) in order.iter().enumerate() {
        // a Bezier with a loop crosses itself, and halves of a loop do not
        places[a].extend(self_crossing(strands[a].curve));
        for &b in &order[i + 1..] {
            step(1)?;
            if boxes[b].low().x > boxes[a].high().x + MEET {
                break;
            }
            if !boxes[a].comes_within(boxes[b], MEET) {
                continue;
            }
            step(CURVES)?;
            check_count(cuts, MOST_PIECES)?;
            for p in strands[a].curve.meeting(strands[b].curve).points {
                places[a].push(p.s);
                places[b].push(p.t);
                cuts += 1;
            }
        }
    }
    let cuts = shared_cuts(strands, &mut places);
    let mut out = Vec::new();
    for (i, s) in strands.iter().enumerate() {
        let c = s.curve;
        let (low, high) = (boxes[i].low(), boxes[i].high());
        let first = cuts.partition_point(|p| p.x < low.x - MEET);
        for &p in &cuts[first..] {
            step(1)?;
            if p.x > high.x + MEET {
                break;
            }
            let is_beside = p.y < low.y - MEET || p.y > high.y + MEET;
            if is_beside || places[i].iter().any(|&t| (c.at(t) - p).len() <= 1e-12) {
                continue;
            }
            step(CURVES)?;
            let on = c.nearest(p);
            if on.distance <= MEET {
                places[i].push(on.t);
            }
        }
        let pieces = c.split(&places[i]).into_iter();
        out.extend(pieces.map(|curve| Strand { curve, ..*s }));
        check_count(out.len(), MOST_PIECES)?;
    }
    Ok(out)
}

/// Every point where a strand is cut, from left to right
///
/// A cut on one curve also has to cut every curve that runs through the same point
fn shared_cuts(strands: &[Strand], places: &mut [Vec<f64>]) -> Vec<V2> {
    let mut cuts = Vec::new();
    let mut seen: HashSet<[i64; 2]> = HashSet::new();
    for (s, own) in strands.iter().zip(places) {
        *own = distinct_places(own);
        for &t in own.iter() {
            let p = s.curve.at(t);
            // edges that repeat meet over and over in the same points
            if seen.insert([p.x, p.y].map(|x| (x * 1e11).round() as i64)) {
                cuts.push(p);
            }
        }
    }
    cuts.sort_by(|a, b| by_place(&a.x, &b.x));
    cuts
}

/// The places in order, without those that are the same up to rounding
fn distinct_places(places: &[f64]) -> Vec<f64> {
    let mut sorted = places.to_vec();
    sorted.sort_by(by_place);
    let mut out: Vec<f64> = Vec::with_capacity(sorted.len());
    for t in sorted {
        if out.last().is_none_or(|&last| t > last + 1e-12) {
            out.push(t);
        }
    }
    out
}

/// The two places where a Bezier passes through one point, and one between them, if it does
fn self_crossing(c: Curve) -> Vec<f64> {
    let Curve::Bezier { from, a, b, to } = c else {
        return Vec::new();
    };
    // from the start, the curve is 3 p t + 3 q t² + r t³. Equal points at s and t leave two
    // equations for s + t and s² + st + t²
    let p = a - from;
    let q = b - a - p;
    let r = to - b - (b - a) - q;
    let k = q.cross(r);
    if k == 0.0 {
        return Vec::new();
    }
    let sum = -p.cross(r) / k;
    let squares = 3.0 * p.cross(q) / k;
    let product = sum * sum - squares;
    let d = sum * sum - 4.0 * product;
    if d <= 0.0 {
        return Vec::new();
    }
    let s = 0.5 * (sum - d.sqrt());
    let t = 0.5 * (sum + d.sqrt());
    if s > 0.0 && t < 1.0 {
        // the middle keeps both halves of the loop apart
        vec![s, 0.5 * (s + t), t]
    } else {
        Vec::new()
    }
}
