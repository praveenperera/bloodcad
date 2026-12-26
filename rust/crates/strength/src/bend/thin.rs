//! Walls that are too thin to count on

use feruscad_kernel::{V3, in_parallel};

use crate::bend::stress::Surface;

/// Steps between the places that are looked at, in mm
const APART: f64 = 1.5;

/// Two sides that lean to each other by more than this, as the cosine, make an edge and no wall
const LEAN: f64 = 0.8;

/// The thinnest wall below `least`, and a place on it
///
/// Every part of the surface is looked at, and a thin wall has two sides, so one of them shows it
/// even if the other one is a small part of a large face
pub(crate) fn thinnest(surface: &Surface, least: f64) -> Option<(f64, V3)> {
    let numbers: Vec<u32> = (0..surface.skin.triangles.len() as u32).collect();
    let parts: Vec<&[u32]> = numbers.chunks(256).collect();
    let each = in_parallel(&parts, |part| {
        let found = part.iter().filter_map(|&t| under(surface, t, least));
        found.min_by(|a, b| a.0.total_cmp(&b.0))
    });
    each.into_iter()
        .flatten()
        .min_by(|a, b| a.0.total_cmp(&b.0))
}

fn under(surface: &Surface, t: u32, least: f64) -> Option<(f64, V3)> {
    let normal = surface.skin.normal(t);
    if normal.len() <= 0.0 {
        return None;
    }
    let way = -normal.unit();
    let mut best: Option<(f64, V3)> = None;
    let mut parts = vec![surface.skin.places(t)];
    while let Some([a, b, c]) = parts.pop() {
        let long = [(a, b), (b, c), (c, a)].map(|(p, q)| p.distance_to(q));
        if long.iter().any(|&l| l > APART) {
            // across the longest side, so that narrow triangles stay few
            let [p, q, r] = if long[0] >= long[1] && long[0] >= long[2] {
                [a, b, c]
            } else if long[1] >= long[2] {
                [b, c, a]
            } else {
                [c, a, b]
            };
            let middle = (p + q) * 0.5;
            parts.extend([[p, middle, r], [middle, q, r]]);
            continue;
        }
        let at = (a + b + c) * (1.0 / 3.0);
        let Some((deep, other)) = surface.first_beyond(at + way * 1e-6, way, least) else {
            continue;
        };
        let is_wall = surface.skin.normal(other).unit().dot(way) > LEAN;
        if is_wall && best.is_none_or(|b| deep < b.0) {
            best = Some((deep, at));
        }
    }
    best
}
