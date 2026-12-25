//! Outlines that a wall can part, and what a grid says about them

use std::f64::consts::TAU;

use feruscad_kernel::trig::sin_cos;
use feruscad_kernel::{V2, v2};

use crate::dice::Dice;

/// Two rooms with a neck between them, a ring with a mouth, or a star
pub(super) fn neck_outline(dice: &mut Dice) -> Vec<V2> {
    let (w, h) = (dice.between(6.0, 20.0), dice.between(5.0, 12.0));
    let (neck, long) = (dice.between(0.6, 5.0), dice.between(0.5, 8.0));
    match dice.pick(4) {
        // slanted walls to the neck
        0 => {
            let low = v2(dice.between(-3.0, 3.0), -neck);
            let far = v2(dice.between(8.0, 20.0), -dice.between(5.0, 12.0));
            let up = v2(dice.between(8.0, 20.0), dice.between(5.0, 12.0));
            let high = v2(dice.between(-3.0, 3.0), neck);
            vec![v2(-w, -h), low, far, up, high, v2(-w, h)]
        }
        // upright ones
        1 => {
            let (v, k) = (long + dice.between(6.0, 20.0), dice.between(5.0, 12.0));
            vec![
                v2(-long - w, -h),
                v2(-long, -h),
                v2(-long, -neck),
                v2(long, -neck),
                v2(long, -k),
                v2(v, -k),
                v2(v, k),
                v2(long, k),
                v2(long, neck),
                v2(-long, neck),
                v2(-long, h),
                v2(-long - w, h),
            ]
        }
        2 => {
            let (x, y, t) = (neck + w, h + 4.0, dice.between(1.0, 5.0));
            vec![
                v2(-x - t, -y - t),
                v2(x + t, -y - t),
                v2(x + t, y + t),
                v2(neck, y + t),
                v2(neck, y),
                v2(x, y),
                v2(x, -y),
                v2(-x, -y),
                v2(-x, y),
                v2(-neck, y),
                v2(-neck, y + t),
                v2(-x - t, y + t),
            ]
        }
        _ => {
            let n = 5 + dice.pick(6);
            (0..n)
                .map(|i| {
                    let (s, c) = sin_cos(TAU * i as f64 / n as f64);
                    v2(c, s) * dice.between(2.0, 20.0)
                })
                .collect()
        }
    }
}

/// How many cells a grid has along each side
const CELLS: usize = 120;

/// One place of a grid around an outline
#[derive(Clone, Copy, Debug)]
pub(super) struct NeckPlace {
    pub(super) at: V2,
    /// How far it is from the outline
    pub(super) far: f64,
    pub(super) is_inside: bool,
    /// Whether a wall covers it that goes sharp around a corner
    pub(super) at_corner: bool,
}

/// Points of a square grid around an outline
#[derive(Clone, Debug)]
pub(super) struct NeckGrid {
    pub(super) places: Vec<NeckPlace>,
}

impl NeckGrid {
    pub(super) fn around(outline: &[V2], wall: f64) -> Self {
        let (mut low, mut high) = (outline[0], outline[0]);
        for p in outline {
            low = v2(low.x.min(p.x), low.y.min(p.y));
            high = v2(high.x.max(p.x), high.y.max(p.y));
        }
        let low = low - v2(2.5 * wall, 2.5 * wall);
        let step = ((high.x - low.x).max(high.y - low.y) + 2.5 * wall) / CELLS as f64;
        let place = |i: usize| {
            let cell = v2((i % CELLS) as f64 + 0.5, (i / CELLS) as f64 + 0.5);
            NeckPlace::of(low + cell * step, outline, wall)
        };
        Self {
            places: (0..CELLS * CELLS).map(place).collect(),
        }
    }

    /// How many separate parts lie on one side of the outline, `wall` or more from it
    pub(super) fn parts(&self, within: bool, wall: f64) -> usize {
        let places = self.places.iter();
        let mut left: Vec<bool> = places
            .map(|p| p.is_inside == within && p.far >= wall)
            .collect();
        let mut parts = 0;
        for i in 0..left.len() {
            if !std::mem::take(&mut left[i]) {
                continue;
            }
            parts += 1;
            let mut stack = vec![i];
            while let Some(k) = stack.pop() {
                let (x, y) = (k % CELLS, k / CELLS);
                let near = [
                    (x > 0).then(|| k - 1),
                    (x + 1 < CELLS).then_some(k + 1),
                    (y > 0).then(|| k - CELLS),
                    (y + 1 < CELLS).then_some(k + CELLS),
                ];
                let fresh = near.into_iter().flatten();
                stack.extend(fresh.filter(|&m| std::mem::take(&mut left[m])));
            }
        }
        parts
    }
}

impl NeckPlace {
    fn of(p: V2, outline: &[V2], wall: f64) -> Self {
        let count = outline.len();
        let mut out = Self {
            at: p,
            far: f64::INFINITY,
            is_inside: false,
            at_corner: false,
        };
        for (j, &a) in outline.iter().enumerate() {
            let (b, c) = (outline[(j + 1) % count], outline[(j + 2) % count]);
            let (way, next) = (b - a, c - b);
            let along = ((p - a).dot(way) / way.dot(way)).clamp(0.0, 1.0);
            out.far = out.far.min((p - (a + way * along)).len());
            // near the lines of both sides
            let is_near = |way: V2| (p - b).cross(way).abs() < (wall + 0.02) * way.len();
            out.at_corner |= is_near(way) && is_near(next);
            let crosses = (a.y > p.y) != (b.y > p.y);
            out.is_inside ^= crosses && p.x < a.x + way.x * (p.y - a.y) / way.y;
        }
        out
    }
}
