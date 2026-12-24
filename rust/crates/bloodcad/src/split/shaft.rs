//! The bar of a dovetail or its slot, and whether enough material is left around it

use std::ops::Range;

use bloodcad_kernel::{
    self as kernel, Affine, Loop, Profile, ShapeError, Tolerance, V2, V3, extrude, trig, v2, v3,
};

use super::by_size;
use super::pins::Wall;

/// How much a tail widens, as a slope: 15 degrees
const FLARE: f64 = 0.267_949_192_431_122_7;

/// Half the width of a tail or slot at the cut and at its bottom, and its depth
#[derive(Clone, Copy)]
pub(super) struct Shaft {
    neck: f64,
    pub(super) low: f64,
    pub(super) deep: f64,
}

impl Shaft {
    /// A slot has the same gap at a right angle to all its walls, and a tail has none
    pub(super) fn new(half: f64, gap: f64, depth: f64) -> Self {
        let neck = half + gap * (1.0 + FLARE * FLARE).sqrt();
        Self {
            neck,
            low: neck + (depth + gap) * FLARE,
            deep: depth + gap,
        }
    }

    /// A bar with this outline along y, up to `end` on the plane. Farther down it is shorter, by as
    /// much as it is deep. So its end leans by 45 degrees and prints without supports when the bar
    /// stands
    pub(super) fn bar(
        &self,
        x: f64,
        end: f64,
        length: f64,
        top: f64,
    ) -> Result<kernel::Solid, ShapeError> {
        let mut outline = vec![v2(x - self.low, -self.deep), v2(x + self.low, -self.deep)];
        if top > 0.0 {
            outline.extend([
                v2(x + self.neck, 0.0),
                v2(x + self.neck, top),
                v2(x - self.neck, top),
                v2(x - self.neck, 0.0),
            ]);
        } else {
            let wide = self.neck - top * FLARE;
            outline.extend([v2(x + wide, top), v2(x - wide, top)]);
        }
        // the outline stands up, and then lies along y
        let profile = Profile::new(Loop::polygon(&outline)?)?;
        let lean = Affine {
            x: v3(1.0, 0.0, 0.0),
            y: v3(0.0, 1.0, 0.0),
            z: v3(0.0, 1.0, 1.0),
            origin: v3(0.0, end, 0.0),
        };
        extrude(&profile, length, Tolerance::default())?.moved(Affine::turn_x(90.0).then(lean))
    }

    /// A place that is not `wall` deep in the material: beside the slot, below it, behind its end
    /// or above the tail
    ///
    /// `under` and `over` are the surfaces of the pieces behind and in front of the plane. Looks
    /// along rays at most half a wall apart, all over the slot. So it can miss a hole that is
    /// thinner than that
    pub(super) fn thin_place(
        &self,
        x: f64,
        along: Range<f64>,
        wall: f64,
        under: &[Wall],
        over: &[Wall],
    ) -> Option<V3> {
        let near = |walls: &[Wall]| -> Vec<Wall> {
            let is_near = |w: &&Wall| {
                w.around.high().x > x - self.low - wall && w.around.low().x < x + self.low + wall
            };
            walls.iter().filter(is_near).cloned().collect()
        };
        self.thin_below(x, &along, wall, &near(under))
            .or_else(|| self.thin_above(x, &along, wall, &near(over)))
    }

    /// Points on the outline of the slot, and the ways from there into the material
    fn rays_below(&self, x: f64, wall: f64) -> Vec<Ray> {
        let mut out = Vec::new();
        for k in steps(self.deep, wall / 2.0) {
            let z = -AWAY - (self.deep - AWAY) * k;
            let wide = self.neck - z * FLARE;
            for side in [-1.0, 1.0] {
                out.push(Ray {
                    from: v2(x + side * wide, z),
                    way: v2(side, 0.0),
                });
            }
        }
        for k in steps(2.0 * self.low, wall / 2.0) {
            out.push(Ray {
                from: v2(x + self.low * (2.0 * k - 1.0), -self.deep),
                way: v2(0.0, -1.0),
            });
        }
        for turn in [18.0, 36.0, 54.0, 72.0] {
            let (sin, cos) = trig::sin_cos_degrees(turn);
            for side in [-1.0, 1.0] {
                out.push(Ray {
                    from: v2(x + side * self.low, -self.deep),
                    way: v2(side * cos, -sin),
                });
            }
        }
        out
    }

    fn thin_below(&self, x: f64, along: &Range<f64>, wall: f64, near: &[Wall]) -> Option<V3> {
        let (start, stop) = (along.start, along.end);
        let top = stretches_along(near, v2(x, -AWAY));
        for ray in self.rays_below(x, wall) {
            let solid = stretches_along(near, ray.from);
            if !solid.iter().any(|&(from, to)| from < stop && to >= stop) {
                return Some(ray.at(stop));
            }
            // the slot may only leave the part where its top does, or a little beside that when the
            // side leans
            for &(from, to) in &top {
                let first = from.max(start) + self.deep;
                let end = if to >= stop { stop } else { to - self.deep };
                if let Some(y) = open_place(&solid, first, end) {
                    return Some(ray.at(y));
                }
            }
            if let Some(at) = ray.thin_place(&solid, along, wall, near) {
                return Some(at);
            }
        }
        None
    }

    fn thin_above(&self, x: f64, along: &Range<f64>, wall: f64, near: &[Wall]) -> Option<V3> {
        steps(2.0 * self.neck, wall / 2.0).find_map(|k| {
            let ray = Ray {
                from: v2(x + self.neck * (2.0 * k - 1.0), AWAY),
                way: v2(0.0, 1.0),
            };
            ray.thin_place(&stretches_along(near, ray.from), along, wall, near)
        })
    }
}

/// How far from the plane the material beside it is looked for
const AWAY: f64 = 0.01;

/// A line along y on the surface of a slot, and the way from there into the material. Both are seen
/// along y, with x and z
struct Ray {
    from: V2,
    way: V2,
}

impl Ray {
    fn at(&self, y: f64) -> V3 {
        v3(self.from.x, y, self.from.y)
    }

    /// The first place along the line where a surface is nearer than `wall`
    fn thin_place(
        &self,
        solid: &[(f64, f64)],
        along: &Range<f64>,
        wall: f64,
        near: &[Wall],
    ) -> Option<V3> {
        let (start, stop) = (along.start, along.end);
        let far = v3(self.way.x, 0.0, self.way.y) * (wall * 0.99);
        for &(from, to) in solid {
            if to <= start || from >= stop {
                continue;
            }
            if to >= stop && to < stop + wall * 0.99 {
                return Some(self.at(to));
            }
            // where the slot leaves the part, its walls end too
            let (first, end) = (from.max(start) + wall / 2.0, stop.min(to - wall / 2.0));
            if end < first {
                continue;
            }
            for k in steps(end - first, wall / 2.0) {
                let p = self.at(first + (end - first) * k);
                if near.iter().any(|w| w.is_met(p, far)) {
                    return Some(p);
                }
            }
        }
        None
    }
}

/// The first place between two others on a line that is in none of the stretches, which are in
/// order
fn open_place(stretches: &[(f64, f64)], first: f64, end: f64) -> Option<f64> {
    let mut at = first;
    for &(from, to) in stretches {
        if from <= at && to > at {
            at = to;
        }
    }
    (at < end).then_some(at)
}

/// Numbers from 0 to 1 that divide a length into steps of at most `step`
fn steps(length: f64, step: f64) -> impl Iterator<Item = f64> {
    let n = (length / step).ceil().max(1.0) as usize;
    (0..=n).map(move |i| i as f64 / n as f64)
}

/// Where a line along y lies in the material. `at` has its x and z, and `walls` every triangle that
/// it can meet
fn stretches_along(walls: &[Wall], at: V2) -> Vec<(f64, f64)> {
    let mut cuts: Vec<f64> = Vec::new();
    for w in walls {
        if w.around.low().x > at.x || w.around.high().x < at.x {
            continue;
        }
        // the triangle as seen along the line. Both triangles of an edge judge it the same way, so
        // none is counted twice or missed
        let mut is_met = false;
        for k in 0..3 {
            let (a, b) = (w.corners[k], w.corners[(k + 1) % 3]);
            let is_rising = a.z < b.z || a.z == b.z && a.x < b.x;
            let (p, q) = if is_rising { (a, b) } else { (b, a) };
            if (p.z > at.y) != (q.z > at.y) && at.x < p.x + (q.x - p.x) * (at.y - p.z) / (q.z - p.z)
            {
                is_met = !is_met;
            }
        }
        let from = w.corners[0];
        let n = (w.corners[1] - from).cross(w.corners[2] - from);
        if is_met && n.y != 0.0 {
            cuts.push(from.y - ((at.x - from.x) * n.x + (at.y - from.z) * n.z) / n.y);
        }
    }
    cuts.sort_by(|&a, &b| by_size(a, b));
    let (pairs, _) = cuts.as_chunks::<2>();
    pairs.iter().map(|&[from, to]| (from, to)).collect()
}

impl Wall {
    /// Whether the triangle is in the way of a step from `p`
    fn is_met(&self, p: V3, step: V3) -> bool {
        let [a, b, c] = self.corners.map(|q| q - p);
        let n = (b - a).cross(c - a);
        let (here, ahead) = (a.dot(n), step.dot(n));
        // a triangle that starts at `p` itself is the wall of the slot at its beginning
        if ahead == 0.0 || here / ahead < 0.0 || here / ahead > 1.0 {
            return false;
        }
        let turns = [
            a.cross(b).dot(step),
            b.cross(c).dot(step),
            c.cross(a).dot(step),
        ];
        turns.iter().all(|&t| t >= 0.0) || turns.iter().all(|&t| t <= 0.0)
    }
}
