//! The faces of a solid on a plane, as lines from corner to corner

use std::collections::{HashMap, HashSet};

use feruscad_kernel::{PointId, Solid, V2, v2};

use super::Half;

/// The edges of the faces at z = 0, seen from above and with the material on the left
///
/// For the piece behind the plane the faces look up, and for the one in front they look down. They
/// may be off by `within`
pub(super) fn outlines(s: &Solid, within: f64, half: Half) -> Vec<Vec<V2>> {
    let points = s.points();
    let mut sides: HashSet<(PointId, PointId)> = HashSet::new();
    let mut order: Vec<(PointId, PointId)> = Vec::new();
    for t in s.triangles() {
        let c = t.sides().map(|h| s.corners()[h]);
        if c.iter().any(|&p| points[p].z.abs() > within) {
            continue;
        }
        for i in 0..3 {
            let (from, to) = (c[i], c[(i + 1) % 3]);
            // from outside means from below for the front, so the way around turns over
            let side = match half {
                Half::Behind => (from, to),
                Half::Front => (to, from),
            };
            sides.insert(side);
            order.push(side);
        }
    }
    let rim: Vec<(PointId, PointId)> = order
        .into_iter()
        .filter(|&(from, to)| !sides.contains(&(to, from)))
        .collect();
    let mut next: HashMap<PointId, Vec<PointId>> = HashMap::new();
    for &(from, to) in &rim {
        next.entry(from).or_default().push(to);
    }
    let mut out = Vec::new();
    for &(first, _) in &rim {
        let mut round = Vec::new();
        let mut at = first;
        while let Some(to) = next.get_mut(&at).and_then(Vec::pop) {
            round.push(v2(points[at].x, points[at].y));
            at = to;
        }
        if round.len() >= 3 {
            out.push(round);
        }
    }
    out
}

/// Leaves out points on a straight line between their neighbors
pub(super) fn straight(points: &[V2]) -> Vec<V2> {
    let n = points.len();
    let mut out: Vec<V2> = Vec::new();
    for (i, &p) in points.iter().enumerate() {
        let before = out.last().copied().unwrap_or(points[n - 1]);
        let (a, b) = (p - before, points[(i + 1) % n] - p);
        let is_straight = a.cross(b).abs() <= 1e-9 * a.len() * b.len() && a.dot(b) > 0.0;
        if !is_straight {
            out.push(p);
        }
    }
    out
}

/// Whether the lines go around a place
pub(super) fn surrounds(points: &[V2], p: V2) -> bool {
    let mut is_inside = false;
    let mut a = points[points.len() - 1];
    for &b in points {
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (b.x - a.x) * (p.y - a.y) / (b.y - a.y) {
            is_inside = !is_inside;
        }
        a = b;
    }
    is_inside
}

/// Twice the area inside, below zero for a hole
pub(super) fn twice_area(l: &[V2]) -> f64 {
    let mut sum = 0.0;
    for (i, a) in l.iter().enumerate() {
        sum += a.cross(l[(i + 1) % l.len()]);
    }
    sum
}
