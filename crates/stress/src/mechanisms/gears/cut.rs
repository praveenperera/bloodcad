//! Level cuts of solids and how close they come, from nothing but their corners

use std::collections::HashSet;

use feruscad_kernel::trig::sin_cos;
use feruscad_kernel::{GearGeometry, Solid, V2, v2};

/// The edges around the flat end of a solid, with the material on their left
#[derive(Clone)]
pub(super) struct Cut {
    pub(super) edges: Vec<[V2; 2]>,
}

impl Cut {
    /// The end at this height
    pub(super) fn of(s: &Solid, height: f64) -> Self {
        let is_level = |z: f64| (z - height).abs() < 1e-9;
        let ends = s
            .triangles()
            .filter(|&t| s.triangle(t).iter().all(|p| is_level(p.z)));
        let level: HashSet<_> = ends.map(|t| t.sides()).collect();
        let edges = level
            .iter()
            .flatten()
            .filter(|&&h| !level.contains(&s.pair()[h].triangle().sides()))
            .map(|&h| {
                let [a, b] = [h, h.after()].map(|h| s.points()[s.corners()[h]]);
                [v2(a.x, a.y), v2(b.x, b.y)]
            })
            .collect();
        Self { edges }
    }

    /// The same after a turn around the origin and a shift
    pub(super) fn moved(&self, turn: f64, by: V2) -> Self {
        let (s, c) = sin_cos(turn);
        let place = |p: V2| v2(p.x * c - p.y * s + by.x, p.x * s + p.y * c + by.y);
        Self {
            edges: self.edges.iter().map(|e| e.map(place)).collect(),
        }
    }

    /// Only what lies on the involutes of the teeth, without the lines around their tips
    pub(super) fn flanks_of(&self, gear: &GearGeometry, is_ring: bool) -> Self {
        let (end, tip) = (gear.flank_radius(), gear.tip_radius());
        let is_flank = |p: &V2| {
            if is_ring {
                p.len() < end - 1e-9
            } else {
                p.len() > end + 1e-9
            }
        };
        let is_tip = |p: &V2| (p.len() - tip).abs() < 1e-9;
        let mut flanks = self.clone();
        flanks
            .edges
            .retain(|e| e.iter().all(is_flank) && !e.iter().all(is_tip));
        flanks
    }

    /// Only the edges that have an end where `keep` holds
    pub(super) fn near(mut self, keep: impl Fn(V2) -> bool) -> Self {
        self.edges.retain(|&[a, b]| keep(a) || keep(b));
        self
    }

    /// How far two cuts are apart, or none if their outlines cross
    pub(super) fn gap_to(&self, other: &Self) -> Option<f64> {
        let mut least = f64::INFINITY;
        for &[a, b] in &self.edges {
            for &[c, d] in &other.edges {
                // boxes farther apart than the least gap so far cannot matter
                let far = (a.x.min(b.x) - c.x.max(d.x))
                    .max(c.x.min(d.x) - a.x.max(b.x))
                    .max(a.y.min(b.y) - c.y.max(d.y))
                    .max(c.y.min(d.y) - a.y.max(b.y));
                if far > least {
                    continue;
                }
                if do_cross([a, b], [c, d]) {
                    return None;
                }
                for (p, on) in [(a, [c, d]), (b, [c, d]), (c, [a, b]), (d, [a, b])] {
                    least = least.min(gap(p, on));
                }
            }
        }
        Some(least)
    }
}

fn side([a, b]: [V2; 2], p: V2) -> f64 {
    (b - a).cross(p - a)
}

fn do_cross(e: [V2; 2], f: [V2; 2]) -> bool {
    side(e, f[0]) * side(e, f[1]) < 0.0 && side(f, e[0]) * side(f, e[1]) < 0.0
}

fn gap(p: V2, [a, b]: [V2; 2]) -> f64 {
    let along = b - a;
    let share = ((p - a).dot(along) / along.dot(along)).clamp(0.0, 1.0);
    (p - a - along * share).len()
}
