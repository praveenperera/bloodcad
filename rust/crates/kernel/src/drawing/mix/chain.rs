//! Joins pieces of outlines to loops

use std::collections::{HashMap, HashSet};
use std::f64::consts::{PI, TAU};

use super::{Contact, Joint, Link};
use crate::budget::{CURVES, step};
use crate::curve::{Curve, MEET};
use crate::error::{
    ShapeError,
    ShapeErrorKind::{Nothing, Touching, Unclear},
};
use crate::path::Loop;
use crate::path::tidy::tidy_curves;
use crate::trig::{atan2, cos, sin};
use crate::vector::{V2, v2};

/// Joins links to loops. The material of each loop is on its left
///
/// Several ways on from one point mean that the result touches itself there
pub(super) fn chain_links(links: &[Link], contact: Contact) -> Result<Vec<Loop>, ShapeError> {
    let mut next: HashMap<Joint, Vec<usize>> = HashMap::with_capacity(links.len());
    let mut arrivals: HashSet<Joint> = HashSet::with_capacity(links.len());
    for (i, l) in links.iter().enumerate() {
        let ways = next.entry(l.from).or_default();
        if contact == Contact::Refuse {
            if !ways.is_empty() {
                return Err(Touching.in_sketch(l.curve.from_point()));
            }
            if !arrivals.insert(l.to) {
                return Err(Touching.in_sketch(l.curve.to_point()));
            }
        }
        ways.push(i);
    }
    let mut used = vec![false; links.len()];
    let mut loops = Vec::new();
    for i in 0..links.len() {
        if used[i] {
            continue;
        }
        let mut curves = Vec::new();
        let mut stops = Vec::new();
        let mut k = i;
        // what lies between edges of different drawings can be left over from rounding. A shape that
        // one drawing has itself, or that several share, is meant
        let (mut is_in_first, mut is_in_member) = (true, true);
        let mut member = None;
        loop {
            step(1)?;
            let l = &links[k];
            used[k] = true;
            is_in_first &= l.step.first != 0;
            is_in_member &= l.step.second != 0;
            if let Some(own) = l.member.filter(|_| l.step.second != 0) {
                is_in_member &= *member.get_or_insert(own) == own;
            }
            curves.push(l.curve);
            stops.push(l.to);
            let lost = || Unclear.in_sketch(l.curve.to_point());
            let ways = next.get(&l.to).ok_or_else(lost)?;
            let on = leftmost(l.curve, ways, links).ok_or_else(lost)?;
            if on == i {
                break;
            }
            // a way into the middle of another loop would never come back
            if used[on] {
                return Err(lost());
            }
            k = on;
        }
        if contact == Contact::Part {
            curves = parted_curves(curves, &stops)?;
        }
        let made = Loop::of_curves(curves);
        if is_in_first || is_in_member || !is_sliver(&made)? {
            loops.push(Loop::of_curves(tidy_curves(made.curves().to_vec())));
        }
    }
    if loops.is_empty() {
        Err(Nothing.into())
    } else {
        Ok(loops)
    }
}

/// How far before a point a part ends that meets itself there, in mm
const CONTACT_GAP: f64 = 1e-3;

/// The curves of a loop, with a gap at every point that it comes to more than once
///
/// Such a loop runs around a hole and back to itself. No outline can do that, so the part ends a
/// little before the point on every side. `stops` are the points where the curves end
fn parted_curves(curves: Vec<Curve>, stops: &[Joint]) -> Result<Vec<Curve>, ShapeError> {
    let mut visits: HashMap<Joint, usize> = HashMap::new();
    for &s in stops {
        *visits.entry(s).or_default() += 1;
    }
    if visits.len() == stops.len() {
        return Ok(curves);
    }
    let n = curves.len();
    let mut starts = vec![0f64; n];
    let mut ends = vec![1f64; n];
    // what goes around the gap after each curve, from the point where the curve now ends
    let mut around: Vec<Vec<V2>> = vec![Vec::new(); n];
    for k in 0..n {
        step(1)?;
        if visits[&stops[k]] < 2 {
            continue;
        }
        let (into, on) = (curves[k].reversed(), curves[(k + 1) % n]);
        let p = on.from_point();
        let gap = CONTACT_GAP.min(0.3 * reach(into)).min(0.3 * reach(on));
        if gap < 10.0 * MEET {
            return Err(Touching.in_sketch(p));
        }
        let (s, t) = (leaves(into, gap), leaves(on, gap));
        ends[k] = 1.0 - s;
        starts[(k + 1) % n] = t;
        let (a, b) = (into.at(s), on.at(t));
        let (back, ahead) = (a - p, b - p);
        // across the material, from the way on to the way back
        let mut wedge = atan2(ahead.cross(back), ahead.dot(back));
        if wedge < 0.0 {
            wedge += TAU;
        }
        // a tip that is this narrow ends in a point
        around[k] = if wedge < PI && (a - b).len() <= 4.0 * MEET {
            vec![(a + b) * 0.5]
        } else {
            let (c, d) = (cos(wedge / 2.0), sin(wedge / 2.0));
            let middle = v2(c * ahead.x - d * ahead.y, d * ahead.x + c * ahead.y);
            vec![a, p + middle, b]
        };
    }
    let mut out = Vec::new();
    for k in 0..n {
        let before = around[(k + n - 1) % n].last();
        let from = before.copied().unwrap_or(curves[k].from_point());
        let to = around[k].first().copied().unwrap_or(curves[k].to_point());
        out.push(curves[k].piece(starts[k], ends[k]).pinned(from, to));
        out.extend(around[k].windows(2).map(|w| Curve::Line {
            from: w[0],
            to: w[1],
        }));
    }
    Ok(out)
}

/// How far the curve gets from its start, by a few places along it
fn reach(c: Curve) -> f64 {
    let from = c.from_point();
    (1..=16).fold(0.0, |far, i| {
        far.max((c.at(f64::from(i) / 16.0) - from).len())
    })
}

/// Where the curve first is this far from its start, which has to be less than its reach
fn leaves(c: Curve, distance: f64) -> f64 {
    c.way_out(c.from_point(), distance).unwrap_or(1.0)
}

/// Which of the links that start where a curve ends turns farthest to the left
///
/// Curves can leave in the same direction and part later, so places at the same distance along them
/// decide
fn leftmost(c: Curve, ways: &[usize], links: &[Link]) -> Option<usize> {
    if let [only] = ways {
        return Some(*only);
    }
    let into = c.reversed();
    let short = ways
        .iter()
        .fold(reach(into), |short, &w| short.min(reach(links[w].curve)));
    let way = |c: Curve| c.at(leaves(c, 0.5 * short)) - c.from_point();
    let back = way(into);
    let mut best = None;
    let mut least = f64::INFINITY;
    for &w in ways {
        let on = way(links[w].curve);
        // clockwise from the way back, across the material
        let mut turn = -atan2(back.cross(on), back.dot(on));
        if turn < 0.0 {
            turn += TAU;
        }
        if turn < least {
            least = turn;
            best = Some(w);
        }
    }
    best
}

/// Whether both sides of the loop are the same line, up to what joining points moves them
///
/// Two curves that part slowly, like a corner that is nearly straight and the arc that rounds it,
/// leave such a strip between them. Tidying could turn it inside out
fn is_sliver(l: &Loop) -> Result<bool, ShapeError> {
    if l.area().abs() > MEET * l.length() {
        return Ok(false);
    }
    let curves = l.curves();
    for (i, c) in curves.iter().enumerate() {
        step(CURVES * curves.len())?;
        let is_beside = [0.25f64, 0.5, 0.75].iter().all(|&t| {
            let p = c.at(t);
            let mut others = curves.iter().enumerate().filter(|&(k, _)| k != i);
            others.any(|(_, d)| d.nearest(p).distance <= 2.0 * MEET)
        });
        if !is_beside {
            return Ok(false);
        }
    }
    Ok(true)
}
